use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Json, Response},
    routing::{get, post},
    Router,
};
use rand::Rng;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    env,
    sync::{Arc, Mutex, RwLock},
};

const INIT_SQL: &str = include_str!("../migrations/001_init.sql");
const INDEX_HTML: &str = include_str!("../static/index.html");
const APPLY_HTML: &str = include_str!("../static/apply.html");
const LOGIN_HTML: &str = include_str!("../static/login.html");
const ADMIN_HTML: &str = include_str!("../static/admin.html");
const MYPAGE_HTML: &str = include_str!("../static/mypage.html");
const REGISTER_HTML: &str = include_str!("../static/register.html");

#[derive(Clone)]
struct SessionUser {
    id: i64,
    email: String,
    name: String,
    role: String, // "ADMIN" | "SELLER"
}

struct AppState {
    db: Mutex<Connection>,
    sessions: RwLock<HashMap<String, SessionUser>>,
}

fn hash_password(password: &str, salt: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(format!("cmall_salt:{}:{}", salt, password).as_bytes());
    let hex: String = hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect();
    format!("{}:{}", salt, hex)
}

fn verify_password(password: &str, stored: &str) -> bool {
    if let Some((salt, _)) = stored.split_once(':') {
        hash_password(password, salt) == stored
    } else {
        false
    }
}

fn random_hex(bytes_len: usize) -> String {
    let mut rng = rand::thread_rng();
    (0..bytes_len)
        .map(|_| format!("{:02x}", rng.gen::<u8>()))
        .collect()
}

fn get_session(state: &AppState, headers: &HeaderMap) -> Option<SessionUser> {
    let cookie_hdr = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_hdr.split(';') {
        let kv = part.trim();
        if let Some(tok) = kv.strip_prefix("cmall_session=") {
            let guard = state.sessions.read().ok()?;
            return guard.get(tok).cloned();
        }
    }
    None
}

#[derive(Deserialize)]
struct SearchQuery {
    q: Option<String>,
}

#[derive(Serialize)]
struct SearchItem {
    id: i64,
    shop_id: i64,
    shop_name: String,
    cshop_domain: String,
    name: String,
    brand: String,
    category_code: String,
    price: i64,
    sale_price: i64,
    tax_type: String,
    shipping_fee: i64,
    stock_qty: i64,
    avg_delivery_days: i64,
    returnable: bool,
    ai_direct_pay_allowed: bool,
    completeness_score: i64,
}

async fn api_health(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let cnt: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    Json(serde_json::json!({ "ok": true, "tables": cnt }))
}

async fn api_search(
    State(state): State<Arc<AppState>>,
    Query(params_q): Query<SearchQuery>,
) -> impl IntoResponse {
    let q = params_q.q.unwrap_or_default().trim().to_string();
    let db = state.db.lock().unwrap();
    let like_q = format!("%{}%", q);
    let mut stmt = db
        .prepare(
            "SELECT p.id, p.shop_id, s.shop_name, s.cshop_domain, p.name, p.brand, p.category_code,
                    p.price, p.sale_price, p.tax_type, p.shipping_fee, p.stock_qty, p.avg_delivery_days,
                    p.returnable, p.ai_direct_pay_allowed, p.completeness_score
             FROM products p
             JOIN shops s ON s.id = p.shop_id
             WHERE p.status = 'ACTIVE' AND s.status = 'ACTIVE'
               AND (?1 = '' OR p.name LIKE ?2 OR p.brand LIKE ?2 OR p.ai_keywords LIKE ?2)
             ORDER BY p.completeness_score DESC, p.id DESC
             LIMIT 30",
        )
        .unwrap();

    let rows = stmt
        .query_map(params![q, like_q], |r| {
            Ok(SearchItem {
                id: r.get(0)?,
                shop_id: r.get(1)?,
                shop_name: r.get(2)?,
                cshop_domain: r.get(3)?,
                name: r.get(4)?,
                brand: r.get(5)?,
                category_code: r.get(6)?,
                price: r.get(7)?,
                sale_price: r.get(8)?,
                tax_type: r.get(9)?,
                shipping_fee: r.get(10)?,
                stock_qty: r.get(11)?,
                avg_delivery_days: r.get(12)?,
                returnable: r.get::<_, i64>(13)? == 1,
                ai_direct_pay_allowed: r.get::<_, i64>(14)? == 1,
                completeness_score: r.get(15)?,
            })
        })
        .unwrap();

    let items: Vec<SearchItem> = rows.filter_map(|x| x.ok()).collect();
    if !q.is_empty() {
        let _ = db.execute(
            "INSERT INTO search_logs (query, result_count) VALUES (?1, ?2)",
            params![q, items.len() as i64],
        );
    }

    Json(serde_json::json!({
        "success": true,
        "query": q,
        "count": items.len(),
        "items": items
    }))
}

#[derive(Deserialize)]
struct RegisterReq {
    name: String,
    email: String,
    phone: String,
    password: String,
    marketing_consent: Option<bool>,
}

