use axum::{extract::Query, extract::State, http::StatusCode, Json};
use chrono::NaiveDate;
use finance_application::services::cashflow_service::CashflowQueryService;
use finance_application::services::transaction_service::{
    CreateEntryCommand, CreateTransactionCommand, TransactionService,
};
use finance_domain::{LedgerDirection, PriorityLevel, TransactionStatus};
use finance_infrastructure::PgCashflowRepository;
use finance_infrastructure::{PgEventStoreRepository, PgTransactionRepository};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::state::AppState;

// ----------------------------------------------------
// DTOs HTTP
// ----------------------------------------------------
#[derive(Debug, Deserialize)]
pub struct CreateTransactionInput {
    pub title: String,
    pub category: String,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub valid_date: NaiveDate,
    pub entries: Vec<CreateEntryInput>,
}

#[derive(Debug, Deserialize)]
pub struct CreateEntryInput {
    pub account_code: String,
    pub direction: LedgerDirection,
    pub amount_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct CreateTransactionResponse {
    pub id: Uuid,
    pub title: String,
    pub status: TransactionStatus,
    pub projected_in_cashflow: bool,
}

// ----------------------------------------------------
// Function Handler
// ----------------------------------------------------
pub async fn create_transaction(
    State(state): State<AppState>,
    Json(payload): Json<CreateTransactionInput>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    let pool = &state.pool;

    let workspace_row = sqlx::query!("SELECT id FROM workspaces ORDER BY created_at LIMIT 1")
        .fetch_one(pool)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Failed to fetch workspace: {e}") })),
            )
        })?;
    let workspace_id = workspace_row.id;

    let mut command_entries = Vec::with_capacity(payload.entries.len());

    for entry in payload.entries {
        let account_row = sqlx::query!(
            "SELECT id FROM accounts WHERE workspace_id = $1 AND code = $2",
            workspace_id,
            entry.account_code
        )
        .fetch_optional(pool)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": format!("Database error: {e}")})),
            )
        })?;

        let account_id = match account_row {
            Some(row) => row.id,
            None => {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(json!({"error" : format!("Account code '{}' not found",
                    entry.account_code) })),
                ));
            }
        };

        command_entries.push(CreateEntryCommand {
            account_id,
            direction: entry.direction,
            amount_cents: entry.amount_cents,
        });
    }

    let command = CreateTransactionCommand {
        title: payload.title.clone(),
        category: payload.category,
        status: payload.status.clone(),
        priority: payload.priority,
        valid_date: payload.valid_date,
        entries: command_entries,
        // workspace_id é necessário para que o event_store saiba a qual
        // workspace o evento pertence (isolamento multi-tenant)
        workspace_id,
    };

    let repository = PgTransactionRepository::new(pool.clone());
    let event_store = PgEventStoreRepository::new(pool.clone());
    let service = TransactionService::new(repository, event_store);

    match service.execute(command).await {
        Ok(result) => Ok((
            StatusCode::CREATED,
            Json(json!(CreateTransactionResponse {
                id: result.transaction_id,
                title: payload.title,
                status: payload.status,
                projected_in_cashflow: result.projected_in_cashflow,
            })),
        )),
        Err(e) => {
            let status = if e.to_string().contains("money amount must be positive")
                || e.to_string().contains("unbalanced")
            {
                StatusCode::UNPROCESSABLE_ENTITY
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };

            Err((status, Json(json!({ "error": e.to_string() }))))
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct DailyCashflowParams {
    pub start: NaiveDate,
    pub end: NaiveDate,
    #[serde(default)]
    pub initial_balance_cents: i64,
}

pub async fn get_daily_cashflow(
    State(state): State<AppState>,
    Query(params): Query<DailyCashflowParams>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    let pool = &state.pool;

    let workspace_row = sqlx::query!("SELECT id FROM workspaces ORDER BY created_at LIMIT 1")
        .fetch_one(pool)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Failed to fetch workspace: {e}") })),
            )
        })?;

    let repository = PgCashflowRepository::new(pool.clone());
    let service = CashflowQueryService::new(repository);

    match service
        .get_daily_cashflow(
            workspace_row.id,
            params.start,
            params.end,
            params.initial_balance_cents,
        )
        .await
    {
        Ok(cashflow) => Ok((StatusCode::OK, Json(json!(cashflow)))),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )),
    }
}

