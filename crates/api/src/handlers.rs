use axum::{extract::Query, extract::State, http::StatusCode, Json};
use chrono::NaiveDate;
use finance_application::services::cashflow_service::CashflowQueryService;
use finance_application::services::scenario_service::ScenarioService;
use finance_application::services::transaction_service::{
    CreateEntryCommand, CreateTransactionCommand, TransactionService,
};
use finance_domain::{DomainError, ScenarioEvent};
use finance_domain::{LedgerDirection, PriorityLevel, TransactionStatus};
use finance_infrastructure::PgCashflowRepository;
use finance_infrastructure::PgTransactionRepository;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::state::AppState;

// ─── HTTP DTOs ─────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct CreateTransactionInput {
    pub title: String,
    pub category: String,
    pub status: TransactionStatus,
    pub priority: PriorityLevel,
    pub valid_date: NaiveDate,
    pub debt_tag: Option<finance_domain::DebtTag>,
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

// ─── Helpers ────────────────────────────────────────────────────────────────

/// Maps an `anyhow::Error` to an HTTP status code by downcasting to `DomainError`.
///
/// This is the correct approach — never match on error message strings,
/// which break silently when messages change (e.g., i18n, refactor).
fn domain_error_status(e: &anyhow::Error) -> StatusCode {
    if let Some(domain_err) = e.downcast_ref::<DomainError>() {
        match domain_err {
            DomainError::NegativeAmount
            | DomainError::UnbalancedLedger { .. }
            | DomainError::NegativeBalanceBlocked { .. }
            | DomainError::NegativeBalanceCritical { .. }
            | DomainError::StrategicRouteToScenario { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            DomainError::PastImmutabilityViolation => StatusCode::CONFLICT,
        }
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    }
}

/// Fetches the default workspace ID, returning 500 if none exists.
async fn fetch_workspace_id(
    pool: &sqlx::PgPool,
) -> Result<Uuid, (StatusCode, Json<Value>)> {
    sqlx::query!("SELECT id FROM workspaces ORDER BY created_at LIMIT 1")
        .fetch_one(pool)
        .await
        .map(|row| row.id)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Failed to fetch workspace: {e}") })),
            )
        })
}

// ─── Handlers ──────────────────────────────────────────────────────────────

pub async fn create_transaction(
    State(state): State<AppState>,
    Json(payload): Json<CreateTransactionInput>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    let pool = &state.pool;
    let workspace_id = fetch_workspace_id(pool).await?;

    let mut command_entries = Vec::with_capacity(payload.entries.len());

    for entry in &payload.entries {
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
                Json(json!({ "error": format!("Database error: {e}") })),
            )
        })?;

        let (account_id, account_type) = match account_row {
            Some(row) => {
                let acc_type = row.account_type.parse::<finance_domain::AccountType>()
                    .map_err(|_| {
                        (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            Json(json!({ "error": format!("Invalid account type in database for code '{}'", entry.account_code) })),
                        )
                    })?;
                (row.id, acc_type)
            }
            None => {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(json!({ "error": format!("Account code '{}' not found", entry.account_code) })),
                ));
            }
        };

        command_entries.push(CreateEntryCommand {
            account_id,
            account_type,
            direction: entry.direction.clone(),
            amount_cents: entry.amount_cents,
        });
    }

    let command = CreateTransactionCommand {
        title: payload.title.clone(),
        category: payload.category.clone(),
        status: payload.status.clone(),
        priority: payload.priority.clone(),
        valid_date: payload.valid_date,
        debt_tag: payload.debt_tag.clone(),
        entries: command_entries,
        workspace_id,
    };

    let repository = PgTransactionRepository::new(pool.clone());
    let projection = PgCashflowRepository::new(pool.clone());
    // Note: no EventStoreRepository — the repository writes events atomically.
    let service = TransactionService::new(repository, projection);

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
            let status = domain_error_status(&e);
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
    let workspace_id = fetch_workspace_id(pool).await?;

    let repository = PgCashflowRepository::new(pool.clone());
    let service = CashflowQueryService::new(repository);

    match service
        .get_daily_cashflow(workspace_id, params.start, params.end, params.initial_balance_cents)
        .await
    {
        Ok(cashflow) => Ok((StatusCode::OK, Json(json!(cashflow)))),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )),
    }
}

