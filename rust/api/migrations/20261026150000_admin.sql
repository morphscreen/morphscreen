-- The admin (roadmap V2, V3): who may use it and their second factor, what
-- each admin saw and did, notes on accounts, and calls given on top of a plan.

ALTER TABLE accounts ADD COLUMN admin boolean NOT NULL DEFAULT false;
-- An admin's TOTP secret (RFC 6238), set when they first sign in, and the
-- last time step a code was used for, so no code is used twice.
ALTER TABLE accounts ADD COLUMN totp_secret bytea;
ALTER TABLE accounts ADD COLUMN totp_last bigint;
-- Calls a month given on top of the plan's (an admin raising a quota).
ALTER TABLE accounts ADD COLUMN bonus_calls integer NOT NULL DEFAULT 0;

-- An admin session's TOTP secret while it's being set up, before a code confirms it.
ALTER TABLE sessions ADD COLUMN totp_pending bytea;

-- Every admin view and action. The account it was about stays a number
-- after that account is deleted, with nothing else of it.
CREATE TABLE admin_audit (
    id          bigserial PRIMARY KEY,
    at          timestamptz NOT NULL DEFAULT now(),
    admin_id    bigint REFERENCES accounts (id) ON DELETE SET NULL,
    admin_email text NOT NULL,
    action      text NOT NULL,
    account_id  bigint,
    detail      jsonb NOT NULL DEFAULT '{}'
);
CREATE INDEX admin_audit_at ON admin_audit (at);

-- Support notes on an account, by the admin who wrote them.
CREATE TABLE notes (
    id          bigserial PRIMARY KEY,
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    at          timestamptz NOT NULL DEFAULT now(),
    by_email    text NOT NULL,
    text        text NOT NULL
);
CREATE INDEX notes_account ON notes (account_id, at);
