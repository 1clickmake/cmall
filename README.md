[English](#english) · [한국어](#한국어)

---

<a id="english"></a>

# Cmall (CShop Multi-Tenant AI Commerce Hub)

**Cmall** is a Shopify-style multi-tenant CShop builder and AI-agent-ready product data hub written in Rust (`axum` + `SQLite`).

## Features
- **Google-style Centered Search (`/`)**: Minimalist product search entry with clean header (`로그인`, `관리자`, `CShop 신청`).
- **CShop Partner Application (`/apply`)**: Multi-tenant store onboarding stored in `applications` (`CSHOP_ALLOC`) with instant admin review.
- **Auth & Admin Console (`/login`, `/admin`)**: Session-based authentication (`sellers` / `admins`) and approval workflow that provisions `sellers`, `shops`, `shop_settings`, `credit_wallets`, and `ai_credit_wallets`.
- **58-Table Commerce & AI Schema (`migrations/001_init.sql`)**: Full relational schema covering sellers, multi-shop tenants, AI agents & buyer mandates, multilingual products, inventory reservations, orders/payments/shipments, C-Point & AI-credit ledgers, webhooks, API keys, and audit logs.

## Quick Start
```bash
cargo build --release
CMALL_PORT=8082 CMALL_DB=cmall.db ./target/release/cmall
```

---

<a id="한국어"></a>

# Cmall (CShop 분양형 멀티테넌트 AI 커머스 허브)

**Cmall**은 Rust(`axum` + `SQLite`)로 구축된 쇼피파이(Shopify) 스타일의 분양형 CShop 플랫폼 및 AI 에이전트 연동 상품 데이터 허브입니다.

## 주요 기능
- **구글 스타일 센터 상품 검색 (`/`)**: 중앙 검색창 중심의 깔끔한 메인 화면과 간결한 상단 헤더(`로그인`, `관리자`, `CShop 신청`).
- **CShop 분양 신청 폼 (`/apply`)**: `applications`(`CSHOP_ALLOC`) 기반 상점 분양 신청 및 관리자 승인 연동.
- **로그인 및 관리자 콘솔 (`/login`, `/admin`)**: 세션 인증 및 분양 신청 승인 시 `sellers`, `shops`, `shop_settings`, `credit_wallets`, `ai_credit_wallets` 자동 생성.
- **58개 통합 데이터베이스 스키마 (`migrations/001_init.sql`)**: 판매자·상점·관리자·구매자·AI 에이전트 위임(Mandate)·다국어 상품·재고 예약·주문/결제/배송·C포인트/AI크레딧 원장·웹훅·감사로그까지 포함한 전체 테이블 구조.

## 실행 방법
```bash
cargo build --release
CMALL_PORT=8082 CMALL_DB=cmall.db ./target/release/cmall
```
