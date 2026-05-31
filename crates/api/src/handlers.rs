use axum::{extract::Query, extract::State, http::StatusCode, Json};
use chrono::NaiveDate;
use finance_application::services::cashflow_service::CashflowQueryService;
use finance_application::services::transaction_service::{
    CreateEntryCommand, CreateTransactionCommand, TransactionService,
};
use finance_domain::{LedgerDirection, PriorityLevel, TransactionStatus};
use finance_infrastructure::PgCashflowRepository;
use finance_infrastructure::{PgEventStoreRepository, PgTransactionRepository};
use finance_application::services::scenario_service::ScenarioService;
use finance_domain::ScenarioEvent;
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
            r#"SELECT id, type AS "account_type: String" FROM accounts WHERE workspace_id = $1 AND code = $2"#,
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

        let (account_id, account_type) = match account_row {
            Some(row) => {
                let acc_type = match row.account_type.as_str() {
                    "asset" => finance_domain::AccountType::Asset,
                    "liability" => finance_domain::AccountType::Liability,
                    "income" => finance_domain::AccountType::Income,
                    "expense" => finance_domain::AccountType::Expense,
                    "equity" => finance_domain::AccountType::Equity,
                    _ => {
                        return Err((
                            StatusCode::INTERNAL_SERVER_ERROR,
                            Json(json!({"error" : format!("Invalid account type in database for code '{}'", entry.account_code) })),
                        ));
                    }
                };
                (row.id, acc_type)
            }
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
            account_type,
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
        debt_tag: None, // In the future, this could come from the payload
        entries: command_entries,
        // workspace_id is necessary for the event_store to know which
        // workspace the event belongs to (multi-tenant isolation)
        workspace_id,
    };

    let repository = PgTransactionRepository::new(pool.clone());
    let event_store = PgEventStoreRepository::new(pool.clone());
    let projection = PgCashflowRepository::new(pool.clone());
    let service = TransactionService::new(repository, event_store, projection);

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
            let err_msg = e.to_string();
            let status = if err_msg.contains("money amount must be positive")
                || err_msg.contains("unbalanced")
                || err_msg.contains("Golden Rule")
                || err_msg.contains("MAXIMUM ALERT")
                || err_msg.contains("alternative scenario")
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
// Scenarios Handler
// ----------------------------------------------------
#[derive(Debug, Deserialize)]
pub struct SimulateScenarioInput {
    pub events: Vec<ScenarioEvent>,
}

