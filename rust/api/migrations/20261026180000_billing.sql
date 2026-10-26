-- Billing (roadmap G11) with Razorpay Subscriptions: the plans as Razorpay
-- knows them, each account's subscription, its payments, every webhook
-- handled once, and each month's extra calls billed once.

-- A plan of ours in Razorpay: one per plan, monthly or yearly, currency and amount.
CREATE TABLE razorpay_plans (
    plan        text NOT NULL,
    yearly      boolean NOT NULL,
    currency    text NOT NULL,
    -- In the currency's smallest unit (paise, cents), GST included when charged.
    amount      bigint NOT NULL,
    id          text NOT NULL,
    PRIMARY KEY (plan, yearly, currency, amount)
);

CREATE TABLE subscriptions (
    -- Razorpay's sub_...
    id          text PRIMARY KEY,
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    plan        text NOT NULL,
    yearly      boolean NOT NULL,
    currency    text NOT NULL,
    -- Razorpay's: created, authenticated, active, pending, halted, cancelled, completed, expired.
    status      text NOT NULL,
    current_end timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX subscriptions_account ON subscriptions (account_id, created_at);

-- Each charge, so a refund finds its account.
CREATE TABLE payments (
    id              text PRIMARY KEY,
    account_id      bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    subscription_id text,
    amount          bigint NOT NULL,
    currency        text NOT NULL,
    at              timestamptz NOT NULL DEFAULT now()
);

-- Razorpay's X-Razorpay-Event-Id: each webhook handled once, however often it comes.
CREATE TABLE billing_events (
    id      text PRIMARY KEY,
    event   text NOT NULL,
    at      timestamptz NOT NULL DEFAULT now()
);

-- A month's calls past the plan, billed once as an add-on to the next
-- invoice; an amount under Razorpay's least is carried to the next month.
CREATE TABLE extra_billed (
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    month       date NOT NULL,
    calls       bigint NOT NULL,
    amount      bigint NOT NULL,
    currency    text NOT NULL,
    addon       text,
    carried     bigint NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, month)
);
