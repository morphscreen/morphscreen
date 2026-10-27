//! The tracking plan's events (roadmap V1; docs/tracking.md defines each and
//! the numbers read from them). An event is only what no other table keeps:
//! an account's sign-up is its row, a key's creation and revocation are the
//! key's, a call is its line in `calls`; what changes and leaves no trace
//! (a plan, a suspension) and what happens away from the API (a sign-up's
//! source, a payment) is an event. Each is written in the same transaction as
//! the change it records, so it happens exactly once. Never a prompt, an
//! answer or an IP address: a country, at most.

use deadpool_postgres::GenericClient;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Sign-up (N3): where it came from (`ref`, the `utm_*` tags) and the country.
    SignedUp,
    /// The email's magic link was opened (N3).
    EmailVerified,
    /// `from` and `to`, `yearly` before and after, `by`: admin or billing.
    PlanChanged,
    /// `by`: admin, or abuse controls (G7).
    AccountSuspended,
    AccountRestored,
    /// A project's opt-in to keep prompts and answers 7 days: `on`, `by`.
    DebugLogsChanged,
    /// Billing (G11): a paid plan's first payment, each renewal, a failed
    /// payment, a cancellation, a refund; with the amount, the currency and
    /// Razorpay's ids.
    PlanStarted,
    PlanRenewed,
    PaymentFailed,
    PlanCancelled,
    Refunded,
    /// Our OpenRouter key's balance fell under its warning (P8): `left`, `alert`.
    CreditLow,
    /// The free plan's month on our key is spent, so it pauses (G7): `spent`,
    /// `budget` (dollars), `paying` (the accounts that raised it).
    FreeBudgetReached,
    /// Two subscriptions charging one account at once (G11): `kept`, `other`;
    /// we're mailed, to refund and cancel one.
    SubscriptionDuplicated,
}

impl Event {
    pub const ALL: &'static [Event] = &[
        Event::SignedUp,
        Event::EmailVerified,
        Event::PlanChanged,
        Event::AccountSuspended,
        Event::AccountRestored,
        Event::DebugLogsChanged,
        Event::PlanStarted,
        Event::PlanRenewed,
        Event::PaymentFailed,
        Event::PlanCancelled,
        Event::Refunded,
        Event::CreditLow,
        Event::FreeBudgetReached,
        Event::SubscriptionDuplicated,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Event::SignedUp => "signed_up",
            Event::EmailVerified => "email_verified",
            Event::PlanChanged => "plan_changed",
            Event::AccountSuspended => "account_suspended",
            Event::AccountRestored => "account_restored",
            Event::DebugLogsChanged => "debug_logs_changed",
            Event::PlanStarted => "plan_started",
            Event::PlanRenewed => "plan_renewed",
            Event::PaymentFailed => "payment_failed",
            Event::PlanCancelled => "plan_cancelled",
            Event::Refunded => "refunded",
            Event::CreditLow => "credit_low",
            Event::FreeBudgetReached => "free_budget_reached",
            Event::SubscriptionDuplicated => "subscription_duplicated",
        }
    }
}

/// Who and where an event is about.
#[derive(Clone, Copy, Default)]
pub struct About<'a> {
    pub account: Option<i64>,
    pub project: Option<i64>,
    pub country: Option<&'a str>,
}

/// Writes an event; inside the transaction that makes the change, so both or
/// neither are kept.
pub async fn track(c: &impl GenericClient, e: Event, about: About<'_>, props: Value) -> Result<(), String> {
    c.execute("INSERT INTO events (name, account_id, project_id, country, props) VALUES ($1, $2, $3, $4, $5)", &[&e.name(), &about.account, &about.project, &about.country, &props])
        .await
        .map(|_| ())
        .map_err(crate::db::said)
}