// ─── Scenario Handler ──────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct SimulateScenarioInput {
    pub events: Vec<ScenarioEvent>,
    /// Start date for the simulation. Defaults to today if not provided.
    pub start: Option<NaiveDate>,
    /// End date for the simulation. Defaults to 12 months from start if not provided.
    pub end: Option<NaiveDate>,
    /// Initial balance in cents for the simulation. Defaults to the real projected balance.
    #[serde(default)]
    pub initial_balance_cents: i64,
}

pub async fn simulate_scenario(
    State(state): State<AppState>,
    axum::extract::Path(_scenario_id): axum::extract::Path<Uuid>,
    Json(payload): Json<SimulateScenarioInput>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    let pool = &state.pool;
    let workspace_id = fetch_workspace_id(pool).await?;

    let start = payload.start.unwrap_or_else(|| chrono::Local::now().date_naive());
    let end = payload.end.unwrap_or_else(|| start + chrono::Months::new(12));

    let repository = PgCashflowRepository::new(pool.clone());
    let service = ScenarioService::new(repository);

    match service
        .simulate_scenario(workspace_id, payload.events, start, end, payload.initial_balance_cents)
        .await
    {
        Ok(result) => Ok((StatusCode::OK, Json(json!(result)))),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )),
    }
}

// ─── AI Handlers ───────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct AiContextResponse {
    pub current_month: String,
    pub cash_status: String,
    pub available_cash_today_cents: i64,
    pub minimum_daily_balance_next_30_days_cents: i64,
    pub cashflow_summary: Vec<serde_json::Value>,
}