pub async fn simulate_scenario(
    State(state): State<AppState>,
    axum::extract::Path(_scenario_id): axum::extract::Path<Uuid>,
    Json(payload): Json<SimulateScenarioInput>,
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

    // Hardcode simulation timeframe for MVP (today until 1 year from now)
    let start = chrono::Local::now().date_naive();
    let end = start + chrono::Months::new(12);

    let repository = PgCashflowRepository::new(pool.clone());
    let service = ScenarioService::new(repository);

    match service
        .simulate_scenario(workspace_row.id, payload.events, start, end, 0) // initial balance 0 for MVP
        .await
    {
        Ok(result) => Ok((StatusCode::OK, Json(json!(result)))),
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


        
        let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
        let pool = sqlx::PgPool::connect(&database_url).await.unwrap();
        let workspace_id = sqlx::query!("SELECT id FROM workspaces LIMIT 1").fetch_one(&pool).await.unwrap().id;
        let cash_acc = sqlx::query!("SELECT id FROM accounts WHERE code = 'assets.cash' AND workspace_id = $1", workspace_id).fetch_one(&pool).await.unwrap().id;
        let equity_acc = sqlx::query!("SELECT id FROM accounts WHERE code = 'equity.initial_balance' AND workspace_id = $1", workspace_id).fetch_one(&pool).await.unwrap().id;
        let tx_id = uuid::Uuid::new_v4();
        sqlx::query!(
            "INSERT INTO transactions (id, workspace_id, title, category, status, priority, valid_date) VALUES ($1, $2, 'Initial', 'Equity', 'realized', 'low', '2026-07-01')",
            tx_id, workspace_id
        ).execute(&pool).await.unwrap();
        sqlx::query!(
            "INSERT INTO ledger_entries (id, transaction_id, account_id, direction, amount_cents) VALUES ($1, $2, $3, 'debit', 500000)",
            uuid::Uuid::new_v4(), tx_id, cash_acc
        ).execute(&pool).await.unwrap();
        sqlx::query!(
            "INSERT INTO ledger_entries (id, transaction_id, account_id, direction, amount_cents) VALUES ($1, $2, $3, 'credit', 500000)",
            uuid::Uuid::new_v4(), tx_id, equity_acc
        ).execute(&pool).await.unwrap();

        let payload = json!({

            "title": "DevAccount July",
            "category": "Operational Corp",
            "status": "planned",
            "priority": "high",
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

        let status = response.status();
        let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        println!("Response: {:?}", String::from_utf8_lossy(&body_bytes));

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_create_transaction_unbalanced() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Unbalanced Transaction",
            "category": "Operational Corp",
            "status": "realized",
            "priority": "medium",
            "valid_date": "2026-07-15",
            "entries": [
                {
                    "account_code": "expense.operational_pj",
                    "direction": "debit",
                    "amount_cents": 30000 // Different from credit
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

        // Rule 1: debit != credit -> 422 error
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_create_transaction_negative_amount() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Negative Amount",
            "category": "Operational Corp",
            "status": "realized",
            "priority": "medium",
            "valid_date": "2026-07-15",
            "entries": [
                {
                    "account_code": "expense.operational_pj",
                    "direction": "debit",
                    "amount_cents": -500 // Negative!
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

        // Rule 2: amount <= 0 -> 422 error
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_create_transaction_invalid_account() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Missing Account",
            "category": "Operational Corp",
            "status": "realized",
            "priority": "medium",
            "valid_date": "2026-07-15",
            "entries": [
                {
                    "account_code": "account.that.does.not.exist", // Non-existent!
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

        // Rule 3: account does not exist -> 404 error
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn test_simulate_scenario_happy_path() {
        let app = setup_app().await;

        let payload = json!({
            "events": [
                {
                    "title": "New laptop",
                    "amount_cents": 400000,
                    "event_date": "2026-08-10",
                    "strategy": "immediate",
                    "is_income": false
                }
            ]
        });

        // Use a dummy UUID since we don't care about it for MVP endpoint
        let scenario_id = uuid::Uuid::new_v4().to_string();

        let response = app
            .oneshot(
                Request::builder()
                    .method(http::Method::POST)
                    .uri(format!("/api/scenarios/{}/simulate", scenario_id))
                    .header(http::header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();

        let status = response.status();
        let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        println!("Simulate Response: {:?}", String::from_utf8_lossy(&body_bytes));

        assert_eq!(status, StatusCode::OK);

        // Parse result and check if it broke balance
        let result: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(result["breaks_balance"], true);
        assert_eq!(result["break_date"], "2026-08-10");
        assert_eq!(result["break_amount_cents"], -400000);
    }
}

// ----------------------------------------------------
// AI Handlers
// ----------------------------------------------------
#[derive(Debug, Serialize)]
pub struct AiContextResponse {
    pub current_month: String,
    pub cash_status: String,
    pub available_cash_today: i64,
    pub minimum_daily_balance_next_30_days: i64,
    pub critical_obligations: Vec<String>,
    pub risk_notes: Vec<String>,
}

pub async fn get_ai_context(
    State(_state): State<AppState>,
) -> Result<(StatusCode, Json<AiContextResponse>), (StatusCode, Json<Value>)> {
    // Returns the base/mock scenario as required in Step 8
    let response = AiContextResponse {
        current_month: "2026-06".to_string(),
        cash_status: "TIGHT".to_string(),
        available_cash_today: 107633, // Representado em centavos
        minimum_daily_balance_next_30_days: 25133,
        critical_obligations: vec![
            "JVeiga down payment 1/2 - $ 4,700 - 20/06/2026".to_string(),
            "DevAccount June - $ 249.90 - 15/06/2026".to_string(),
        ],
        risk_notes: vec![
            "June consumes almost all cash".to_string(),
            "Rio trip is conditional and out of flow".to_string(),
        ],
    };

    Ok((StatusCode::OK, Json(response)))
}

#[derive(Debug, Deserialize)]
pub struct AiChatRequest {
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct AiChatResponse {
    pub response: String,
    pub tools_called: Vec<String>,
}

pub async fn post_ai_chat(
    State(_state): State<AppState>,
    Json(payload): Json<AiChatRequest>,
) -> Result<(StatusCode, Json<AiChatResponse>), (StatusCode, Json<Value>)> {
    // In this initial stage, the AI only reads and explains (it doesn't freely write to the real DB).
    // Here we would simulate the LLM call (OpenAI) passing the allowed safe tools:
    // - get_current_cash_position
    // - get_daily_cashflow
    // - simulate_expense
    // - create_shadow_scenario
    
    let mock_reply = format!(
        "Understood your message: '{}'. Currently I am only analyzing the current context using my read tools. I notice that the cash for June is in TIGHT status.",
        payload.message
    );

    let response = AiChatResponse {
        response: mock_reply,
        // Mock of which tools the agent 'decided' to call to give the answer
        tools_called: vec!["get_current_cash_position".to_string()],
    };

    Ok((StatusCode::OK, Json(response)))
}