async fn api_register(State(state): State<Arc<AppState>>, Json(req): Json<RegisterReq>) -> Response {
    let email = req.email.trim().to_lowercase();
    let name = req.name.trim();
    let phone = req.phone.trim();
    let pw = req.password.trim();
    if name.is_empty() || !email.contains('@') || phone.is_empty() || pw.len() < 4 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "이름, 이메일, 연락처, 비밀번호(4자 이상)를 모두 입력해 주세요." })),
        )
            .into_response();
    }

    let pw_hash = hash_password(pw, &random_hex(4));
    let user_id: i64 = {
        let db = state.db.lock().unwrap();
        let exists_buyer: i64 = db.query_row("SELECT COUNT(*) FROM buyers WHERE email = ?1", params![email], |r| r.get(0)).unwrap_or(0);
        let exists_admin: i64 = db.query_row("SELECT COUNT(*) FROM admins WHERE email = ?1", params![email], |r| r.get(0)).unwrap_or(0);
        if exists_buyer > 0 || exists_admin > 0 {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({ "success": false, "error": "이미 가입된 이메일입니다. 로그인해 주세요." })),
            )
                .into_response();
        }
        let mkt_sql = if req.marketing_consent.unwrap_or(false) { "datetime('now')" } else { "NULL" };
        let sql = format!(
            "INSERT INTO buyers (email, password_hash, name, phone, privacy_consent_at, marketing_consent_at)
             VALUES (?1, ?2, ?3, ?4, datetime('now'), {})",
            mkt_sql
        );
        if let Err(e) = db.execute(&sql, params![email, pw_hash, name, phone]) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "success": false, "error": e.to_string() })),
            )
                .into_response();
        }
        db.last_insert_rowid()
    };

    let user = SessionUser { id: user_id, email: email.clone(), name: name.to_string(), role: "BUYER".into() };
    let token = random_hex(24);
    state.sessions.write().unwrap().insert(token.clone(), user.clone());
    let cookie = format!("cmall_session={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=604800", token);
    (
        [(header::SET_COOKIE, cookie)],
        Json(serde_json::json!({
            "success": true,
            "user": { "id": user.id, "email": user.email, "name": user.name, "role": user.role }
        })),
    )
        .into_response()
}

#[derive(Deserialize, Serialize)]
struct ApplyRequest {
    business_name: String,
    ceo_name: String,
    business_no: String,
    mail_order_no: Option<String>,
    shop_name: String,
    cshop_domain: String,
    name: String,
    email: Option<String>,
    password: Option<String>,
    phone: String,
    memo: Option<String>,
}

async fn api_apply(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<ApplyRequest>,
) -> Response {
    let Some(u) = get_session(&state, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "success": false, "error": "CShop 분양 신청은 회원 로그인 후 이용 가능합니다." })),
        )
            .into_response();
    };

    let domain = req.cshop_domain.trim().to_lowercase();
    let email = u.email.trim().to_lowercase();
    if req.business_name.trim().is_empty()
        || req.ceo_name.trim().is_empty()
        || req.business_no.trim().is_empty()
        || req.shop_name.trim().is_empty()
        || domain.is_empty()
        || req.name.trim().is_empty()
        || req.phone.trim().is_empty()
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "필수 항목을 모두 입력해 주세요." })),
        )
            .into_response();
    }

    let db = state.db.lock().unwrap();
    let dup_shop: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM shops WHERE cshop_domain = ?1",
            params![domain],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if dup_shop > 0 {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "success": false, "error": "이미 사용 중인 CShop 도메인입니다." })),
        )
            .into_response();
    }

    let pw_hash: String = db
        .query_row("SELECT password_hash FROM buyers WHERE email = ?1", params![email], |r| r.get(0))
        .or_else(|_| db.query_row("SELECT password_hash FROM sellers WHERE email = ?1", params![email], |r| r.get(0)))
        .unwrap_or_else(|_| hash_password(req.password.as_deref().unwrap_or(&random_hex(8)), &random_hex(4)));

    let payload = serde_json::json!({
        "buyer_id": if u.role == "BUYER" { Some(u.id) } else { None },
        "business_name": req.business_name.trim(),
        "ceo_name": req.ceo_name.trim(),
        "business_no": req.business_no.trim(),
        "mail_order_no": req.mail_order_no.as_deref().unwrap_or("").trim(),
        "shop_name": req.shop_name.trim(),
        "cshop_domain": domain,
        "name": req.name.trim(),
        "email": email,
        "password_hash": pw_hash,
        "phone": req.phone.trim(),
        "memo": req.memo.as_deref().unwrap_or("").trim(),
    });

    match db.execute(
        "INSERT INTO applications (type, payload, status) VALUES ('CSHOP_ALLOC', ?1, 'RECEIVED')",
        params![payload.to_string()],
    ) {
        Ok(_) => {
            let app_id = db.last_insert_rowid();
            Json(serde_json::json!({
                "success": true,
                "application_id": app_id,
                "message": "CShop 분양 신청이 접수되었습니다. 관리자 심사 후 개통 안내드립니다."
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct LoginReq {
    email: String,
    password: String,
}

async fn api_login(State(state): State<Arc<AppState>>, Json(req): Json<LoginReq>) -> Response {
    let email = req.email.trim().to_lowercase();
    let pw = req.password.trim();
    if email.is_empty() || pw.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "이메일과 비밀번호를 입력해 주세요." })),
        )
            .into_response();
    }

    let user_opt: Option<SessionUser> = {
        let db = state.db.lock().unwrap();
        let adm = db.query_row(
            "SELECT id, email, password_hash, name FROM admins WHERE email = ?1 AND status = 'ACTIVE'",
            params![email],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
        );
        if let Ok((id, em, hash, name)) = adm {
            if verify_password(pw, &hash) {
                let _ = db.execute("UPDATE admins SET last_login_at = datetime('now') WHERE id = ?1", params![id]);
                Some(SessionUser { id, email: em, name, role: "ADMIN".into() })
            } else {
                None
            }
        } else {
            let sel = db.query_row(
                "SELECT id, email, password_hash, name FROM sellers WHERE email = ?1 AND status = 'ACTIVE' AND deleted_at IS NULL",
                params![email],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
            );
            if let Ok((id, em, hash, name)) = sel {
                if verify_password(pw, &hash) {
                    let _ = db.execute("UPDATE sellers SET last_login_at = datetime('now') WHERE id = ?1", params![id]);
                    Some(SessionUser { id, email: em, name, role: "SELLER".into() })
                } else {
                    None
                }
            } else {
                let buy = db.query_row(
                    "SELECT id, email, password_hash, name FROM buyers WHERE email = ?1 AND status = 'ACTIVE'",
                    params![email],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
                );
                if let Ok((id, em, hash, name)) = buy {
                    if verify_password(pw, &hash) {
                        Some(SessionUser { id, email: em, name, role: "BUYER".into() })
                    } else {
                        None
                    }
                } else {
                    let mut found: Option<SessionUser> = None;
                    if let Ok(mut stmt) = db.prepare("SELECT id, payload FROM applications ORDER BY id DESC LIMIT 200") {
                        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))) {
                            for item in rows.flatten() {
                                if let Ok(p) = serde_json::from_str::<serde_json::Value>(&item.1) {
                                    let p_email = p["email"].as_str().unwrap_or("").trim().to_lowercase();
                                    let p_hash = p["password_hash"].as_str().unwrap_or("");
                                    if p_email == email && verify_password(pw, p_hash) {
                                        let p_name = p["name"].as_str().unwrap_or("신청자").to_string();
                                        found = Some(SessionUser { id: item.0, email: p_email, name: p_name, role: "APPLICANT".into() });
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    found
                }
            }
        }
    };

    let Some(user) = user_opt else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "success": false, "error": "이메일 또는 비밀번호가 올바르지 않습니다." })),
        )
            .into_response();
    };

    let token = random_hex(24);
    state.sessions.write().unwrap().insert(token.clone(), user.clone());
    let cookie = format!("cmall_session={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=604800", token);
    (
        [(header::SET_COOKIE, cookie)],
        Json(serde_json::json!({
            "success": true,
            "user": { "id": user.id, "email": user.email, "name": user.name, "role": user.role }
        })),
    )
        .into_response()
}

