PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

-- 1. file_uploads (referenced by product_images)
CREATE TABLE IF NOT EXISTS file_uploads (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_type TEXT NOT NULL,
    owner_id INTEGER NOT NULL,
    file_url TEXT NOT NULL,
    file_name TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    purpose TEXT NOT NULL,
    virus_scan_status TEXT NOT NULL DEFAULT 'PENDING',
    checksum TEXT NOT NULL,
    is_public INTEGER NOT NULL DEFAULT 0,
    expires_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 2. sellers
CREATE TABLE IF NOT EXISTS sellers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    name TEXT NOT NULL,
    phone TEXT NOT NULL,
    business_no TEXT NOT NULL,
    business_name TEXT NOT NULL,
    ceo_name TEXT NOT NULL,
    business_type TEXT NOT NULL DEFAULT '',
    mail_order_no TEXT NOT NULL DEFAULT '',
    verification_status TEXT NOT NULL DEFAULT 'PENDING',
    verified_at TEXT,
    ai_payment_global INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    last_login_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    deleted_at TEXT
);

-- 3. shops
CREATE TABLE IF NOT EXISTS shops (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    shop_name TEXT NOT NULL,
    cshop_domain TEXT NOT NULL UNIQUE,
    theme_code TEXT NOT NULL DEFAULT 'default',
    logo_url TEXT NOT NULL DEFAULT '',
    favicon_url TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 4. shop_settings
CREATE TABLE IF NOT EXISTS shop_settings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    shop_id INTEGER NOT NULL UNIQUE REFERENCES shops(id),
    meta_title TEXT NOT NULL DEFAULT '',
    meta_description TEXT NOT NULL DEFAULT '',
    og_image_url TEXT NOT NULL DEFAULT '',
    sitemap_enabled INTEGER NOT NULL DEFAULT 1,
    robots_txt TEXT NOT NULL DEFAULT 'User-agent: *\nAllow: /',
    shipping_policy_json TEXT NOT NULL DEFAULT '{}',
    return_policy_json TEXT NOT NULL DEFAULT '{}'
);

