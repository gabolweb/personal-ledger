# Finance OS 🚀

A personal finance system based on double-entry bookkeeping, event sourcing, shadow planning, and contextual AI.

This project aims to evolve a traditional financial spreadsheet into a robust, secure, bitemporal, and highly auditable Rust engine.

---

## 🏛️ Monorepo Structure

The project is structured as a Cargo workspace with separate crates to ensure modularity and separation of concerns:

*   [**domain** (finance_domain)](crates/domain)
*   [**application** (finance_application)](crates/application)
*   [**infrastructure** (finance_infrastructure)](crates/infrastructure)
*   [**api** (finance_api)](crates/api)
*   [**cli** (cli)](crates/cli)

---

## 🧭 Project Status (Mapped & Implemented)

Below are the features and components that have already been mapped in the database schema or implemented in the codebase:

### 1. Bookkeeping Model & Domain Rules (`crates/domain`)
*   **Double-Entry Ledger**: Mathematical validation ensuring that the sum of debits is strictly equal to the sum of credits (`validate_balanced()`).
*   **Monetary Precision**: Secure decimal representation using a custom `Money` structure validating positive values and storing integer `cents`.
*   **Accounts & Charts**: Core chart of accounts supporting types:
    *   `Asset`
    *   `Liability`
    *   `Income`
    *   `Expense`
    *   `Equity`
*   **Transactions & Statuses**:
    *   **Flow Status**: Implements rules checking which statuses are included in the base cashflow projection (`Realizado` / Realized, `Previsto` / Expected, `Programado` / Scheduled, `Planejado` / Planned, `Estimado` / Estimated, `Recorrente` / Recurring) using the `enter_base_cashflow()` logic.
    *   **Priority Levels**: Supports financial priorities (`Critica` / Critical, `Alta` / High, `Media` / Medium, `Baixa` / Low, `Estrategica` / Strategic).
    *   **Past Immutability**: Domain-level errors ensuring finalized past transactions cannot be edited directly (`PastImmutabilityViolation`).
*   **Daily Cashflow Projection**:
    *   **Inflow/Outflow Classifier**: Domain rules (`is_cash_inflow()`) to classify ledger entries based on account types and directions:
        *   `Income` (any direction) &rarr; Inflow (Entrada)
        *   `Asset Debit` &rarr; Inflow (Entrada em Caixa)
        *   `Asset Credit` &rarr; Outflow (Saída de Caixa)
        *   `Expense` (any direction) &rarr; Outflow (Saída)
        *   `Liability Credit` &rarr; Inflow (e.g. loan received)
        *   `Liability Debit` &rarr; Outflow (e.g. loan payment)
        *   `Equity` (any direction) &rarr; Outflow (default ignored for cashflow)
    *   **Status Thresholds (`CashStatus`)**: Evaluates the safety of the accumulated daily balance (`from_accumulated()`):
        *   `QUEBRA` (Negative balance): `< 0` cents
        *   `RISCO` (High risk): `0` to `4,999` cents (R$ 0.00 to R$ 49.99)
        *   `APERTO` (Tight balance): `5,000` to `49,999` cents (R$ 50.00 to R$ 499.99)
        *   `OK` (Comfortable balance): `&ge; 50,000` cents (R$ 500.00 or more)

### 2. Ports & Application Services (`crates/application`)
*   **Repository Ports**:
    *   `TransactionRepository` trait: Persist transactions and ledger entries atomically.
    *   `EventStoreRepository` trait: Log domain events for audit trail and planning.
    *   `CashflowRepository` trait: Port to query ledger entries for cashflow aggregation.
*   **Ledger Validation Service (`LedgerService`)**: Orchestrates the validation of double-entry ledger transactions before database persistence.
*   **Daily Cashflow Service (`CashflowQueryService`)**: Retrieves transaction entries within a range, projects daily inflows and outflows, applies an optional `initial_balance_cents` seed, sorts dates chronologically, and calculates the running daily accumulated balances and statuses.

### 3. Database & Infrastructure (`crates/infrastructure`)
*   **PostgreSQL**: Configured connection pool using `sqlx` (limited to 10 connections by default).
*   **Configuration**: Environment configuration parsing utilizing `dotenvy`.
*   **Cashflow Repository (`PgCashflowRepository`)**: SQL implementation that queries transaction ledger entries. It filters transactions having valid cashflow statuses: `realizado`, `previsto`, `programado`, `planejado`, `estimado`, `recorrente`.

#### Database Schema (`migrations/0001_init.sql`)
The database schema is mapped with support for audit logs, temporal structures, and event store:
*   `workspaces`: Workspace context (stores currency and timezone).
*   `accounts`: Stores the chart of accounts linked to a workspace.
*   `transactions`: Transaction header with status, priority, and validity dates.
*   `ledger_entries`: Debit/Credit entries bound to a transaction (ensuring `amount_cents > 0` at database level).
*   `event_store`: Central table to store financial events for auditing, future planning rollbacks, and bitemporality.