async fn api_logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            if let Some(tok) = part.trim().strip_prefix("cmall_session=") {
                state.sessions.write().unwrap().remove(tok);
            }
        }
    }
    (
        [(header::SET_COOKIE, "cmall_session=; Path=/; HttpOnly; Max-Age=0".to_string())],
        Json(serde_json::json!({ "success": true })),
    )
        .into_response()
}

async fn api_me(State(state): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    match get_session(&state, &headers) {
        Some(u) => {
            let db = state.db.lock().unwrap();
            let phone: String = db
                .query_row("SELECT phone FROM buyers WHERE email = ?1", params![u.email], |r| r.get(0))
                .or_else(|_| db.query_row("SELECT phone FROM sellers WHERE email = ?1", params![u.email], |r| r.get(0)))
                .unwrap_or_default();
            Json(serde_json::json!({
                "logged_in": true,
                "user": { "id": u.id, "email": u.email, "name": u.name, "role": u.role, "phone": phone }
            }))
        }
        None => Json(serde_json::json!({ "logged_in": false })),
    }
}

fn send_decision_email(to_email: &str, shop_name: &str, domain: &str, decision: &str, reason: &str) -> String {
    if to_email.trim().is_empty() {
        return "SKIPPED_NO_EMAIL".to_string();
    }
    let smtp_user = env::var("CMALL_SMTP_USER").unwrap_or_default();
    let smtp_pass = env::var("CMALL_SMTP_PASS").unwrap_or_default();
    if smtp_user.is_empty() || smtp_pass.is_empty() {
        return "RECORDED_NO_SMTP".to_string();
    }
    let smtp_host = env::var("CMALL_SMTP_HOST").unwrap_or_else(|_| "smtp.gmail.com".to_string());
    let smtp_port = env::var("CMALL_SMTP_PORT").unwrap_or_else(|_| "465".to_string());
    let subject = if decision == "APPROVED" {
        format!("[Cmall] '{}' CShop 분양 신청이 승인되었습니다.", shop_name)
    } else {
        format!("[Cmall] '{}' CShop 분양 신청 결과 안내", shop_name)
    };
    let body = if decision == "APPROVED" {
        format!(
            "안녕하세요.\n\n신청하신 CShop '{}' ({}) 분양이 승인 완료되었습니다.\n이제 Cmall 로그인 후 마이페이지(https://cmall.chost.work/mypage)에서 개통 상태를 확인하실 수 있습니다.\n\n감사합니다.",
            shop_name, domain
        )
    } else {
        format!(
            "안녕하세요.\n\n신청하신 CShop '{}' ({}) 분양 신청이 반려되었습니다.\n사유: {}\n\n마이페이지(https://cmall.chost.work/mypage)에서 상세 내역을 확인하실 수 있습니다.",
            shop_name, domain, reason
        )
    };
    let py = r#"
import os, smtplib
from email.message import EmailMessage
msg = EmailMessage()
msg['Subject'] = os.environ['M_SUB']
msg['From'] = os.environ['M_USER']
msg['To'] = os.environ['M_TO']
msg.set_content(os.environ['M_BODY'])
port = int(os.environ.get('M_PORT', '465'))
with smtplib.SMTP_SSL(os.environ['M_HOST'], port, timeout=10) as s:
    s.login(os.environ['M_USER'], os.environ['M_PASS'])
    s.send_message(msg)
"#;
    match std::process::Command::new("python3")
        .arg("-c")
        .arg(py)
        .env("M_HOST", &smtp_host)
        .env("M_PORT", &smtp_port)
        .env("M_USER", &smtp_user)
        .env("M_PASS", &smtp_pass)
        .env("M_TO", to_email)
        .env("M_SUB", &subject)
        .env("M_BODY", &body)
        .status()
    {
        Ok(st) if st.success() => "SENT".to_string(),
        _ => "FAILED_SMTP".to_string(),
    }
}

