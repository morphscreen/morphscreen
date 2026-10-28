-- Billing moves from Razorpay to Dodo Payments (decided 2026-10-28): Dodo
-- sells as the merchant of record, in USD for everyone and INR for whoever
-- picks rupees, every price with its tax included. Razorpay only ever ran in
-- test mode: its rows (test subscriptions and their payments, no money moved)
-- go, and a plan they set goes back to free.

UPDATE accounts SET plan = 'free', yearly = false, plan_by = 'signup' WHERE plan_by = 'billing';
DELETE FROM extra_billed;
DELETE FROM payments;
DELETE FROM subscriptions;
DROP TABLE razorpay_plans;

-- A plan of ours in Dodo: a product per plan, cycle, currency and price
-- (the currency's smallest unit, tax included), made the first time it's sold.
CREATE TABLE dodo_products (
    plan        text NOT NULL,
    yearly      boolean NOT NULL,
    currency    text NOT NULL,
    amount      bigint NOT NULL,
    id          text NOT NULL,
    PRIMARY KEY (plan, yearly, currency, amount)
);

-- A checkout made for an account. Dodo makes the subscription once it's paid,
-- carrying the account in its metadata; an unpaid one is handed back to a
-- second click for the same plan within a day.
CREATE TABLE checkouts (
    id          text PRIMARY KEY,
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    plan        text NOT NULL,
    yearly      boolean NOT NULL,
    currency    text NOT NULL,
    url         text NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX checkouts_account ON checkouts (account_id, created_at);

-- Dodo changes a plan on the same subscription, so a change from the next
-- billing date is kept on its row rather than as a subscription to come; the
-- customer is kept for Dodo's billing portal. What only Razorpay needed goes.
ALTER TABLE subscriptions DROP COLUMN starts_at;
ALTER TABLE subscriptions DROP COLUMN replaces;
ALTER TABLE subscriptions DROP COLUMN pay_at;
ALTER TABLE subscriptions DROP COLUMN payment_method;
ALTER TABLE subscriptions ADD COLUMN customer_id text;
ALTER TABLE subscriptions ADD COLUMN next_plan text;
ALTER TABLE subscriptions ADD COLUMN next_yearly boolean;
ALTER TABLE subscriptions ADD COLUMN next_at timestamptz;