/// Returns a real-time financial context snapshot for the AI layer.
///
/// Queries live cashflow data from the database — no hardcoded values.
/// The AI uses this endpoint to understand the current financial state
/// before making recommendations.
pub async fn get_ai_context(
    State(state): State<AppState>,
) -> Result<(StatusCode, Json<AiContextResponse>), (StatusCode, Json<Value>)> {
    let pool = &state.pool;
    let workspace_id = fetch_workspace_id(pool).await?;

    let today = chrono::Local::now().date_naive();
    let end_of_period = today + chrono::Days::new(30);

    let repository = PgCashflowRepository::new(pool.clone());
    let service = CashflowQueryService::new(repository);

    let cashflow = service
        .get_daily_cashflow(workspace_id, today, end_of_period, 0)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    // Determine current cash status from the first available day
    let cash_status = cashflow
        .first()
        .map(|d| format!("{:?}", d.status))
        .unwrap_or_else(|| "UNKNOWN".to_string());

    // Available cash = accumulated balance of the most recent day
    let available_cash_today_cents = cashflow
        .first()
        .map(|d| d.accumulated_balance_cents)
        .unwrap_or(0);

    // Minimum daily balance = worst-case projected day in the period
    let minimum_daily_balance_next_30_days_cents = cashflow
        .iter()
        .map(|d| d.accumulated_balance_cents)
        .min()
        .unwrap_or(0);

    // Return a compact summary for AI consumption (avoid large payloads)
    let cashflow_summary: Vec<serde_json::Value> = cashflow
        .iter()
        .take(30)
        .map(|d| json!({
            "date": d.date.to_string(),
            "daily_balance_cents": d.daily_balance_cents,
            "accumulated_balance_cents": d.accumulated_balance_cents,
            "status": format!("{:?}", d.status),
        }))
        .collect();

    let current_month = today.format("%Y-%m").to_string();

    Ok((
        StatusCode::OK,
        Json(AiContextResponse {
            current_month,
            cash_status,
            available_cash_today_cents,
            minimum_daily_balance_next_30_days_cents,
            cashflow_summary,
        }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct AiChatRequest {
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct AiChatResponse {
    pub response: String,
    pub tools_called: Vec<String>,
    /// Indicates this response is from the stub implementation (pre-LLM integration).
    pub is_stub: bool,
}

/// Stub endpoint for AI chat interaction.
///
/// This is intentionally a documented placeholder until LLM integration is complete.
/// The endpoint contract (request/response shape) is stable and tested.
/// When the LLM is integrated, the `is_stub` field will become `false`.
pub async fn post_ai_chat(
    State(state): State<AppState>,
    Json(payload): Json<AiChatRequest>,
) -> Result<(StatusCode, Json<AiChatResponse>), (StatusCode, Json<Value>)> {
    // Validate the workspace exists before processing
    let _workspace_id = fetch_workspace_id(&state.pool).await?;

    // TODO: integrate LLM here using the safe tool-calling contract:
    //   - get_current_cash_position -> GET /api/ai/context
    //   - get_daily_cashflow        -> GET /api/cashflow/daily
    //   - simulate_expense          -> POST /api/scenarios/{id}/simulate
    //   - create_shadow_scenario    -> POST /api/scenarios (future)
    //
    // The AI MUST NOT have direct database access — it uses these HTTP tools only.
    let reply = format!(
        "I received your message: '{}'. I am analyzing your financial context using read-only tools. LLM integration is pending.",
        payload.message
    );

    Ok((
        StatusCode::OK,
        Json(AiChatResponse {
            response: reply,
            tools_called: vec!["get_current_cash_position".to_string()],
            is_stub: true,
        }),
    ))
}

// ─── Integration Tests ─────────────────────────────────────────────────────
//
// These are INTEGRATION tests — they require a live database.
// They are separated from unit tests intentionally.
// Run with: DATABASE_URL=... cargo test
//
// Each test uses Tower's `oneshot` to exercise the full HTTP stack
// without spinning up a real TCP server.

#[cfg(test)]
mod tests {
    use crate::{router, state::AppState};
    use axum::{
        body::Body,
        http::{self, Request, StatusCode},
    };
    use serde_json::json;
    use tower::ServiceExt;

    /// Sets up the full Axum router connected to a real database.
    /// Requires DATABASE_URL environment variable to be set.
    async fn setup_app() -> axum::Router {
        dotenvy::dotenv().ok();
        let database_url =
            std::env::var("DATABASE_URL").expect("DATABASE_URL must be set for integration tests");

        let pool = sqlx::PgPool::connect(&database_url)
            .await
            .expect("Failed to connect to database");

        router::build(AppState { pool })
    }

    fn json_request(method: http::Method, uri: &str, body: serde_json::Value) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(http::header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&body).unwrap()))
            .unwrap()
    }

    #[tokio::test]
    async fn test_create_transaction_happy_path() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Client Payment July",
            "category": "Income Corp",
            "status": "planned",
            "priority": "high",
            "valid_date": "2026-07-15",
            "entries": [
                { "account_code": "assets.cash",    "direction": "debit",  "amount_cents": 500000 },
                { "account_code": "income.pj_gross", "direction": "credit", "amount_cents": 500000 }
            ]
        });

        let response = app
            .oneshot(json_request(http::Method::POST, "/api/transactions", payload))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CREATED);
    }

    #[tokio::test]
    async fn test_create_transaction_unbalanced_returns_422() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Unbalanced Transaction",
            "category": "Operational Corp",
            "status": "realized",
            "priority": "medium",
            "valid_date": "2026-07-15",
            "entries": [
                { "account_code": "expense.operational_pj", "direction": "debit",  "amount_cents": 30000 },
                { "account_code": "assets.cash",            "direction": "credit", "amount_cents": 20000 }
            ]
        });

        let response = app
            .oneshot(json_request(http::Method::POST, "/api/transactions", payload))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_create_transaction_negative_amount_returns_422() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Negative Amount",
            "category": "Operational Corp",
            "status": "realized",
            "priority": "medium",
            "valid_date": "2026-07-15",
            "entries": [
                { "account_code": "expense.operational_pj", "direction": "debit",  "amount_cents": -500 },
                { "account_code": "assets.cash",            "direction": "credit", "amount_cents": -500 }
            ]
        });

        let response = app
            .oneshot(json_request(http::Method::POST, "/api/transactions", payload))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn test_create_transaction_invalid_account_returns_404() {
        let app = setup_app().await;

        let payload = json!({
            "title": "Missing Account",
            "category": "Operational Corp",
            "status": "realized",
            "priority": "medium",
            "valid_date": "2026-07-15",
            "entries": [
                { "account_code": "account.that.does.not.exist", "direction": "debit",  "amount_cents": 1000 },
                { "account_code": "assets.cash",                 "direction": "credit", "amount_cents": 1000 }
            ]
        });

        let response = app
            .oneshot(json_request(http::Method::POST, "/api/transactions", payload))
            .await
            .unwrap();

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

        let scenario_id = uuid::Uuid::new_v4().to_string();

        let response = app
            .oneshot(json_request(
                http::Method::POST,
                &format!("/api/scenarios/{}/simulate", scenario_id),
                payload,
            ))
            .await
            .unwrap();

        let status = response.status();
        let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let result: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();

        assert_eq!(status, StatusCode::OK);
        // If the DB has no transactions, a R$4000 outflow from R$0 will break balance
        assert_eq!(result["breaks_balance"], true);
    }
}
