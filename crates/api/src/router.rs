use crate::state::AppState;
use axum::{extract::State, routing::get, Json, Router};
use serde_json::{json, Value};
use tower_http::{classify::ServerErrorsFailureClass::StatusCode, trace::TraceLayer};

pub fn build(state: AppState) -> Router {
    Router
        .new()
        .route("/health", get(health))
        .route("/version", get(version))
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
