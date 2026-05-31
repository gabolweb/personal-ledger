CREATE EXTENSION IF NOT EXISTS "uuid-ossp";

CREATE TYPE account_type AS ENUM (
  'asset',
  'liability',
  'income',
  'expense',
  'equity'
);

CREATE TYPE ledger_direction AS ENUM (
  'debit',
  'credit'
);

CREATE TYPE transaction_status AS ENUM (
  'realizado',
  'previsto',
  'programado',
  'planejado',
  'estimado',
  'recorrente',
  'condicionado',
  'a_negociar',
  'em_aberto_estrategico',
  'rascunho_ia',
  'shadow_only'
);

CREATE TYPE priority_level AS ENUM (
  'critica',
  'alta',
  'media',
  'baixa',
  'estrategica'
);

CREATE TYPE actor_type AS ENUM (
  'user',
  'llm_agent',
  'importer',
  'bot',
  'system'
);

CREATE TABLE workspaces (
  id uuid PRIMARY KEY DEFAULT uuid_generate_v4(),
  name text NOT NULL,
  currency text NOT NULL DEFAULT 'BRL',
  timezone text NOT NULL DEFAULT 'America/Sao_Paulo',
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE accounts (
  id uuid PRIMARY KEY DEFAULT uuid_generate_v4(),
  workspace_id uuid NOT NULL REFERENCES workspaces(id),
  code text NOT NULL,
  name text NOT NULL,
  type account_type NOT NULL,
  parent_id uuid NULL REFERENCES accounts(id),
  currency text NOT NULL DEFAULT 'BRL',
  is_active boolean NOT NULL DEFAULT true,
  created_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE(workspace_id, code)
);

CREATE TABLE transactions (
  id uuid PRIMARY KEY DEFAULT uuid_generate_v4(),
  workspace_id uuid NOT NULL REFERENCES workspaces(id),
  title text NOT NULL,
  description text NULL,
  category text NOT NULL,
  status transaction_status NOT NULL,
  priority priority_level NOT NULL,
  valid_date date NOT NULL,
  due_date date NULL,
  realized_at timestamptz NULL,
  source text NOT NULL DEFAULT 'api',
  created_by actor_type NOT NULL DEFAULT 'user',
  scenario_id uuid NULL,
  parent_transaction_id uuid NULL REFERENCES transactions(id),
  metadata jsonb NOT NULL DEFAULT '{}',
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE ledger_entries (
  id uuid PRIMARY KEY DEFAULT uuid_generate_v4(),
  transaction_id uuid NOT NULL REFERENCES transactions(id),
  account_id uuid NOT NULL REFERENCES accounts(id),
  direction ledger_direction NOT NULL,
  amount_cents bigint NOT NULL CHECK (amount_cents > 0),
  currency text NOT NULL DEFAULT 'BRL',
  memo text NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE event_store (
  id uuid PRIMARY KEY DEFAULT uuid_generate_v4(),
  workspace_id uuid NOT NULL REFERENCES workspaces(id),
  aggregate_id uuid NOT NULL,
  aggregate_type text NOT NULL,
  event_type text NOT NULL,
  event_version int NOT NULL,
  payload jsonb NOT NULL,
  metadata jsonb NOT NULL DEFAULT '{}',
  actor_type actor_type NOT NULL,
  actor_id text NULL,
  scenario_id uuid NULL,
  causation_id uuid NULL,
  correlation_id uuid NULL,
  valid_date date NULL,
  recorded_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX idx_transactions_workspace_date
ON transactions(workspace_id, valid_date);

CREATE INDEX idx_ledger_entries_transaction
ON ledger_entries(transaction_id);

CREATE INDEX idx_event_store_aggregate
ON event_store(aggregate_id, event_version);