async fn api_my_applications(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let Some(u) = get_session(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "success": false, "error": "로그인이 필요합니다." }))).into_response();
    };
    let db = state.db.lock().unwrap();
    let mut stmt = db
        .prepare(
            "SELECT a.id, a.type, a.seller_id, a.shop_id, a.payload, a.status, a.reject_reason, a.created_at, COALESCE(a.decided_at, ''),
                    COALESCE(sh.cshop_domain, ''), COALESCE(sh.status, '')
             FROM applications a
             LEFT JOIN shops sh ON sh.id = a.shop_id
             ORDER BY a.id DESC LIMIT 200",
        )
        .unwrap();
    let target_email = u.email.trim().to_lowercase();
    let items: Vec<serde_json::Value> = stmt
        .query_map([], |r| {
            let payload_str: String = r.get(4)?;
            let p: serde_json::Value = serde_json::from_str(&payload_str).unwrap_or(serde_json::json!({}));
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, Option<i64>>(3)?,
                p,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, String>(9)?,
                r.get::<_, String>(10)?,
            ))
        })
        .unwrap()
        .filter_map(|x| x.ok())
        .filter(|item| item.4["email"].as_str().unwrap_or("").trim().to_lowercase() == target_email)
        .map(|(id, app_type, seller_id, shop_id, p, status, reject_reason, created_at, decided_at, shop_domain, shop_status)| {
            serde_json::json!({
                "id": id,
                "type": app_type,
                "seller_id": seller_id,
                "shop_id": shop_id,
                "shop_name": p["shop_name"].as_str().unwrap_or(""),
                "cshop_domain": p["cshop_domain"].as_str().unwrap_or(""),
                "business_name": p["business_name"].as_str().unwrap_or(""),
                "business_no": p["business_no"].as_str().unwrap_or(""),
                "ceo_name": p["ceo_name"].as_str().unwrap_or(""),
                "name": p["name"].as_str().unwrap_or(""),
                "phone": p["phone"].as_str().unwrap_or(""),
                "email": p["email"].as_str().unwrap_or(""),
                "status": status,
                "reject_reason": reject_reason,
                "created_at": created_at,
                "decided_at": decided_at,
                "live_domain": shop_domain,
                "shop_status": shop_status
            })
        })
        .collect();

    Json(serde_json::json!({
        "success": true,
        "user": { "id": u.id, "email": u.email, "name": u.name, "role": u.role },
        "items": items
    }))
    .into_response()
}

async fn api_admin_applications(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let Some(u) = get_session(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "success": false, "error": "로그인이 필요합니다." }))).into_response();
    };
    if u.role != "ADMIN" {
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({ "success": false, "error": "관리자 권한이 필요합니다." }))).into_response();
    }

    let db = state.db.lock().unwrap();
    let mut stmt = db
        .prepare("SELECT id, type, seller_id, shop_id, payload, status, reject_reason, created_at FROM applications ORDER BY id DESC LIMIT 100")
        .unwrap();
    let items: Vec<serde_json::Value> = stmt
        .query_map([], |r| {
            let payload_str: String = r.get(4)?;
            let payload_val: serde_json::Value = serde_json::from_str(&payload_str).unwrap_or(serde_json::json!({}));
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "type": r.get::<_, String>(1)?,
                "seller_id": r.get::<_, Option<i64>>(2)?,
                "shop_id": r.get::<_, Option<i64>>(3)?,
                "payload": payload_val,
                "status": r.get::<_, String>(5)?,
                "reject_reason": r.get::<_, String>(6)?,
                "created_at": r.get::<_, String>(7)?,
            }))
        })
        .unwrap()
        .filter_map(|x| x.ok())
        .collect();

    let shops_count: i64 = db.query_row("SELECT COUNT(*) FROM shops", [], |r| r.get(0)).unwrap_or(0);
    let sellers_count: i64 = db.query_row("SELECT COUNT(*) FROM sellers", [], |r| r.get(0)).unwrap_or(0);
    Json(serde_json::json!({
        "success": true,
        "stats": { "sellers": sellers_count, "shops": shops_count, "applications": items.len() },
        "items": items
    }))
    .into_response()
}

#[derive(Deserialize)]
struct DecideReq {
    decision: String, // "APPROVED" | "REJECTED"
    reject_reason: Option<String>,
}

