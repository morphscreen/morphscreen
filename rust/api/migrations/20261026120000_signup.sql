-- Sign-up (roadmap N3): a magic link to an address, the account it makes,
-- and the sessions it starts. Only a link's and a session's hash is kept,
-- and a device's only under our own pepper.

-- The address as one account: lower case, Gmail's dots and any +tag
-- dropped, so jane.doe+2@gmail.com is janedoe@gmail.com's account.
ALTER TABLE accounts ADD COLUMN email_key text;
UPDATE accounts SET email_key = lower(email);
ALTER TABLE accounts ALTER COLUMN email_key SET NOT NULL;
CREATE UNIQUE INDEX accounts_by_email_key ON accounts (email_key);
-- When its magic link was opened; the terms and privacy notice it agreed to, and when.
ALTER TABLE accounts ADD COLUMN verified_at timestamptz;
ALTER TABLE accounts ADD COLUMN consent text;
ALTER TABLE accounts ADD COLUMN consented_at timestamptz;
-- The device it signed up from: FingerprintJS's visitor id, hashed with our pepper.
ALTER TABLE accounts ADD COLUMN device bytea;
CREATE INDEX accounts_device ON accounts (device);
-- A second free account from one device runs on the customer's own key only.
ALTER TABLE accounts ADD COLUMN included_off boolean NOT NULL DEFAULT false;

CREATE TABLE magic_links (
    hash        bytea PRIMARY KEY,
    -- signup, signin or delete.
    purpose     text NOT NULL,
    email       text NOT NULL,
    email_key   text NOT NULL,
    -- What the sign-up said: the consent's version, the device's hash, where
    -- it came from (ref, utm_*), the country.
    props       jsonb NOT NULL DEFAULT '{}',
    created_at  timestamptz NOT NULL DEFAULT now(),
    expires_at  timestamptz NOT NULL,
    used_at     timestamptz
);
CREATE INDEX magic_links_email_key ON magic_links (email_key, created_at);

CREATE TABLE sessions (
    hash        bytea PRIMARY KEY,
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    -- dashboard, or admin (V2).
    kind        text NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    expires_at  timestamptz NOT NULL,
    -- An admin session's second factor, when it was checked.
    second_factor_at timestamptz
);

-- Secrets the server makes once and keeps: the device pepper.
CREATE TABLE settings (
    name   text PRIMARY KEY,
    value  bytea NOT NULL
);
