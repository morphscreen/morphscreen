-- The tracking plan (roadmap V1, docs/tracking.md). `events` holds what
-- happened that no other table keeps; each call's line gains what its answer
-- was like. Never a prompt, an answer or an IP address.

CREATE TABLE events (
    id          bigserial PRIMARY KEY,
    at          timestamptz NOT NULL DEFAULT now(),
    name        text NOT NULL,
    account_id  bigint REFERENCES accounts (id) ON DELETE CASCADE,
    project_id  bigint REFERENCES projects (id) ON DELETE CASCADE,
    -- Two letters, read from the address the event came from; the address isn't kept.
    country     text,
    props       jsonb NOT NULL DEFAULT '{}'
);
CREATE INDEX events_name_at ON events (name, at);
CREATE INDEX events_account_at ON events (account_id, at);

-- The system prompt's version: the first 12 hex digits of its SHA-256.
ALTER TABLE calls ADD COLUMN prompt text;
-- The model that answered, as OpenRouter said (a fallback, it may be).
ALTER TABLE calls ADD COLUMN answered_by text;
-- The model's own answer, before any repair: valid or not, and its errors,
-- each with the component it's in: [{"component": "Table", "class": "unknown-prop"}].
ALTER TABLE calls ADD COLUMN model_valid boolean;
ALTER TABLE calls ADD COLUMN model_errors jsonb;
ALTER TABLE calls ADD COLUMN repair_rounds smallint;
-- Streamed calls: from the request being let in to the first component the core could draw.
ALTER TABLE calls ADD COLUMN first_ms integer;
CREATE INDEX calls_at ON calls (at);
