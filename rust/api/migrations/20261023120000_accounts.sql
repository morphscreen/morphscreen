-- Accounts, their projects and API keys, what each account has used, and a
-- line per call (roadmap G5, G6). No prompt or answer is kept here: a call's
-- line says who, when, which endpoint and model, and how it ended.

CREATE TABLE accounts (
    id          bigserial PRIMARY KEY,
    email       text NOT NULL UNIQUE,
    -- free, build or scale; yearly bills twelve months at 20% off.
    plan        text NOT NULL DEFAULT 'free',
    yearly      boolean NOT NULL DEFAULT false,
    suspended   boolean NOT NULL DEFAULT false,
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE projects (
    id          bigserial PRIMARY KEY,
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    name        text NOT NULL,
    -- Opt-in: keep each call's prompt and answer for 7 days, to debug.
    debug_logs  boolean NOT NULL DEFAULT false,
    created_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (account_id, name)
);

CREATE TABLE api_keys (
    id          bigserial PRIMARY KEY,
    project_id  bigint NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    -- The first characters, to tell keys apart; the key itself is never kept.
    prefix      text NOT NULL,
    hash        bytea NOT NULL UNIQUE,
    created_at  timestamptz NOT NULL DEFAULT now(),
    last_used   timestamptz,
    revoked_at  timestamptz
);

-- What an account used each day (UTC): calls count against the plan, renders
-- against their fair-use limit.
CREATE TABLE usage_daily (
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    day         date NOT NULL,
    calls       integer NOT NULL DEFAULT 0,
    renders     integer NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, day)
);

-- One line per call, written with its count in one transaction.
CREATE TABLE calls (
    id          bigserial PRIMARY KEY,
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    project_id  bigint NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    key_id      bigint NOT NULL REFERENCES api_keys (id) ON DELETE CASCADE,
    at          timestamptz NOT NULL,
    endpoint    text NOT NULL,
    model       text NOT NULL,
    outcome     text NOT NULL,
    counted     boolean NOT NULL,
    ms          integer NOT NULL,
    valid       boolean,
    repaired    boolean
);
CREATE INDEX calls_account_at ON calls (account_id, at);

-- A warning an account was sent (80% and 100% of its month), sent once.
CREATE TABLE quota_warnings (
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    month       date NOT NULL,
    percent     integer NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    sent_at     timestamptz,
    PRIMARY KEY (account_id, month, percent)
);

-- Prompts and answers, only for projects that opted in; kept 7 days.
CREATE TABLE debug_logs (
    id          bigserial PRIMARY KEY,
    call_id     bigint NOT NULL REFERENCES calls (id) ON DELETE CASCADE,
    at          timestamptz NOT NULL,
    request     text NOT NULL,
    answer      text NOT NULL
);
CREATE INDEX debug_logs_at ON debug_logs (at);
