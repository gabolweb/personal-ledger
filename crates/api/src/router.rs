use crate::handlers::{create_transaction, get_daily_cashflow};
use crate::state::AppState;
use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use tower_http::trace::TraceLayer;

pub fn build(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/version", get(version))
        .route("/api/transactions", post(create_transaction))
        .route("/api/cashflow/daily", get(get_daily_cashflow))
        .route("/api/scenarios/{id}/simulate", post(crate::handlers::simulate_scenario))
        .route("/api/ai/context", get(crate::handlers::get_ai_context))
        .route("/api/ai/chat", post(crate::handlers::post_ai_chat))
        .with_state(state)
        .layer(TraceLayer::new_for_http())
}

async fn health(State(_state): State<AppState>) -> Json<Value> {
    Json(json!({
        "status": "ok"
    }))
}

async fn version() -> Json<Value> {
    Json(json!({
        "name": "finance-os",
        "version": env!("CARGO_PKG_VERSION")
    }))
}
