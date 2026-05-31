CREATE TYPE scenario_status AS ENUM (
  'draft',
  'simulated',
  'risky',
  'approved',
  'merged',
  'discarded',
  'rolled_back'
);

CREATE TABLE scenarios (
  id uuid PRIMARY KEY DEFAULT uuid_generate_v4(),
  workspace_id uuid NOT NULL REFERENCES workspaces(id),
  name text NOT NULL,
  description text NULL,
  status scenario_status NOT NULL DEFAULT 'draft',
  created_by actor_type NOT NULL DEFAULT 'user',
  created_at timestamptz NOT NULL DEFAULT now(),
  merged_at timestamptz NULL,
  discarded_at timestamptz NULL
);