### 4. API Layer (`crates/api`)
*   Asynchronous HTTP server built with **Axum** and **Tokio**.
*   Structured logging via `tracing-subscriber` and `tower-http` (TraceLayer).
*   Active endpoints:
    *   `GET /health`: Server health check status.
    *   `GET /version`: App packaging details.
    *   `POST /api/transactions`: Creates a manual bookkeeping transaction following Hexagonal Architecture rules:
        *   **422 Unprocessable Entity**: If debits and credits do not match (`debit != credit`).
        *   **422 Unprocessable Entity**: If any entry amount is negative or zero (`amount <= 0`).
        *   **404 Not Found**: If an account code provided does not exist.
        *   **Cashflow Projection**: Evaluates the transaction status to determine if it should project into the base cash flow (`projected_in_cashflow`).
    *   `GET /api/cashflow/daily`: Returns the daily projected cashflow within a given range:
        *   **Query Parameters**:
            *   `start` (Date, required): Start date (e.g. `2026-06-01`).
            *   `end` (Date, required): End date (e.g. `2026-06-30`).
            *   `initial_balance_cents` (Integer, optional): Initial seed balance for the accumulated running total.
        *   **Response Structure**: A list of objects with:
            *   `date`: The day of the projection.
            *   `inflow_cents`: Total cash inflows for the day.
            *   `outflow_cents`: Total cash outflows for the day.
            *   `daily_balance_cents`: Daily net change (`inflow_cents - outflow_cents`).
            *   `accumulated_balance_cents`: The running total balance.
            *   `status`: The safety status enum (`OK`, `APERTO`, `RISCO`, `QUEBRA`).

### 5. CLI Layer (`crates/cli`)
*   Command-line utility built with **Clap** and **Tokio** to manage workspace accounts and perform operations.
*   Active subcommands:
    *   `health`: Basic check to verify CLI configuration.
    *   `import <path>`: Previews importing spreadsheet records.
    *   `cashflow-daily`: Displays the daily projected cashflow.
    *   `seed`: Idempotently seeds the database with a default workspace and the standard accounts tree (including `assets.cash`, `assets.bank_pf`, `assets.bank_pj`, `assets.receivable_pj`, `liabilities.das_payable`, `liabilities.inss_payable`, `liabilities.contadev_payable`, `income.pj_gross`, `income.hotel_pf`, `expense.transport`, `expense.food`, `expense.rent`, `expense.operational_pj`, `expense.leisure`, and `equity.initial_balance`).

---

## 🛠️ Getting Started

### Prerequisites
*   [Rust toolchain](https://www.rust-lang.org/) (Edition 2021/2024)
*   [Docker](https://www.docker.com/) and Docker Compose

### Running Locally

1.  **Initialize Database (Docker)**:
    Start the Postgres database container:
    ```bash
    docker compose up -d
    ```

2.  **Configure Environment Variables**:
    Copy the example template file to `.env`:
    ```bash
    cp .env.example .env
    ```

3.  **Run Database Migrations**:
    Apply the database schema using `sqlx-cli`:
    ```bash
    sqlx database setup
    ```

4.  **Run the API Server**:
    Start the Axum web server:
    ```bash
    cargo run -p finance_api
    ```
    The API will listen at the port configured in `.env` (default is `http://localhost:3000`).

5.  **Run Tests**:
    Verify domain invariants and API configurations:
    ```bash
    cargo test
    ```

6.  **Run the CLI**:
    Execute CLI commands. For example, to seed the standard chart of accounts:
    ```bash
    cargo run -p finance_cli -- seed
    ```

---

## 📁 Directory Structure

```text
finance_os/
├── Cargo.toml                  # Workspace configuration
├── docker-compose.yml          # PostgreSQL service container
├── migrations/
│   └── 0001_init.sql           # Initial database migration (Types & Tables)
├── docs/
│   └── product.md              # End-to-end product & architecture specification
└── crates/
    ├── api/                    # HTTP Web Server
    │   └── src/
    │       ├── handlers.rs     # HTTP route handlers (including Daily Cashflow)
    │       ├── main.rs
    │       ├── router.rs
    │       └── state.rs
    ├── application/            # Ports, traits, and services
    │   └── src/
    │       ├── ports.rs        # Repository interfaces
    │       ├── services/
    │       │   ├── cashflow_service.rs # Daily cashflow logic
    │       │   └── ledger_service.rs
    │       └── lib.rs
    ├── cli/                    # CLI commands & subcommands stub
    │   └── src/
    │       └── main.rs
    ├── domain/                 # Domain logic and rules
    │   └── src/
    │       ├── account.rs
    │       ├── cashflow.rs     # Cashflow model & classification logic
    │       ├── errors.rs
    │       ├── ledger.rs
    │       ├── money.rs
    │       ├── transaction.rs
    │       └── lib.rs
    └── infrastructure/         # DB Connection and app configuration
        └── src/
            ├── config.rs
            ├── db/
            │   ├── cashflow_repository.rs # PostgreSQL cashflow query implementation
            │   ├── event_store_repository.rs
            │   ├── pool.rs
            │   └── mod.rs
            └── lib.rs
```