async fn api_admin_decide_application(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(app_id): Path<i64>,
    Json(req): Json<DecideReq>,
) -> Response {
    let Some(u) = get_session(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "success": false, "error": "로그인이 필요합니다." }))).into_response();
    };
    if u.role != "ADMIN" {
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({ "success": false, "error": "관리자 권한이 필요합니다." }))).into_response();
    }

    let decision = req.decision.trim().to_uppercase();
    if decision != "APPROVED" && decision != "REJECTED" {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "success": false, "error": "decision은 APPROVED 또는 REJECTED여야 합니다." }))).into_response();
    }

    let mut db = state.db.lock().unwrap();
    let row = db.query_row(
        "SELECT status, payload FROM applications WHERE id = ?1",
        params![app_id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    );
    let Ok((cur_status, payload_str)) = row else {
        return (StatusCode::NOT_FOUND, Json(serde_json::json!({ "success": false, "error": "신청 내역을 찾을 수 없습니다." }))).into_response();
    };
    if cur_status == "APPROVED" {
        return (StatusCode::CONFLICT, Json(serde_json::json!({ "success": false, "error": "이미 승인된 신청입니다." }))).into_response();
    }

    let p: serde_json::Value = serde_json::from_str(&payload_str).unwrap_or(serde_json::json!({}));
    let email = p["email"].as_str().unwrap_or("").to_string();
    let shop_name = p["shop_name"].as_str().unwrap_or("").to_string();
    let cshop_domain = p["cshop_domain"].as_str().unwrap_or("").to_string();

    if decision == "REJECTED" {
        let reason = req.reject_reason.as_deref().unwrap_or("조건 미충족");
        let _ = db.execute(
            "UPDATE applications SET status = 'REJECTED', reviewer_id = ?1, decided_at = datetime('now'), reject_reason = ?2 WHERE id = ?3",
            params![u.id, reason, app_id],
        );
        let mail_status = send_decision_email(&email, &shop_name, &cshop_domain, "REJECTED", reason);
        let _ = db.execute(
            "INSERT INTO notification_events (user_type, user_id, type, ref_type, ref_id, channel, sent_at, result)
             VALUES ('APPLICANT', ?1, 'CSHOP_DECISION', 'applications', ?1, 'EMAIL', datetime('now'), ?2)",
            params![app_id, mail_status],
        );
        return Json(serde_json::json!({
            "success": true,
            "status": "REJECTED",
            "mail_to": email,
            "mail_status": mail_status
        })).into_response();
    }

    let pw_hash = p["password_hash"].as_str().unwrap_or("").to_string();
    let name = p["name"].as_str().unwrap_or("").to_string();
    let phone = p["phone"].as_str().unwrap_or("").to_string();
    let biz_no = p["business_no"].as_str().unwrap_or("").to_string();
    let biz_name = p["business_name"].as_str().unwrap_or("").to_string();
    let ceo_name = p["ceo_name"].as_str().unwrap_or("").to_string();
    let mail_order_no = p["mail_order_no"].as_str().unwrap_or("").to_string();

    let tx = db.transaction().unwrap();
    let seller_id: i64 = match tx.query_row("SELECT id FROM sellers WHERE email = ?1", params![email], |r| r.get(0)) {
        Ok(id) => id,
        Err(_) => {
            tx.execute(
                "INSERT INTO sellers (email, password_hash, name, phone, business_no, business_name, ceo_name, mail_order_no, verification_status, verified_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'VERIFIED', datetime('now'))",
                params![email, pw_hash, name, phone, biz_no, biz_name, ceo_name, mail_order_no],
            ).unwrap();
            let sid = tx.last_insert_rowid();
            tx.execute("INSERT OR IGNORE INTO credit_wallets (seller_id) VALUES (?1)", params![sid]).unwrap();
            tx.execute("INSERT OR IGNORE INTO ai_credit_wallets (seller_id) VALUES (?1)", params![sid]).unwrap();
            sid
        }
    };

    tx.execute(
        "INSERT INTO shops (seller_id, shop_name, cshop_domain) VALUES (?1, ?2, ?3)",
        params![seller_id, shop_name, cshop_domain],
    ).unwrap();
    let shop_id = tx.last_insert_rowid();
    tx.execute("INSERT INTO shop_settings (shop_id, meta_title) VALUES (?1, ?2)", params![shop_id, shop_name]).unwrap();
    tx.execute(
        "UPDATE applications SET status = 'APPROVED', seller_id = ?1, shop_id = ?2, reviewer_id = ?3, decided_at = datetime('now') WHERE id = ?4",
        params![seller_id, shop_id, u.id, app_id],
    ).unwrap();
    tx.commit().unwrap();

    let _ = db.execute(
        "INSERT INTO audit_logs (admin_id, actor_type, actor_id, action, target_type, target_id, after_json)
         VALUES (?1, 'ADMIN', ?1, 'APPROVE_CSHOP', 'applications', ?2, ?3)",
        params![u.id, app_id, serde_json::json!({"seller_id": seller_id, "shop_id": shop_id}).to_string()],
    );

    let mail_status = send_decision_email(&email, &shop_name, &cshop_domain, "APPROVED", "");
    let _ = db.execute(
        "INSERT INTO notification_events (user_type, user_id, type, ref_type, ref_id, channel, sent_at, result)
         VALUES ('SELLER', ?1, 'CSHOP_DECISION', 'applications', ?2, 'EMAIL', datetime('now'), ?3)",
        params![seller_id, app_id, mail_status],
    );

    Json(serde_json::json!({
        "success": true,
        "status": "APPROVED",
        "seller_id": seller_id,
        "shop_id": shop_id,
        "mail_to": email,
        "mail_status": mail_status
    })).into_response()
}

async fn api_admin_sellers(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let Some(u) = get_session(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "success": false, "error": "로그인이 필요합니다." }))).into_response();
    };
    if u.role != "ADMIN" {
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({ "success": false, "error": "관리자 권한이 필요합니다." }))).into_response();
    }

    let db = state.db.lock().unwrap();
    let mut stmt = db
        .prepare(
            "SELECT s.id, s.email, s.name, s.phone, s.business_no, s.business_name, s.ceo_name, s.mail_order_no,
                    s.verification_status, s.status, s.created_at,
                    COALESCE(sh.shop_name, ''), COALESCE(sh.cshop_domain, ''), COALESCE(sh.status, '')
             FROM sellers s
             LEFT JOIN shops sh ON sh.seller_id = s.id
             ORDER BY s.id DESC LIMIT 200",
        )
        .unwrap();
    let items: Vec<serde_json::Value> = stmt
        .query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "email": r.get::<_, String>(1)?,
                "name": r.get::<_, String>(2)?,
                "phone": r.get::<_, String>(3)?,
                "business_no": r.get::<_, String>(4)?,
                "business_name": r.get::<_, String>(5)?,
                "ceo_name": r.get::<_, String>(6)?,
                "mail_order_no": r.get::<_, String>(7)?,
                "verification_status": r.get::<_, String>(8)?,
                "status": r.get::<_, String>(9)?,
                "created_at": r.get::<_, String>(10)?,
                "shop_name": r.get::<_, String>(11)?,
                "cshop_domain": r.get::<_, String>(12)?,
                "shop_status": r.get::<_, String>(13)?,
            }))
        })
        .unwrap()
        .filter_map(|x| x.ok())
        .collect();

    Json(serde_json::json!({ "success": true, "items": items })).into_response()
}

#[derive(Deserialize)]
struct VerifySellerReq {
    verification_status: String,
}

