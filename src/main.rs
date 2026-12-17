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

#[derive(Deserialize, Serialize)]
struct ApplyRequest {
    business_name: String,
    ceo_name: String,
    business_no: String,
    mail_order_no: Option<String>,
    shop_name: String,
    cshop_domain: String,
    name: String,
    email: String,
    password: String,
    phone: String,
    memo: Option<String>,
}

async fn api_apply(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ApplyRequest>,
) -> Response {
    let domain = req.cshop_domain.trim().to_lowercase();
    let email = req.email.trim().to_lowercase();
    if req.business_name.trim().is_empty()
        || req.ceo_name.trim().is_empty()
        || req.business_no.trim().is_empty()
        || req.shop_name.trim().is_empty()
        || domain.is_empty()
        || req.name.trim().is_empty()
        || !email.contains('@')
        || req.password.trim().len() < 4
        || req.phone.trim().is_empty()
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "필수 항목을 모두 입력해 주세요. (비밀번호 4자 이상)" })),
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

    let pw_hash = hash_password(req.password.trim(), &random_hex(4));
    let payload = serde_json::json!({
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
                None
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
        Some(u) => Json(serde_json::json!({
            "logged_in": true,
            "user": { "id": u.id, "email": u.email, "name": u.name, "role": u.role }
        })),
        None => Json(serde_json::json!({ "logged_in": false })),
    }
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

    if decision == "REJECTED" {
        let _ = db.execute(
            "UPDATE applications SET status = 'REJECTED', reviewer_id = ?1, decided_at = datetime('now'), reject_reason = ?2 WHERE id = ?3",
            params![u.id, req.reject_reason.as_deref().unwrap_or(""), app_id],
        );
        return Json(serde_json::json!({ "success": true, "status": "REJECTED" })).into_response();
    }

    let p: serde_json::Value = serde_json::from_str(&payload_str).unwrap_or(serde_json::json!({}));
    let email = p["email"].as_str().unwrap_or("").to_string();
    let pw_hash = p["password_hash"].as_str().unwrap_or("").to_string();
    let name = p["name"].as_str().unwrap_or("").to_string();
    let phone = p["phone"].as_str().unwrap_or("").to_string();
    let biz_no = p["business_no"].as_str().unwrap_or("").to_string();
    let biz_name = p["business_name"].as_str().unwrap_or("").to_string();
    let ceo_name = p["ceo_name"].as_str().unwrap_or("").to_string();
    let mail_order_no = p["mail_order_no"].as_str().unwrap_or("").to_string();
    let shop_name = p["shop_name"].as_str().unwrap_or("").to_string();
    let cshop_domain = p["cshop_domain"].as_str().unwrap_or("").to_string();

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

    Json(serde_json::json!({ "success": true, "status": "APPROVED", "seller_id": seller_id, "shop_id": shop_id })).into_response()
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
    Json(serde_json::json!({ "success": true, "verification_status": st })).into_response()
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
        .route("/api/health", get(api_health))
        .route("/api/search", get(api_search))
        .route("/api/apply", post(api_apply))
        .route("/api/login", post(api_login))
        .route("/api/logout", post(api_logout))
        .route("/api/me", get(api_me))
        .route("/api/admin/applications", get(api_admin_applications))
        .route("/api/admin/applications/{id}/decide", post(api_admin_decide_application))
        .route("/api/admin/sellers", get(api_admin_sellers))
        .route("/api/admin/sellers/{id}/verify", post(api_admin_verify_seller))
        .with_state(state);

    let addr = format!("0.0.0.0:{}", port);
    println!("Cmall server listening on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
