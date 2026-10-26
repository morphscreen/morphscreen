-- Signing in with GitHub (decided 2026-10-26: a magic link or GitHub): the
-- GitHub account an account is linked to, and each sign-in's state while
-- the browser is at GitHub, by its hash, for 10 minutes.

ALTER TABLE accounts ADD COLUMN github_id bigint UNIQUE;

CREATE TABLE oauth_states (
    hash        bytea PRIMARY KEY,
    -- What the sign-up said, as a magic link's props.
    props       jsonb NOT NULL DEFAULT '{}',
    created_at  timestamptz NOT NULL DEFAULT now(),
    expires_at  timestamptz NOT NULL
);