async fn api_admin_verify_seller(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(seller_id): Path<i64>,
    Json(req): Json<VerifySellerReq>,
) -> Response {
    let Some(u) = get_session(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "success": false, "error": "로그인이 필요합니다." }))).into_response();
    };
    if u.role != "ADMIN" {
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({ "success": false, "error": "관리자 권한이 필요합니다." }))).into_response();
    }
    let st = match req.verification_status.as_str() {
        "VERIFIED" | "PENDING" | "REJECTED" => req.verification_status.as_str(),
        _ => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "success": false, "error": "유효하지 않은 상태입니다." }))).into_response(),
    };
    let db = state.db.lock().unwrap();
    db.execute(
        "UPDATE sellers SET verification_status = ?1, verified_at = CASE WHEN ?1='VERIFIED' THEN datetime('now') ELSE verified_at END, updated_at = datetime('now') WHERE id = ?2",
        params![st, seller_id],
    ).unwrap();
    let _ = db.execute(
        "INSERT INTO audit_logs (admin_id, actor_type, actor_id, action, target_type, target_id, after_json)
         VALUES (?1, 'ADMIN', ?1, 'VERIFY_SELLER', 'sellers', ?2, ?3)",
        params![u.id, seller_id, serde_json::json!({"verification_status": st}).to_string()],
    );
    Json(serde_json::json!({ "success": true, "verification_status": st })).into_response()
}

fn require_admin_user(state: &Arc<AppState>, headers: &HeaderMap) -> Result<SessionUser, Response> {
    let Some(u) = get_session(state, headers) else {
        return Err((StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "success": false, "error": "로그인이 필요합니다." }))).into_response());
    };
    if u.role != "ADMIN" {
        return Err((StatusCode::FORBIDDEN, Json(serde_json::json!({ "success": false, "error": "관리자 권한이 필요합니다." }))).into_response());
    }
    Ok(u)
}

fn query_json_rows(db: &Connection, sql: &str) -> Vec<Vec<serde_json::Value>> {
    let Ok(mut stmt) = db.prepare(sql) else { return vec![]; };
    let col_cnt = stmt.column_count();
    let Ok(mapped) = stmt.query_map([], |r| {
        let mut row = Vec::with_capacity(col_cnt);
        for i in 0..col_cnt {
            let v: rusqlite::types::Value = r.get(i)?;
            let jv = match v {
                rusqlite::types::Value::Null => serde_json::Value::String("-".into()),
                rusqlite::types::Value::Integer(n) => serde_json::json!(n),
                rusqlite::types::Value::Real(f) => serde_json::json!(f),
                rusqlite::types::Value::Text(s) => serde_json::Value::String(s),
                rusqlite::types::Value::Blob(b) => serde_json::Value::String(format!("<{}B>", b.len())),
            };
            row.push(jv);
        }
        Ok(row)
    }) else {
        return vec![];
    };
    mapped.filter_map(|x| x.ok()).collect()
}