-- 5. admins
CREATE TABLE IF NOT EXISTS admins (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    name TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'SUPER',
    two_factor_enabled INTEGER NOT NULL DEFAULT 0,
    two_factor_secret TEXT NOT NULL DEFAULT '',
    last_login_at TEXT,
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 6. admin_configs
CREATE TABLE IF NOT EXISTS admin_configs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    config_key TEXT NOT NULL UNIQUE,
    config_value TEXT NOT NULL,
    value_type TEXT NOT NULL DEFAULT 'STRING',
    description TEXT NOT NULL DEFAULT '',
    effective_from TEXT NOT NULL DEFAULT (datetime('now')),
    updated_by INTEGER REFERENCES admins(id),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 7. admin_config_history
CREATE TABLE IF NOT EXISTS admin_config_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    config_key TEXT NOT NULL,
    old_value TEXT NOT NULL,
    new_value TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    changed_by INTEGER REFERENCES admins(id),
    effective_from TEXT NOT NULL DEFAULT (datetime('now')),
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 8. buyers
CREATE TABLE IF NOT EXISTS buyers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    name TEXT NOT NULL,
    phone TEXT NOT NULL DEFAULT '',
    address_json TEXT NOT NULL DEFAULT '{}',
    privacy_consent_at TEXT,
    marketing_consent_at TEXT,
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 9. ai_agents
CREATE TABLE IF NOT EXISTS ai_agents (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    provider TEXT NOT NULL,
    api_key_hash TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    daily_limit INTEGER NOT NULL DEFAULT 10000,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 10. buyer_agent_mandates
CREATE TABLE IF NOT EXISTS buyer_agent_mandates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    buyer_id INTEGER NOT NULL REFERENCES buyers(id),
    agent_id INTEGER NOT NULL REFERENCES ai_agents(id),
    scope TEXT NOT NULL DEFAULT 'PRODUCT',
    scope_ref TEXT NOT NULL DEFAULT '',
    max_per_order INTEGER NOT NULL DEFAULT 50000,
    max_per_day INTEGER NOT NULL DEFAULT 50000,
    mandate_text TEXT NOT NULL,
    mandate_token_hash TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    expires_at TEXT NOT NULL,
    revoked_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 11. categories
CREATE TABLE IF NOT EXISTS categories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    parent_id INTEGER REFERENCES categories(id),
    code TEXT NOT NULL UNIQUE,
    name_ko TEXT NOT NULL,
    name_en TEXT NOT NULL DEFAULT '',
    name_ja TEXT NOT NULL DEFAULT '',
    name_zh TEXT NOT NULL DEFAULT '',
    name_es TEXT NOT NULL DEFAULT '',
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1
);

-- 12. products
CREATE TABLE IF NOT EXISTS products (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    category_code TEXT NOT NULL DEFAULT '',
    name TEXT NOT NULL,
    brand TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    price INTEGER NOT NULL DEFAULT 0,
    sale_price INTEGER NOT NULL DEFAULT 0,
    tax_type TEXT NOT NULL DEFAULT 'INCLUDED',
    tax_rate REAL NOT NULL DEFAULT 10.0,
    shipping_fee INTEGER NOT NULL DEFAULT 0,
    min_order_qty INTEGER NOT NULL DEFAULT 1,
    stock_qty INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'DRAFT',
    avg_delivery_days INTEGER NOT NULL DEFAULT 3,
    shipping_method TEXT NOT NULL DEFAULT 'PARCEL',
    returnable INTEGER NOT NULL DEFAULT 1,
    return_days INTEGER NOT NULL DEFAULT 7,
    return_shipping_fee INTEGER NOT NULL DEFAULT 3000,
    return_fee_payer TEXT NOT NULL DEFAULT 'BUYER',
    exchange_return_policy TEXT NOT NULL DEFAULT '',
    ai_keywords TEXT NOT NULL DEFAULT '',
    ai_use_purpose TEXT NOT NULL DEFAULT '',
    ai_target_audience TEXT NOT NULL DEFAULT '',
    ai_cautions TEXT NOT NULL DEFAULT '',
    ai_comparison_points TEXT NOT NULL DEFAULT '[]',
    completeness_score INTEGER NOT NULL DEFAULT 0,
    ai_direct_pay_allowed INTEGER NOT NULL DEFAULT 0,
    is_boost_active INTEGER NOT NULL DEFAULT 0,
    boost_daily_limit INTEGER NOT NULL DEFAULT 0,
    meta_title TEXT NOT NULL DEFAULT '',
    meta_description TEXT NOT NULL DEFAULT '',
    og_image_url TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 13. product_variants
CREATE TABLE IF NOT EXISTS product_variants (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_id INTEGER NOT NULL REFERENCES products(id),
    option_name TEXT NOT NULL,
    option_value TEXT NOT NULL,
    additional_price INTEGER NOT NULL DEFAULT 0,
    stock_qty INTEGER NOT NULL DEFAULT 0,
    sku TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'ACTIVE'
);

-- 14. product_images
CREATE TABLE IF NOT EXISTS product_images (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_id INTEGER NOT NULL REFERENCES products(id),
    file_id INTEGER REFERENCES file_uploads(id),
    image_url TEXT NOT NULL,
    image_type TEXT NOT NULL DEFAULT 'MAIN',
    alt_text TEXT NOT NULL DEFAULT '',
    sort_order INTEGER NOT NULL DEFAULT 0
);

-- 15. product_i18n
CREATE TABLE IF NOT EXISTS product_i18n (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_id INTEGER NOT NULL REFERENCES products(id),
    locale TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    alt_text TEXT NOT NULL DEFAULT '',
    UNIQUE(product_id, locale)
);

-- 16. shipping_policies
CREATE TABLE IF NOT EXISTS shipping_policies (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    region_code TEXT NOT NULL DEFAULT 'KR',
    base_fee INTEGER NOT NULL DEFAULT 3000,
    additional_fee INTEGER NOT NULL DEFAULT 0,
    free_threshold INTEGER NOT NULL DEFAULT 50000
);

-- 17. feature_registry
CREATE TABLE IF NOT EXISTS feature_registry (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    feature_code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    value_type TEXT NOT NULL DEFAULT 'STRING',
    unit TEXT NOT NULL DEFAULT '',
    required INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1
);

-- 18. ext_1 & 19. ext_2
CREATE TABLE IF NOT EXISTS ext_1 (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    feature_code TEXT NOT NULL,
    target_type TEXT NOT NULL,
    target_id INTEGER NOT NULL,
    str_1 TEXT NOT NULL DEFAULT '',
    str_2 TEXT NOT NULL DEFAULT '',
    str_3 TEXT NOT NULL DEFAULT '',
    str_4 TEXT NOT NULL DEFAULT '',
    str_5 TEXT NOT NULL DEFAULT '',
    num_1 REAL NOT NULL DEFAULT 0,
    num_2 REAL NOT NULL DEFAULT 0,
    num_3 REAL NOT NULL DEFAULT 0,
    num_4 REAL NOT NULL DEFAULT 0,
    num_5 REAL NOT NULL DEFAULT 0,
    date_1 TEXT,
    date_2 TEXT,
    date_3 TEXT,
    extra_json TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE IF NOT EXISTS ext_2 (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    feature_code TEXT NOT NULL,
    target_type TEXT NOT NULL,
    target_id INTEGER NOT NULL,
    str_1 TEXT NOT NULL DEFAULT '',
    str_2 TEXT NOT NULL DEFAULT '',
    str_3 TEXT NOT NULL DEFAULT '',
    str_4 TEXT NOT NULL DEFAULT '',
    str_5 TEXT NOT NULL DEFAULT '',
    num_1 REAL NOT NULL DEFAULT 0,
    num_2 REAL NOT NULL DEFAULT 0,
    num_3 REAL NOT NULL DEFAULT 0,
    num_4 REAL NOT NULL DEFAULT 0,
    num_5 REAL NOT NULL DEFAULT 0,
    date_1 TEXT,
    date_2 TEXT,
    date_3 TEXT,
    extra_json TEXT NOT NULL DEFAULT '{}'
);

-- 20. carts & 21. cart_items
CREATE TABLE IF NOT EXISTS carts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    buyer_id INTEGER REFERENCES buyers(id),
    agent_id INTEGER REFERENCES ai_agents(id),
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    agent_source TEXT NOT NULL DEFAULT '',
    expires_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS cart_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    cart_id INTEGER NOT NULL REFERENCES carts(id),
    product_id INTEGER NOT NULL REFERENCES products(id),
    variant_id INTEGER REFERENCES product_variants(id),
    quantity INTEGER NOT NULL DEFAULT 1,
    unit_price INTEGER NOT NULL DEFAULT 0
);

-- 22. inventory_reservations & 23. inventory_logs
CREATE TABLE IF NOT EXISTS inventory_reservations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_id INTEGER NOT NULL REFERENCES products(id),
    variant_id INTEGER REFERENCES product_variants(id),
    cart_id INTEGER NOT NULL REFERENCES carts(id),
    quantity INTEGER NOT NULL DEFAULT 1,
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    expires_at TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS inventory_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_id INTEGER NOT NULL REFERENCES products(id),
    variant_id INTEGER REFERENCES product_variants(id),
    change_qty INTEGER NOT NULL,
    reason TEXT NOT NULL,
    ref_type TEXT NOT NULL DEFAULT '',
    ref_id INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 24. orders & 25. order_items
CREATE TABLE IF NOT EXISTS orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_no TEXT NOT NULL UNIQUE,
    buyer_id INTEGER REFERENCES buyers(id),
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    supply_amount INTEGER NOT NULL DEFAULT 0,
    vat_amount INTEGER NOT NULL DEFAULT 0,
    total_amount INTEGER NOT NULL DEFAULT 0,
    shipping_fee INTEGER NOT NULL DEFAULT 0,
    discount_amount INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'PENDING',
    payment_source TEXT NOT NULL DEFAULT 'USER_WEB',
    ai_agent_id INTEGER REFERENCES ai_agents(id),
    buyer_mandate_id INTEGER REFERENCES buyer_agent_mandates(id),
    idempotency_key TEXT NOT NULL UNIQUE,
    agent_source TEXT NOT NULL DEFAULT '',
    ai_rationale TEXT NOT NULL DEFAULT '',
    comparison_snapshot TEXT NOT NULL DEFAULT '{}',
    seller_confirmation_status TEXT NOT NULL DEFAULT 'NOT_REQUIRED',
    seller_confirmed_at TEXT,
    confirmation_method TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS order_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER NOT NULL REFERENCES orders(id),
    product_id INTEGER NOT NULL REFERENCES products(id),
    variant_id INTEGER REFERENCES product_variants(id),
    quantity INTEGER NOT NULL DEFAULT 1,
    unit_price INTEGER NOT NULL DEFAULT 0,
    product_snapshot TEXT NOT NULL DEFAULT '{}'
);

-- 26. payments & 27. payment_refunds & 28. shipments
CREATE TABLE IF NOT EXISTS payments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER NOT NULL REFERENCES orders(id),
    pg_provider TEXT NOT NULL,
    pg_transaction_id TEXT NOT NULL DEFAULT '',
    amount INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'READY',
    idempotency_key TEXT NOT NULL UNIQUE,
    paid_at TEXT
);