// ----------------------------------------------------
// Tests
// ----------------------------------------------------
#[cfg(test)]
mod tests {
    use crate::{router, state::AppState};
    use axum::{
        body::Body,
        http::{self, Request, StatusCode},
    };
    use serde_json::json;
    use tower::ServiceExt;

    // Helper to spin up the router with a real database connection
    async fn setup_app() -> axum::Router {
        // Load env for database URL
        dotenvy::dotenv().ok();
        let database_url =
            std::env::var("DATABASE_URL").expect("DATABASE_URL must be set for tests");

        let pool = sqlx::PgPool::connect(&database_url)
            .await
            .expect("Failed to connect to db");

        router::build(AppState { pool })
    }

    #[tokio::test]
    async fn test_create_transaction_happy_path() {
        let app = setup_app().await;

        let payload = json!({
            "title": "ContaDev julho",
            "category": "Operacional PJ",
            "status": "previsto",
            "priority": "alta",
            "valid_date": "2026-07-15",
            "entries": [
                {
                    "account_code": "expense.operational_pj",
                    "direction": "debit",
                    "amount_cents": 24990
                },
                {
                    "account_code": "assets.cash",
                    "direction": "credit",
                    "amount_cents": 24990
                }
            ]
        });

        let response = app
            .oneshot(
                Request::builder()
                    .method(http::Method::POST)
                    .uri("/api/transactions")
                    .header(http::header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CREATED);
    }

    #[tokio::test]
    async fn test_create_transaction_unbalanced() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Unbalanced Transaction",
            "category": "Operacional PJ",
            "status": "realizado",
            "priority": "media",
            "valid_date": "2026-07-15",
            "entries": [
                {
                    "account_code": "expense.operational_pj",
                    "direction": "debit",
                    "amount_cents": 30000 // Diferente do credit
                },
                {
                    "account_code": "assets.cash",
                    "direction": "credit",
                    "amount_cents": 20000
                }
            ]
        });

        let response = app
            .oneshot(
                Request::builder()
                    .method(http::Method::POST)
                    .uri("/api/transactions")
                    .header(http::header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();

        // Regra 1: debit != credit -> erro 422
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_create_transaction_negative_amount() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Negative Amount",
            "category": "Operacional PJ",
            "status": "realizado",
            "priority": "media",
            "valid_date": "2026-07-15",
            "entries": [
                {
                    "account_code": "expense.operational_pj",
                    "direction": "debit",
                    "amount_cents": -500 // Negativo!
                },
                {
                    "account_code": "assets.cash",
                    "direction": "credit",
                    "amount_cents": -500
                }
            ]
        });

        let response = app
            .oneshot(
                Request::builder()
                    .method(http::Method::POST)
                    .uri("/api/transactions")
                    .header(http::header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();

        // Regra 2: amount <= 0 -> erro 422
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_create_transaction_invalid_account() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Missing Account",
            "category": "Operacional PJ",
            "status": "realizado",
            "priority": "media",
            "valid_date": "2026-07-15",
            "entries": [
                {
                    "account_code": "account.that.does.not.exist", // Inexistente!
                    "direction": "debit",
                    "amount_cents": 1000
                },
                {
                    "account_code": "assets.cash",
                    "direction": "credit",
                    "amount_cents": 1000
                }
            ]
        });

        let response = app
            .oneshot(
                Request::builder()
                    .method(http::Method::POST)
                    .uri("/api/transactions")
                    .header(http::header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();

        // Regra 3: conta não existe -> erro 404
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