async fn api_admin_overview(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Err(resp) = require_admin_user(&state, &headers) { return resp; }
    let db = state.db.lock().unwrap();
    let cnt = |sql: &str| -> i64 { db.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    let pending_apps = cnt("SELECT COUNT(*) FROM applications WHERE status = 'RECEIVED'");
    let pending_banners = cnt("SELECT COUNT(*) FROM banner_applications WHERE status = 'RECEIVED'");
    let open_inquiries = cnt("SELECT COUNT(*) FROM seller_inquiries WHERE status IN ('RECEIVED','IN_PROGRESS')");
    let open_reports = cnt("SELECT COUNT(*) FROM reports WHERE status = 'RECEIVED'") + cnt("SELECT COUNT(*) FROM disputes WHERE status = 'RECEIVED'");
    let pending_verify = cnt("SELECT COUNT(*) FROM sellers WHERE verification_status = 'PENDING'");
    let shops_count = cnt("SELECT COUNT(*) FROM shops");
    let sellers_count = cnt("SELECT COUNT(*) FROM sellers");
    let total_todo = pending_apps + pending_banners + open_inquiries + open_reports + pending_verify;

    Json(serde_json::json!({
        "success": true,
        "counts": {
            "total_todo": total_todo,
            "pending_apps": pending_apps,
            "pending_banners": pending_banners,
            "open_inquiries": open_inquiries,
            "open_reports": open_reports,
            "pending_verify": pending_verify,
            "sellers": sellers_count,
            "shops": shops_count
        }
    })).into_response()
}

async fn api_admin_tab(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(tab): Path<String>,
) -> Response {
    if let Err(resp) = require_admin_user(&state, &headers) { return resp; }
    let db = state.db.lock().unwrap();

    let (columns, rows, empty_msg, action_kind) = match tab.as_str() {
        "members" => (
            vec!["#", "이메일 / 이름", "연락처", "가입일", "상태"],
            query_json_rows(&db, "SELECT id, email || ' (' || name || ')', COALESCE(NULLIF(phone,''),'-'), created_at, status FROM buyers ORDER BY id DESC LIMIT 200"),
            "가입된 회원이 없습니다.",
            "member",
        ),
        "inquiries" => (
            vec!["#", "셀러 ID / 상점", "유형 · 제목", "상태", "접수일"],
            query_json_rows(&db, "SELECT i.id, COALESCE(s.business_name, '#'||i.seller_id) || ' / ' || COALESCE(sh.shop_name, '-'), '['||i.type||'] '||i.title, i.status, i.created_at FROM seller_inquiries i LEFT JOIN sellers s ON s.id=i.seller_id LEFT JOIN shops sh ON sh.id=i.shop_id ORDER BY i.id DESC LIMIT 100"),
            "접수된 셀러 문의가 없습니다.",
            "inquiry",
        ),
        "products" => (
            vec!["#", "상점 / 상품명", "판매가 / 재고", "완성도 · AI결제", "상태"],
            query_json_rows(&db, "SELECT p.id, COALESCE(sh.shop_name, '-') || ' · ' || p.name, p.sale_price || '원 / ' || p.stock_qty || '개', p.completeness_score || '% · ' || CASE WHEN p.ai_direct_pay_allowed=1 THEN '허용' ELSE '미허용' END, p.status FROM products p LEFT JOIN shops sh ON sh.id=p.shop_id ORDER BY p.id DESC LIMIT 100"),
            "등록된 상품이 없습니다.",
            "product",
        ),
        "reports" => (
            vec!["#", "대상", "사유 · 상세", "상태", "접수일"],
            query_json_rows(&db, "SELECT id, target_type || ' #' || target_id, reason || ' · ' || COALESCE(description,''), status, created_at FROM reports ORDER BY id DESC LIMIT 100"),
            "접수된 신고·분쟁이 없습니다.",
            "report",
        ),
        "banners" => (
            vec!["#", "상점 / 상품", "신청 사유 · 점수", "상태", "신청일"],
            query_json_rows(&db, "SELECT b.id, COALESCE(sh.shop_name,'-') || ' / 상품 #' || b.product_id, b.reason || ' (완성도 ' || b.completeness_score || '점)', b.status, b.created_at FROM banner_applications b LEFT JOIN shops sh ON sh.id=b.shop_id ORDER BY b.id DESC LIMIT 100"),
            "배너 신청 내역이 없습니다.",
            "banner",
        ),
        "search_logs" => (
            vec!["#", "검색어", "카테고리", "결과 수", "검색일"],
            query_json_rows(&db, "SELECT id, query, COALESCE(NULLIF(category_code,''), '-'), result_count || '건', created_at FROM search_logs ORDER BY id DESC LIMIT 100"),
            "AI 검색 기록이 없습니다.",
            "",
        ),
        "central_banners" => (
            vec!["#", "상점", "배너 제목 / 링크", "노출 기간", "상태"],
            query_json_rows(&db, "SELECT c.id, COALESCE(sh.shop_name,'-'), c.title || ' (' || COALESCE(c.link_url,'-') || ')', COALESCE(c.starts_at,'-') || ' ~ ' || COALESCE(c.ends_at,'-'), c.status FROM central_banners c LEFT JOIN shops sh ON sh.id=c.shop_id ORDER BY c.id DESC LIMIT 100"),
            "등록된 추천 배너가 없습니다.",
            "",
        ),
        "campaigns" => (
            vec!["#", "캠페인 코드 · 이름", "혜택", "선착순 / 기간", "사용 여부"],
            query_json_rows(&db, "SELECT id, code || ' · ' || name, benefit_text, quota || '명 · ' || COALESCE(starts_at,'-') || '~' || COALESCE(ends_at,'-'), CASE WHEN is_active=1 THEN 'ACTIVE' ELSE 'INACTIVE' END FROM campaigns ORDER BY id DESC LIMIT 100"),
            "진행 중인 캠페인이 없습니다.",
            "",
        ),
        "point_purchases" => (
            vec!["#", "셀러 / 상점", "포인트 / 총액", "PG사", "상태"],
            query_json_rows(&db, "SELECT p.id, COALESCE(s.business_name,'#'||p.seller_id), p.points || 'P / ' || p.total_amount || '원', COALESCE(p.pg_provider,'-'), p.status FROM point_purchases p LEFT JOIN sellers s ON s.id=p.seller_id ORDER BY p.id DESC LIMIT 100"),
            "포인트 구매 내역이 없습니다.",
            "",
        ),
        "credit_ledger" => (
            vec!["#", "셀러", "통화 / 유형", "변동량 / 잔액", "일시"],
            query_json_rows(&db, "SELECT l.id, COALESCE(s.business_name,'#'||l.seller_id), l.currency || ' · ' || l.tx_type, l.amount || ' (잔액 ' || l.balance_after || ')', l.created_at FROM credit_ledger l LEFT JOIN sellers s ON s.id=l.seller_id ORDER BY l.id DESC LIMIT 100"),
            "포인트 적립·사용 내역이 없습니다.",
            "",
        ),
        "ai_payments" => (
            vec!["#", "에이전트 · 구매자", "상품 / 금액", "결과 · 거절사유", "일시"],
            query_json_rows(&db, "SELECT id, '에이전트 #'||agent_id||' · 구매자 #'||buyer_id, '상품 #'||product_id||' / '||amount||'원', result||' '||COALESCE(reject_reason,''), created_at FROM ai_purchase_attempts ORDER BY id DESC LIMIT 100"),
            "AI 결제 시도·이상 거래 기록이 없습니다.",
            "",
        ),
        "pg_commissions" => (
            vec!["#", "PG사 / 정산기간", "기준금액 · 수수료율", "수수료", "상태"],
            query_json_rows(&db, "SELECT id, pg_provider || ' (' || period_start || '~' || period_end || ')', basis_amount || '원 · ' || fee_rate_snapshot || '%', commission_amount || '원', status FROM partner_commissions ORDER BY id DESC LIMIT 100"),
            "PG 제휴 수수료 수령 기록이 없습니다.",
            "",
        ),
        "notices" => (
            vec!["#", "구분", "제목", "고정", "작성일"],
            query_json_rows(&db, "SELECT id, category, title, CASE WHEN pinned=1 THEN '고정' ELSE '-' END, created_at FROM notices ORDER BY pinned DESC, id DESC LIMIT 100"),
            "등록된 공지사항이 없습니다.",
            "notice",
        ),
        "files" => (
            vec!["#", "소유자 / 목적", "파일명 / 용량", "바이러스 검사", "공개 여부"],
            query_json_rows(&db, "SELECT id, owner_type || ' #' || owner_id || ' · ' || purpose, file_name || ' (' || file_size || 'B)', virus_scan_status, CASE WHEN is_public=1 THEN '공개' ELSE '비공개' END FROM file_uploads ORDER BY id DESC LIMIT 100"),
            "업로드된 첨부 서류·파일이 없습니다.",
            "",
        ),
        "admins" => (
            vec!["#", "이메일 / 이름", "권한", "2FA", "상태"],
            query_json_rows(&db, "SELECT id, email || ' (' || name || ')', role, CASE WHEN two_factor_enabled=1 THEN 'ON' ELSE 'OFF' END, status FROM admins ORDER BY id ASC"),
            "등록된 관리자가 없습니다.",
            "",
        ),
        "audit_logs" => (
            vec!["#", "행위자", "작업", "대상", "일시"],
            query_json_rows(&db, "SELECT id, actor_type || ' #' || COALESCE(actor_id,0), action, COALESCE(target_type,'-') || ' #' || COALESCE(target_id,0), created_at FROM audit_logs ORDER BY id DESC LIMIT 100"),
            "관리자 작업 기록이 없습니다.",
            "",
        ),
        _ => return (StatusCode::NOT_FOUND, Json(serde_json::json!({ "success": false, "error": "알 수 없는 메뉴" }))).into_response(),
    };

    Json(serde_json::json!({
        "success": true,
        "tab": tab,
        "columns": columns,
        "rows": rows,
        "empty_msg": empty_msg,
        "action_kind": action_kind
    })).into_response()
}

#[derive(Deserialize)]
struct AdminActionReq {
    kind: String,
    id: Option<i64>,
    decision: Option<String>,
    title: Option<String>,
    content: Option<String>,
}

async fn api_admin_action(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AdminActionReq>,
) -> Response {
    let u = match require_admin_user(&state, &headers) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let db = state.db.lock().unwrap();
    let id = req.id.unwrap_or(0);
    let dec = req.decision.as_deref().unwrap_or("");

    match req.kind.as_str() {
        "inquiry" => {
            let _ = db.execute("UPDATE seller_inquiries SET status = 'COMPLETED', admin_id = ?1, first_response_at = COALESCE(first_response_at, datetime('now')) WHERE id = ?2", params![u.id, id]);
        }
        "product" => {
            let st = if dec == "ACTIVE" { "ACTIVE" } else { "HIDDEN" };
            let _ = db.execute("UPDATE products SET status = ?1, updated_at = datetime('now') WHERE id = ?2", params![st, id]);
        }
        "report" => {
            let _ = db.execute("UPDATE reports SET status = 'RESOLVED', admin_id = ?1 WHERE id = ?2", params![u.id, id]);
        }
        "banner" => {
            let st = if dec == "APPROVED" { "APPROVED" } else { "REJECTED" };
            let _ = db.execute("UPDATE banner_applications SET status = ?1, admin_id = ?2, decided_at = datetime('now') WHERE id = ?3", params![st, u.id, id]);
        }
        "notice" => {
            let title = req.title.as_deref().unwrap_or("").trim();
            let content = req.content.as_deref().unwrap_or("").trim();
            if title.is_empty() {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "success": false, "error": "공지 제목을 입력하세요." }))).into_response();
            }
            let _ = db.execute("INSERT INTO notices (category, title, content, admin_id) VALUES ('NOTICE', ?1, ?2, ?3)", params![title, content, u.id]);
        }
        "member" => {
            let st = if dec == "ACTIVE" { "ACTIVE" } else { "SUSPENDED" };
            let _ = db.execute("UPDATE buyers SET status = ?1 WHERE id = ?2", params![st, id]);
        }
        _ => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "success": false, "error": "지원하지 않는 작업" }))).into_response(),
    }

    let _ = db.execute(
        "INSERT INTO audit_logs (admin_id, actor_type, actor_id, action, target_type, target_id, after_json)
         VALUES (?1, 'ADMIN', ?1, ?2, ?3, ?4, ?5)",
        params![u.id, format!("ADMIN_{}", req.kind.to_uppercase()), req.kind, id, dec],
    );
    Json(serde_json::json!({ "success": true })).into_response()
}

