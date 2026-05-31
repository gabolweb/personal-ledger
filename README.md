# Finance OS

Finance OS is a robust, event-sourced financial operating system built in Rust. It is designed to manage personal and corporate finances with strong adherence to a core principle known as the **Cash Golden Rule** (Regra de Ouro do Caixa), which prevents the confirmation of any outflow that would leave the cash balance negative, unless explicitly exempted (e.g., controlled delay, negotiated liability).

## Architecture

The project is structured into multiple crates following Domain-Driven Design (DDD) and Clean Architecture principles:

- **`finance_domain`**: The core domain logic. Contains the pure `CashGoldenRuleValidator`, financial aggregates (`Transaction`, `Account`, `LedgerEntry`), Value Objects (`TransactionStatus`, `PriorityLevel`), and the definitions for the Event Store.
- **`finance_application`**: Application services and use cases (`TransactionService`, `CashflowService`, `ScenarioService`), along with port definitions (interfaces) for repositories.
- **`finance_infrastructure`**: Implementation of repositories using PostgreSQL and `sqlx`. It provides concrete structures like `PgTransactionRepository`, `PgCashflowRepository`, and `PgEventStoreRepository`.
- **`finance_api`**: The REST API layer using `axum`. It exposes endpoints for creating transactions, simulating scenarios, and AI interactions.
- **`finance_cli`**: A command-line interface tool for managing the system, including database seeding (`finance-os seed`) and other utilities.

## Core Principles

1.  **Golden Rule (Regra de Ouro)**:
    No transaction can leave the cash balance negative.
    - If `projected_balance_cents < 0` and priority is `medium` or `low`, the transaction is blocked.
    - If priority is `strategic`, it is routed to an alternative scenario.
    - If priority is `critical`, a maximum alert is raised but the transaction is not blocked automatically (as these are essential obligations).

2.  **Event Sourcing**:
    All actions inside the system are recorded as discrete events in an `event_store`. This provides a complete audit trail of state changes (e.g., `TransactionCreated`, `TransactionStatusChanged`).

3.  **Double-Entry Bookkeeping**:
    Financial movements are recorded using standard double-entry principles through `ledger_entries`. Every transaction must be perfectly balanced (`debits == credits`).

## Prerequisites

- [Rust](https://www.rust-lang.org/) (latest stable)
- [Docker](https://www.docker.com/) & Docker Compose
- `sqlx-cli` for database migrations: `cargo install sqlx-cli`

## Running the Project

### 1. Database Setup

Spin up the PostgreSQL instance via Docker Compose:

```bash
docker compose up -d
```

Reset and run migrations:

```bash
sqlx database reset -y
```

### 2. Seeding Data

Seed the default workspace, accounts, and base configuration using the CLI:

```bash
cargo run -p finance_cli -- seed
```

### 3. Running the API

Start the Axum API server:

```bash
cargo run -p finance_api
```

The API will be available at `http://127.0.0.1:3000`.

### 4. Running Tests

Execute the full test suite:

```bash
cargo test
```

## AI Integration

Finance OS includes an integration layer for AI assistants (like ChatGPT or Claude). The AI connects via specific endpoints (`GET /api/ai/context` and `POST /api/ai/chat`) to read the current financial state and simulate operations using safe, predefined tools. The AI is strictly sandboxed from direct database write access, ensuring the integrity of the ledger and the Golden Rule.