CREATE TABLE IF NOT EXISTS payment_refunds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    payment_id INTEGER NOT NULL REFERENCES payments(id),
    order_id INTEGER NOT NULL REFERENCES orders(id),
    amount INTEGER NOT NULL DEFAULT 0,
    reason TEXT NOT NULL DEFAULT '',
    refund_account_snapshot TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'REQUESTED',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS shipments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER NOT NULL REFERENCES orders(id),
    carrier TEXT NOT NULL DEFAULT '',
    tracking_no TEXT NOT NULL DEFAULT '',
    shipped_at TEXT,
    delivered_at TEXT,
    status TEXT NOT NULL DEFAULT 'READY'
);

-- 29. ai_purchase_attempts
CREATE TABLE IF NOT EXISTS ai_purchase_attempts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    buyer_id INTEGER REFERENCES buyers(id),
    agent_id INTEGER REFERENCES ai_agents(id),
    product_id INTEGER REFERENCES products(id),
    mandate_id INTEGER REFERENCES buyer_agent_mandates(id),
    result TEXT NOT NULL,
    reject_reason TEXT NOT NULL DEFAULT '',
    amount INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 30. reviews & 31. inquiries & 32. seller_inquiries
CREATE TABLE IF NOT EXISTS reviews (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_id INTEGER NOT NULL REFERENCES products(id),
    buyer_id INTEGER NOT NULL REFERENCES buyers(id),
    order_id INTEGER REFERENCES orders(id),
    rating INTEGER NOT NULL DEFAULT 5,
    title TEXT NOT NULL DEFAULT '',
    content TEXT NOT NULL DEFAULT '',
    is_verified_purchase INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS inquiries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_id INTEGER NOT NULL REFERENCES products(id),
    buyer_id INTEGER REFERENCES buyers(id),
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    type TEXT NOT NULL DEFAULT 'PRODUCT',
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    answer TEXT NOT NULL DEFAULT '',
    first_response_at TEXT,
    status TEXT NOT NULL DEFAULT 'RECEIVED',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS seller_inquiries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    shop_id INTEGER REFERENCES shops(id),
    type TEXT NOT NULL DEFAULT 'GENERAL',
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    attachment_url TEXT NOT NULL DEFAULT '',
    is_public INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'RECEIVED',
    admin_id INTEGER REFERENCES admins(id),
    first_response_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 33. notices & 34. faqs
CREATE TABLE IF NOT EXISTS notices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    category TEXT NOT NULL DEFAULT 'NOTICE',
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    starts_at TEXT,
    ends_at TEXT,
    admin_id INTEGER REFERENCES admins(id),
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS faqs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    category TEXT NOT NULL DEFAULT 'GENERAL',
    question TEXT NOT NULL,
    answer TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1
);