fn seed_default_admin(conn: &Connection) {
    let cnt: i64 = conn.query_row("SELECT COUNT(*) FROM admins", [], |r| r.get(0)).unwrap_or(0);
    if cnt == 0 {
        let hash = hash_password("01055403957w", "cmalladm");
        let _ = conn.execute(
            "INSERT INTO admins (email, password_hash, name, role) VALUES ('admin@cmake.work', ?1, '최고관리자', 'SUPER')",
            params![hash],
        );
    }
}

#[tokio::main]
async fn main() {
    let port: u16 = env::var("CMALL_PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(8082);
    let db_path = env::var("CMALL_DB").unwrap_or_else(|_| "cmall.db".to_string());
    let conn = Connection::open(&db_path).expect("failed to open cmall.db");
    conn.execute_batch(INIT_SQL).expect("failed to initialize schema");
    seed_default_admin(&conn);

    let state = Arc::new(AppState {
        db: Mutex::new(conn),
        sessions: RwLock::new(HashMap::new()),
    });

    let app = Router::new()
        .route("/", get(|| async { Html(INDEX_HTML) }))
        .route("/apply", get(|| async { Html(APPLY_HTML) }))
        .route("/login", get(|| async { Html(LOGIN_HTML) }))
        .route("/admin", get(|| async { Html(ADMIN_HTML) }))
        .route("/mypage", get(|| async { Html(MYPAGE_HTML) }))
        .route("/register", get(|| async { Html(REGISTER_HTML) }))
        .route("/api/health", get(api_health))
        .route("/api/search", get(api_search))
        .route("/api/register", post(api_register))
        .route("/api/apply", post(api_apply))
        .route("/api/login", post(api_login))
        .route("/api/logout", post(api_logout))
        .route("/api/me", get(api_me))
        .route("/api/my/applications", get(api_my_applications))
        .route("/api/admin/applications", get(api_admin_applications))
        .route("/api/admin/applications/{id}/decide", post(api_admin_decide_application))
        .route("/api/admin/sellers", get(api_admin_sellers))
        .route("/api/admin/sellers/{id}/verify", post(api_admin_verify_seller))
        .route("/api/admin/overview", get(api_admin_overview))
        .route("/api/admin/tab/{tab}", get(api_admin_tab))
        .route("/api/admin/action", post(api_admin_action))
        .with_state(state);

    let addr = format!("0.0.0.0:{}", port);
    println!("Cmall server listening on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
