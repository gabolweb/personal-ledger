# Finance OS: Product & Architecture

## 1. Vision & Objective
Finance OS is an event-sourced financial operating system designed to merge personal and corporate finance management with strict enforcement of liquidity rules, specifically the **Cash Golden Rule** (Regra de Ouro do Caixa). It provides a deterministic, auditable, and resilient foundation for automated financial planning and AI-driven analysis.

## 2. Core Concepts

### 2.1 Event Sourcing
Instead of storing just the current state, every financial decision is recorded as an immutable event in the `event_store`. This guarantees full traceability (audit trail) and allows rebuilding the current state from scratch.
- `TransactionCreated`
- `TransactionStatusChanged`
- `LedgerEntryAdded`

### 2.2 Double-Entry Ledger
Every financial movement relies on a double-entry ledger (`ledger_entries`) containing `debit` and `credit` directions. A transaction is only valid if `total debits == total credits`.

### 2.3 The Cash Golden Rule
The cornerstone of Finance OS. It strictly forbids confirming any outflow transaction that would cause the projected cash balance to drop below zero, with a few predefined exceptions.
- **Allowed**: Outflows with sufficient balance.
- **Blocked**: Standard outflows that exceed available cash.
- **Strategic**: Low-priority outflows (e.g., gadgets, trips) are routed to an alternative scenario instead of blocking.
- **Critical**: High-priority obligations trigger a maximum alert instead of hard-blocking.
- **Exempt**: Specific debt tags or delayed statuses bypass the rule.

## 3. Transaction Lifecycle & Statuses

Transactions flow through several statuses defining their certainty and impact on the base cashflow.

### Enters Base Cashflow:
- `realized`: Already happened.
- `planned`: Intended to happen (standard).
- `scheduled`: Bank scheduling confirmed.
- `forecasted`: Highly probable estimation.
- `estimated`: Rough estimation.
- `recurring`: Subscription/recurring fixed value.

### Skipped or Exempt:
- `conditional`: Out of the main flow, depends on external factors.
- `to_negotiate`: Liability in renegotiation.
- `strategic_open`: Controlled delay.
- `ai_draft`: Drafted by the AI assistant.
- `shadow_only`: Exists only in simulation scenarios.

## 4. Prioritization Levels
Each transaction is assigned a priority level affecting the Golden Rule handling:
- `critical`: Must be paid (taxes, rent). Triggers maximum alert if no cash.
- `high`: Essential, but blockable.
- `medium`: Standard day-to-day.
- `low`: Non-essential.
- `strategic`: Investments, non-urgent purchases. Routes to scenario if no cash.

## 5. System Architecture
Built in Rust following Domain-Driven Design (DDD).

- **finance_domain**: Pure logic. Defines `Transaction`, `Cashflow`, and `CashGoldenRuleValidator`.
- **finance_application**: Orchestrates use cases (`TransactionService`, `CashflowService`) and applies the Golden Rule before committing to ports.
- **finance_infrastructure**: Postgres implementation using `sqlx`. Handles the `event_store`, `transactions`, and `ledger_entries` tables.
- **finance_api**: REST API using `axum`. Provides endpoints for external clients and AI integration.
- **finance_cli**: Tooling for database seeding, migrations, and health checks.

## 6. AI Integration Layer
Finance OS provides a dedicated interface for AI financial advisors.
- `GET /api/ai/context`: Provides a contextual snapshot (current balance, critical obligations, risk notes).
- `POST /api/ai/chat`: Interactive endpoint. The AI is sandboxed and operates using specific, safe reading tools (`get_current_cash_position`, `simulate_scenario`). Direct database write access is strictly forbidden for the AI.