-- 35. returns_refunds & 36. disputes & 37. reports
CREATE TABLE IF NOT EXISTS returns_refunds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER NOT NULL REFERENCES orders(id),
    buyer_id INTEGER NOT NULL REFERENCES buyers(id),
    reason_code TEXT NOT NULL,
    reason_detail TEXT NOT NULL DEFAULT '',
    fault_party TEXT NOT NULL DEFAULT 'BUYER',
    return_shipping_fee INTEGER NOT NULL DEFAULT 0,
    return_fee_payer TEXT NOT NULL DEFAULT 'BUYER',
    status TEXT NOT NULL DEFAULT 'REQUESTED',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS disputes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER NOT NULL REFERENCES orders(id),
    buyer_id INTEGER NOT NULL REFERENCES buyers(id),
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    type TEXT NOT NULL,
    description TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'OPEN',
    admin_id INTEGER REFERENCES admins(id),
    resolved_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    reporter_id INTEGER NOT NULL,
    target_type TEXT NOT NULL,
    target_id INTEGER NOT NULL,
    reason TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'OPEN',
    admin_id INTEGER REFERENCES admins(id),
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 38. seller_trust_metrics
CREATE TABLE IF NOT EXISTS seller_trust_metrics (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL UNIQUE REFERENCES sellers(id),
    avg_rating REAL NOT NULL DEFAULT 0,
    review_count INTEGER NOT NULL DEFAULT 0,
    return_rate REAL NOT NULL DEFAULT 0,
    return_sample_count INTEGER NOT NULL DEFAULT 0,
    avg_response_min REAL NOT NULL DEFAULT 0,
    response_sample_count INTEGER NOT NULL DEFAULT 0,
    measured_since TEXT
);

