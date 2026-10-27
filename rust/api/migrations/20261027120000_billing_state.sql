-- Billing, after the review of 2026-10-27: what each subscription is doing
-- beyond its status, which plan an account's quota counts from, extra calls
-- counted as they're made, and records that outlive an account.

-- A subscription that starts later (a change or a renewal kept, from the end
-- of what's paid), the one it replaces, when a cancelled one ends, Razorpay's
-- newest event applied (an older one arriving late changes nothing), what a
-- cycle costs before GST in the currency's smallest unit, how it's paid
-- (card, upi, emandate: Razorpay updates only card subscriptions), and
-- Razorpay's own page to pay on, for when checkout can't open.
ALTER TABLE subscriptions ADD COLUMN starts_at timestamptz;
ALTER TABLE subscriptions ADD COLUMN replaces text;
ALTER TABLE subscriptions ADD COLUMN ends_at timestamptz;
ALTER TABLE subscriptions ADD COLUMN event_at timestamptz;
ALTER TABLE subscriptions ADD COLUMN price bigint;
ALTER TABLE subscriptions ADD COLUMN payment_method text;
ALTER TABLE subscriptions ADD COLUMN pay_at text;
UPDATE subscriptions SET price = CASE
    WHEN currency = 'INR' AND plan = 'build' THEN CASE WHEN yearly THEN 3839000 ELSE 399900 END
    WHEN currency = 'INR' AND plan = 'scale' THEN CASE WHEN yearly THEN 38399000 ELSE 3999900 END
    WHEN currency = 'USD' AND plan = 'build' THEN CASE WHEN yearly THEN 47000 ELSE 4900 END
    WHEN currency = 'USD' AND plan = 'scale' THEN CASE WHEN yearly THEN 479000 ELSE 49900 END
END;

-- Who set the plan: billing (a subscription), admin (given, not billed) or
-- signup (the free plan it started on). Billing ends only a plan it set.
-- A plan's month counts from when the account moved to it: the month's
-- calls before that (plan_offset, in plan_month) count against no plan.
ALTER TABLE accounts ADD COLUMN plan_by text NOT NULL DEFAULT 'signup';
ALTER TABLE accounts ADD COLUMN plan_month date;
ALTER TABLE accounts ADD COLUMN plan_offset integer NOT NULL DEFAULT 0;
UPDATE accounts a SET plan_by = CASE
    WHEN EXISTS (SELECT 1 FROM subscriptions s WHERE s.account_id = a.id AND s.status IN ('authenticated', 'active', 'pending')) THEN 'billing'
    WHEN a.plan <> 'free' THEN 'admin'
    ELSE 'signup'
END;

-- Calls past a paid plan's month, counted as each is made, under the plan
-- it was made on, so a change of plan never reprices calls already made.
CREATE TABLE extra_calls (
    account_id  bigint NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    month       date NOT NULL,
    plan        text NOT NULL,
    calls       integer NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, month, plan)
);

-- A month's extra calls: billing (an add-on on its way to Razorpay; one left
-- in it means a run stopped part way: check it by hand), billed, carried (under
-- Razorpay's least, to the next month; moved on once a later month takes it),
-- failed (tried again next hour) or unbilled (no subscription to bill).
ALTER TABLE extra_billed ADD COLUMN state text NOT NULL DEFAULT 'billed';
UPDATE extra_billed SET state = 'carried' WHERE addon IS NULL AND carried > 0;

-- A payment's refunds, as Razorpay processed them.
ALTER TABLE payments ADD COLUMN refunded bigint NOT NULL DEFAULT 0;

-- Payments and events outlive their account: payments as tax law asks, events
-- as counts of what happened. The account stays a number, with nothing else
-- of it, as admin_audit keeps it.
ALTER TABLE payments DROP CONSTRAINT payments_account_id_fkey;
ALTER TABLE events DROP CONSTRAINT events_account_id_fkey;
ALTER TABLE events DROP CONSTRAINT events_project_id_fkey;