-- 39. central_banners & 40. banner_applications
CREATE TABLE IF NOT EXISTS central_banners (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    product_id INTEGER REFERENCES products(id),
    title TEXT NOT NULL,
    image_url TEXT NOT NULL DEFAULT '',
    link_url TEXT NOT NULL DEFAULT '',
    starts_at TEXT,
    ends_at TEXT,
    status TEXT NOT NULL DEFAULT 'PENDING',
    admin_id INTEGER REFERENCES admins(id),
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS banner_applications (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    product_id INTEGER REFERENCES products(id),
    reason TEXT NOT NULL DEFAULT '',
    completeness_score INTEGER NOT NULL DEFAULT 0,
    recent_order_count INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'RECEIVED',
    admin_id INTEGER REFERENCES admins(id),
    decided_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 41. campaigns & 42. applications
CREATE TABLE IF NOT EXISTS campaigns (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    starts_at TEXT,
    ends_at TEXT,
    quota INTEGER NOT NULL DEFAULT 0,
    benefit_text TEXT NOT NULL DEFAULT '',
    is_active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS applications (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    type TEXT NOT NULL DEFAULT 'CSHOP_ALLOC',
    seller_id INTEGER REFERENCES sellers(id),
    shop_id INTEGER REFERENCES shops(id),
    campaign_id INTEGER REFERENCES campaigns(id),
    payload TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'RECEIVED',
    reviewer_id INTEGER REFERENCES admins(id),
    decided_at TEXT,
    reject_reason TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 43. pg_accounts & 44. partner_commissions
CREATE TABLE IF NOT EXISTS pg_accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    shop_id INTEGER NOT NULL REFERENCES shops(id),
    pg_provider TEXT NOT NULL,
    mid TEXT NOT NULL,
    is_partner INTEGER NOT NULL DEFAULT 1,
    fee_rate_snapshot REAL NOT NULL DEFAULT 0,
    webhook_secret_hash TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'ACTIVE'
);

CREATE TABLE IF NOT EXISTS partner_commissions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    period_start TEXT NOT NULL,
    period_end TEXT NOT NULL,
    pg_provider TEXT NOT NULL,
    basis_amount INTEGER NOT NULL DEFAULT 0,
    commission_rate REAL NOT NULL DEFAULT 0,
    commission_amount INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'PENDING',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 45. credit_wallets & 46. ai_credit_wallets & 47. credit_lots & 48. credit_ledger & 49. point_purchases
CREATE TABLE IF NOT EXISTS credit_wallets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL UNIQUE REFERENCES sellers(id),
    purchased_balance INTEGER NOT NULL DEFAULT 0,
    free_balance INTEGER NOT NULL DEFAULT 0,
    daily_limit INTEGER NOT NULL DEFAULT 100000
);

CREATE TABLE IF NOT EXISTS ai_credit_wallets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL UNIQUE REFERENCES sellers(id),
    balance INTEGER NOT NULL DEFAULT 0,
    daily_limit INTEGER NOT NULL DEFAULT 10000
);

CREATE TABLE IF NOT EXISTS credit_lots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    currency TEXT NOT NULL DEFAULT 'C_POINT',
    balance_type TEXT NOT NULL DEFAULT 'FREE',
    original_amount INTEGER NOT NULL DEFAULT 0,
    remaining_amount INTEGER NOT NULL DEFAULT 0,
    source_type TEXT NOT NULL DEFAULT '',
    source_ref_id INTEGER NOT NULL DEFAULT 0,
    config_snapshot TEXT NOT NULL DEFAULT '{}',
    expires_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS credit_ledger (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    currency TEXT NOT NULL DEFAULT 'C_POINT',
    balance_type TEXT NOT NULL DEFAULT 'FREE',
    tx_type TEXT NOT NULL,
    amount INTEGER NOT NULL,
    balance_after INTEGER NOT NULL,
    ref_type TEXT NOT NULL DEFAULT '',
    ref_id INTEGER NOT NULL DEFAULT 0,
    idempotency_key TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS point_purchases (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_id INTEGER NOT NULL REFERENCES sellers(id),
    shop_id INTEGER REFERENCES shops(id),
    points INTEGER NOT NULL,
    supply_amount INTEGER NOT NULL,
    vat_amount INTEGER NOT NULL,
    total_amount INTEGER NOT NULL,
    points_per_krw REAL NOT NULL DEFAULT 1.0,
    pg_provider TEXT NOT NULL DEFAULT '',
    pg_transaction_id TEXT NOT NULL DEFAULT '',
    tax_invoice_no TEXT NOT NULL DEFAULT '',
    cash_receipt_no TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'READY',
    idempotency_key TEXT NOT NULL UNIQUE,
    paid_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 50. notification_events & 51. device_tokens
CREATE TABLE IF NOT EXISTS notification_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_type TEXT NOT NULL,
    user_id INTEGER NOT NULL,
    type TEXT NOT NULL,
    ref_type TEXT NOT NULL DEFAULT '',
    ref_id INTEGER NOT NULL DEFAULT 0,
    channel TEXT NOT NULL,
    sent_at TEXT,
    result TEXT NOT NULL DEFAULT 'PENDING'
);

CREATE TABLE IF NOT EXISTS device_tokens (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_type TEXT NOT NULL,
    user_id INTEGER NOT NULL,
    platform TEXT NOT NULL,
    token TEXT NOT NULL UNIQUE,
    is_active INTEGER NOT NULL DEFAULT 1,
    last_used_at TEXT
);

-- 52. api_keys & 53. webhooks
CREATE TABLE IF NOT EXISTS api_keys (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_type TEXT NOT NULL,
    owner_id INTEGER NOT NULL,
    key_hash TEXT NOT NULL UNIQUE,
    scopes TEXT NOT NULL DEFAULT 'read',
    expires_at TEXT,
    last_used_at TEXT,
    status TEXT NOT NULL DEFAULT 'ACTIVE'
);

CREATE TABLE IF NOT EXISTS webhooks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_type TEXT NOT NULL,
    owner_id INTEGER NOT NULL,
    event_type TEXT NOT NULL,
    target_url TEXT NOT NULL,
    payload TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'PENDING',
    retry_count INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 54. search_logs & 55. index_jobs
CREATE TABLE IF NOT EXISTS search_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    agent_id INTEGER REFERENCES ai_agents(id),
    query TEXT NOT NULL,
    category_code TEXT NOT NULL DEFAULT '',
    result_count INTEGER NOT NULL DEFAULT 0,
    clicked_product_id INTEGER REFERENCES products(id),
    order_id INTEGER REFERENCES orders(id),
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS index_jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_id INTEGER NOT NULL REFERENCES products(id),
    job_type TEXT NOT NULL DEFAULT 'UPSERT',
    status TEXT NOT NULL DEFAULT 'PENDING',
    retry_count INTEGER NOT NULL DEFAULT 0,
    last_error TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 56. terms_agreements & 57. privacy_requests & 58. audit_logs
CREATE TABLE IF NOT EXISTS terms_agreements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_type TEXT NOT NULL,
    user_id INTEGER NOT NULL,
    document_type TEXT NOT NULL,
    document_version TEXT NOT NULL,
    agreed_at TEXT NOT NULL DEFAULT (datetime('now')),
    ip_address TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS privacy_requests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    buyer_id INTEGER NOT NULL REFERENCES buyers(id),
    type TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'RECEIVED',
    admin_id INTEGER REFERENCES admins(id),
    completed_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS audit_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    admin_id INTEGER REFERENCES admins(id),
    actor_type TEXT NOT NULL,
    actor_id INTEGER NOT NULL,
    action TEXT NOT NULL,
    target_type TEXT NOT NULL DEFAULT '',
    target_id INTEGER NOT NULL DEFAULT 0,
    before_json TEXT NOT NULL DEFAULT '{}',
    after_json TEXT NOT NULL DEFAULT '{}',
    ip_address TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Indexes
CREATE INDEX IF NOT EXISTS idx_products_shop_status ON products(shop_id, status);
CREATE INDEX IF NOT EXISTS idx_products_category ON products(category_code);
CREATE INDEX IF NOT EXISTS idx_orders_shop ON orders(shop_id, payment_source);
CREATE INDEX IF NOT EXISTS idx_applications_type_status ON applications(type, status);

-- Seed default configs & categories
INSERT OR IGNORE INTO admin_configs (config_key, config_value, value_type, description) VALUES
('welcome_points_signup', '3000', 'INT', '판매자 가입 시 웰컴 C포인트'),
('welcome_points_first_product', '2000', 'INT', '첫 상품 등록 시 웰컴 C포인트'),
('welcome_points_ai_exposure', '1000', 'INT', '첫 AI 검색 노출 확인 시 웰컴 C포인트'),
('ai_checkout_enabled', 'false', 'BOOL', 'AI 자동 결제 글로벌 활성화 여부 (1차는 장바구니까지)');

INSERT OR IGNORE INTO categories (code, name_ko, name_en, name_ja, name_zh, name_es, sort_order) VALUES
('digital', '디지털/가전', 'Electronics', 'デジタル家電', '数码家电', 'Electrónica', 1),
('living', '생활/주방', 'Living & Kitchen', '生活・キッチン', '家居厨房', 'Hogar', 2),
('beauty', '뷰티/케어', 'Beauty & Care', 'ビューティー', '美妆个护', 'Belleza', 3),
('food', '식품/건강', 'Food & Health', '食品・健康', '食品健康', 'Alimentos', 4),
('fashion', '패션/잡화', 'Fashion', 'ファッション', '服饰箱包', 'Moda', 5);
