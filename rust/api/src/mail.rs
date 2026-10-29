//! The mail we send (roadmap G5, K9): an account's warnings as it nears and
//! reaches its month's calls, and later the sign-up links (N3). It goes out
//! through any SMTP account, MORPHSCREEN_SMTP_URL, as the provider gives it
//! (smtps://user:password@smtp.example.com:465, or smtp://...?tls=required
//! for STARTTLS), from MORPHSCREEN_MAIL_FROM ("MorphScreen
//! <support@morphscreen.com>"), so a reply reaches us. Without one, warnings
//! wait in quota_warnings and go out once a sender is set, for the month
//! they're about. A mail never carries a prompt, an answer or a key.
//!
//! With a database every mail is counted, by UTC day, against what the
//! provider's plan lets out (Resend's free plan: 100 a day, 3,000 a month;
//! MORPHSCREEN_MAIL_PER_DAY and MORPHSCREEN_MAIL_PER_MONTH, 0 for none). A
//! link to sign up, sign in or delete may use every one; other mail stops a
//! fifth of the day short, so warnings and welcomes never use up sign-in.
//! When the day's are used, sign-in by mail pauses until midnight UTC (the
//! month's, until the 1st) and comes back on its own.

use crate::plans::{self, Plan};
use deadpool_postgres::{GenericClient, Pool};
use lettre::message::header::ContentType;
use lettre::message::Mailbox;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::sync::Arc;
use std::time::Duration;

pub struct Mailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    /// The server's host and port: what the provider's caps are counted against.
    server: String,
    budget: Option<Budget>,
}

/// Where mail is counted, and what the provider lets out (0: no cap).
struct Budget {
    pool: Pool,
    per_day: i32,
    per_month: i32,
}

/// Which mail: a link someone is waiting for, or anything else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Link,
    Notice,
}

/// Why a mail didn't go.
#[derive(Debug)]
pub enum Unsent {
    /// The provider's mail is used until this time (RFC 3339, UTC).
    Used { until: String },
    Failed(String),
}

impl std::fmt::Display for Unsent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unsent::Used { until } => write!(f, "the mail we can send is used until {until}"),
            Unsent::Failed(e) => f.write_str(e),
        }
    }
}

impl From<Unsent> for String {
    fn from(u: Unsent) -> String {
        u.to_string()
    }
}

impl Mailer {
    /// The sender the environment names, if it names one.
    pub fn from_env() -> Result<Option<Mailer>, String> {
        let Some(url) = std::env::var("MORPHSCREEN_SMTP_URL").ok().filter(|u| !u.trim().is_empty()) else { return Ok(None) };
        let from = std::env::var("MORPHSCREEN_MAIL_FROM").map_err(|_| "MORPHSCREEN_SMTP_URL is set without MORPHSCREEN_MAIL_FROM".to_string())?;
        Mailer::new(url.trim(), &from).map(Some)
    }

    /// Mail through the SMTP account at `url` from `from`. Mail goes out
    /// encrypted unless the server is this machine (a test's).
    pub fn new(url: &str, from: &str) -> Result<Mailer, String> {
        let local = ["@127.0.0.1:", "@localhost:", "://127.0.0.1:", "://localhost:"].iter().any(|h| url.contains(h));
        if !(url.starts_with("smtps://") || url.contains("tls=required") || local) {
            return Err("MORPHSCREEN_SMTP_URL must be smtps:// or smtp://...?tls=required: mail isn't sent in the clear".into());
        }
        // The URL holds the account's password: never in an error.
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(url).map_err(|_| "MORPHSCREEN_SMTP_URL isn't an SMTP URL".to_string())?.timeout(Some(Duration::from_secs(20))).build();
        let from = from.parse().map_err(|_| format!("MORPHSCREEN_MAIL_FROM isn't an address: {from}"))?;
        Ok(Mailer { transport, from, server: server_of(url), budget: None })
    }

    /// Every mail counted in `pool` against the provider's caps a day and a
    /// month (0: none).
    pub fn counted(mut self, pool: Pool, per_day: i32, per_month: i32) -> Mailer {
        self.budget = Some(Budget { pool, per_day: per_day.max(0), per_month: per_month.max(0) });
        self
    }

    /// The caps the environment sets, Resend's free plan's unless it sets others.
    pub fn caps_from_env() -> Result<(i32, i32), String> {
        let cap = |name: &str, default: i32| match std::env::var(name) {
            Ok(v) if !v.trim().is_empty() => v.trim().parse::<i32>().ok().filter(|n| *n >= 0).ok_or_else(|| format!("{name} isn't a count: {v}")),
            _ => Ok(default),
        };
        Ok((cap("MORPHSCREEN_MAIL_PER_DAY", 100)?, cap("MORPHSCREEN_MAIL_PER_MONTH", 3_000)?))
    }

    /// Until when mail of this kind can't go (RFC 3339, UTC); None while it can.
    pub async fn paused(&self, kind: Kind) -> Result<Option<String>, String> {
        let Some(b) = &self.budget else { return Ok(None) };
        let c = b.pool.get().await.map_err(|e| e.to_string())?;
        Ok(room(b.per_day, b.per_month, &today(&c, &self.server).await?, kind).err())
    }

    /// A mail to ourselves, at the address mail comes from: an alert.
    pub async fn to_us(&self, subject: &str, text: String) -> Result<(), Unsent> {
        let us = self.from.email.to_string();
        self.send(&us, subject, text).await
    }

    /// One plain-text mail to `to`, leaving the day's last fifth for links.
    pub async fn send(&self, to: &str, subject: &str, text: String) -> Result<(), Unsent> {
        self.deliver(Kind::Notice, to, subject, text).await
    }

    /// A link someone is waiting for: it may use the day's last mail.
    pub async fn send_link(&self, to: &str, subject: &str, text: String) -> Result<(), Unsent> {
        self.deliver(Kind::Link, to, subject, text).await
    }

    async fn deliver(&self, kind: Kind, to: &str, subject: &str, text: String) -> Result<(), Unsent> {
        let to: Mailbox = to.parse().map_err(|_| Unsent::Failed(format!("not an address: {to}")))?;
        let message = Message::builder().from(self.from.clone()).to(to).subject(subject).header(ContentType::TEXT_PLAIN).body(text).map_err(|e| Unsent::Failed(e.to_string()))?;
        if let Some(b) = &self.budget {
            b.take(&self.server, kind).await?;
        }
        let Err(e) = self.transport.send(message).await else { return Ok(()) };
        let said = format!("the mail server said: {e}");
        let Some(b) = &self.budget else { return Err(Unsent::Failed(said)) };
        // The provider counts its own way: when it says the mail is used, it is, whatever ours says.
        let full = out_of_quota(&said);
        let sql = if full { "UPDATE mail_daily SET used_up = true WHERE server = $1 AND day = (now() AT TIME ZONE 'utc')::date" } else { "UPDATE mail_daily SET sent = greatest(sent - 1, 0) WHERE server = $1 AND day = (now() AT TIME ZONE 'utc')::date" };
        let c = b.pool.get().await.map_err(|e| Unsent::Failed(e.to_string()))?;
        c.execute(sql, &[&self.server]).await.map_err(|e| Unsent::Failed(crate::db::said(e)))?;
        if full {
            eprintln!("mail: {said}; sign-in by mail pauses for the day");
            let n = today(&c, &self.server).await.map_err(Unsent::Failed)?;
            return Err(Unsent::Used { until: midnight(&n.tomorrow) });
        }
        Err(Unsent::Failed(said))
    }
}

/// Today's count against one server, and the days the caps start again.
struct Count {
    sent: i32,
    full: bool,
    /// Sent this month before today.
    month: i32,
    tomorrow: String,
    next_month: String,
}

async fn today(c: &impl GenericClient, server: &str) -> Result<Count, String> {
    let r = c
        .query_one(
            "WITH t AS (SELECT (now() AT TIME ZONE 'utc')::date AS today)
             SELECT coalesce((SELECT sent FROM mail_daily, t WHERE server = $1 AND day = t.today), 0),
                    coalesce((SELECT used_up FROM mail_daily, t WHERE server = $1 AND day = t.today), false),
                    (SELECT coalesce(sum(sent), 0)::int FROM mail_daily, t WHERE server = $1 AND day >= date_trunc('month', t.today)::date AND day < t.today),
                    (t.today + 1)::text,
                    (date_trunc('month', t.today) + interval '1 month')::date::text
             FROM t",
            &[&server],
        )
        .await
        .map_err(crate::db::said)?;
    Ok(Count { sent: r.get(0), full: r.get(1), month: r.get(2), tomorrow: r.get(3), next_month: r.get(4) })
}

fn midnight(day: &str) -> String {
    format!("{day}T00:00:00Z")
}

/// Whether one more mail of this kind fits under the caps (0: none); when
/// not, until when.
fn room(per_day: i32, per_month: i32, n: &Count, kind: Kind) -> Result<(), String> {
    let keep = if kind == Kind::Notice { per_day / 5 } else { 0 };
    if per_month > 0 && n.month + n.sent >= per_month - keep {
        return Err(midnight(&n.next_month));
    }
    if n.full || (per_day > 0 && n.sent >= per_day - keep) {
        return Err(midnight(&n.tomorrow));
    }
    Ok(())
}

impl Budget {
    /// Counts one mail before it goes, or says until when none can.
    async fn take(&self, server: &str, kind: Kind) -> Result<(), Unsent> {
        let failed = |e: String| Unsent::Failed(e);
        let mut c = self.pool.get().await.map_err(|e| failed(e.to_string()))?;
        let t = c.transaction().await.map_err(|e| failed(crate::db::said(e)))?;
        // The day's row, locked: two mails at once count as two.
        t.execute("INSERT INTO mail_daily (server, day) VALUES ($1, (now() AT TIME ZONE 'utc')::date) ON CONFLICT DO NOTHING", &[&server]).await.map_err(|e| failed(crate::db::said(e)))?;
        t.execute("SELECT 1 FROM mail_daily WHERE server = $1 AND day = (now() AT TIME ZONE 'utc')::date FOR UPDATE", &[&server]).await.map_err(|e| failed(crate::db::said(e)))?;
        let n = today(&t, server).await.map_err(failed)?;
        if let Err(until) = room(self.per_day, self.per_month, &n, kind) {
            return Err(Unsent::Used { until });
        }
        t.execute("UPDATE mail_daily SET sent = sent + 1 WHERE server = $1 AND day = (now() AT TIME ZONE 'utc')::date", &[&server]).await.map_err(|e| failed(crate::db::said(e)))?;
        t.commit().await.map_err(|e| failed(crate::db::said(e)))?;
        if self.per_day > 0 && n.sent + 1 == self.per_day {
            eprintln!("mail: the day's {} mails are used; sign-in by mail pauses until midnight UTC", self.per_day);
        }
        Ok(())
    }
}

/// The host and port mail goes to, without the account in the URL.
fn server_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
    rest.split(['/', '?']).next().unwrap_or(rest).to_ascii_lowercase()
}

/// Whether the server refused a mail because the plan's mail is used
/// (Resend: daily_quota_exceeded, monthly_quota_exceeded), rather than for
/// a rate limit or anything else that passes.
pub fn out_of_quota(said: &str) -> bool {
    said.to_ascii_lowercase().contains("quota")
}

/// 25000 as "25,000".
pub fn count(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// A month's warning: its subject and text. `monthly` is the plan's month
/// with any calls given on top; `extra`, an extra call's price as the account
/// pays it ("₹0.20 plus GST"), None when its calls stop at the month (the
/// free plan, or a plan given rather than paid for); `next`, the day the
/// month starts again ("1 November").
pub fn warning(plan: &Plan, monthly: i64, extra: Option<&str>, percent: i32, used: i64, next: &str) -> (String, String) {
    let name = format!("{}{}", plan.name[..1].to_uppercase(), &plan.name[1..]);
    let month = count(monthly);
    let subject = if percent >= 100 { "MorphScreen: this month's calls are used".to_string() } else { format!("MorphScreen: {percent}% of this month's calls used") };
    let then = match (extra, percent >= 100) {
        (None, true) => format!("Its calls have stopped until the month starts again on {next} (UTC)."),
        (None, false) => format!("At {month} its calls stop until the month starts again on {next} (UTC)."),
        (Some(price), true) => format!("Calls go on as extra at {price} each, up to {month} more, billed with the month. The count starts again on {next} (UTC)."),
        (Some(price), false) => format!("Past {month}, calls go on as extra at {price} each, up to {month} more, billed with the month. The count starts again on {next} (UTC)."),
    };
    let text = format!(
        "Hi,\n\nYour MorphScreen account has used {} of this month's {month} calls on the {name} plan.\n\n{then}\n\nTo move up a plan, or for anything else, reply to this mail.\n\nMorphScreen\n",
        count(used)
    );
    (subject, text)
}

/// Sends this month's queued warnings, each once; how many went. One that
/// fails stays queued for the next round.
pub async fn send_queued(pool: &Pool, mailer: &Mailer) -> Result<usize, String> {
    // Paused with the day's mail, without a line a minute about it.
    if mailer.paused(Kind::Notice).await?.is_some() {
        return Ok(0);
    }
    let mut c = pool.get().await.map_err(|e| e.to_string())?;
    let t = c.transaction().await.map_err(crate::db::said)?;
    let rows = t
        .query(
            "SELECT w.account_id, w.month::text, w.percent, a.email, a.plan, to_char((w.month + interval '1 month')::date, 'FMDD FMMonth'),
                    (SELECT coalesce(sum(u.calls), 0)::bigint FROM usage_daily u WHERE u.account_id = w.account_id AND u.day >= w.month AND u.day < (w.month + interval '1 month')::date)
                      - CASE WHEN a.plan_month = w.month THEN a.plan_offset ELSE 0 END,
                    a.bonus_calls,
                    (SELECT s.currency FROM subscriptions s WHERE s.account_id = a.id AND s.status IN ('active', 'pending') ORDER BY s.created_at DESC LIMIT 1)
             FROM quota_warnings w JOIN accounts a ON a.id = w.account_id
             WHERE w.sent_at IS NULL AND w.month = date_trunc('month', now() AT TIME ZONE 'utc')::date
             ORDER BY w.created_at LIMIT 20 FOR UPDATE OF w SKIP LOCKED",
            &[],
        )
        .await
        .map_err(crate::db::said)?;
    let mut sent = 0;
    for r in rows {
        let (account, month, percent): (i64, String, i32) = (r.get(0), r.get(1), r.get(2));
        let (email, plan_name, next, used, bonus, currency): (String, String, String, i64, i32, Option<String>) = (r.get(3), r.get(4), r.get(5), r.get(6), r.get(7), r.get(8));
        let Some(plan) = plans::plan(&plan_name) else { continue };
        // Extra calls only for a plan a subscription pays for, at its currency's price.
        let extra = match (currency.as_deref(), plan.extra, plan.inr_extra) {
            (Some("INR"), _, Some(inr)) => Some(format!("₹{inr:.2} plus GST")),
            (Some(_), Some(usd), _) => Some(format!("${usd}")),
            _ => None,
        };
        let (subject, text) = warning(plan, plan.monthly as i64 + bonus.max(0) as i64, extra.as_deref(), percent, used.max(0), &next);
        if let Err(e) = mailer.send(&email, &subject, text).await {
            eprintln!("mail: account {account}'s {percent}% warning waits: {e}");
            break;
        }
        t.execute("UPDATE quota_warnings SET sent_at = now() WHERE account_id = $1 AND month = $2::text::date AND percent = $3", &[&account, &month, &percent]).await.map_err(crate::db::said)?;
        eprintln!("mail: account {account}'s {percent}% warning sent");
        sent += 1;
    }
    t.commit().await.map_err(crate::db::said)?;
    Ok(sent)
}

/// Sends what's queued every minute, for as long as the server runs.
pub fn keep_sending(pool: Pool, mailer: Arc<Mailer>) {
    tokio::spawn(async move {
        loop {
            if let Err(e) = send_queued(&pool, &mailer).await {
                eprintln!("mail: {e}");
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_read_with_their_commas() {
        assert_eq!((count(0), count(999), count(1_000), count(25_000), count(500_000), count(1_234_567)), ("0".into(), "999".into(), "1,000".into(), "25,000".into(), "500,000".into(), "1,234,567".into()));
    }

    #[test]
    fn a_warning_says_what_happens_next_on_its_plan() {
        let (s, t) = warning(plans::plan("free").unwrap(), 3_000, None, 80, 2_400, "1 November");
        assert_eq!(s, "MorphScreen: 80% of this month's calls used");
        assert!(t.contains("used 2,400 of this month's 3,000 calls on the Free plan.") && t.contains("At 3,000 its calls stop until the month starts again on 1 November (UTC)."), "{t}");
        let (s, t) = warning(plans::plan("build").unwrap(), 25_000, Some("$0.002"), 100, 25_000, "1 November");
        assert_eq!(s, "MorphScreen: this month's calls are used");
        assert!(t.contains("Calls go on as extra at $0.002 each, up to 25,000 more, billed with the month."), "{t}");
        // Calls given on top count in the month; a plan given, not paid for, stops at it.
        let (_, t) = warning(plans::plan("build").unwrap(), 30_000, None, 80, 24_000, "1 November");
        assert!(t.contains("used 24,000 of this month's 30,000 calls") && t.contains("At 30,000 its calls stop"), "{t}");
        assert!(!t.contains('\u{2014}'), "no dashes of that kind in what we send");
    }

    #[test]
    fn links_may_use_the_days_last_mail_and_the_rest_stops_a_fifth_short() {
        let n = |sent, month, full| Count { sent, full, month, tomorrow: "2026-10-31".into(), next_month: "2026-11-01".into() };
        let tomorrow = Err("2026-10-31T00:00:00Z".to_string());
        assert_eq!(room(100, 3_000, &n(79, 0, false), Kind::Notice), Ok(()));
        assert_eq!(room(100, 3_000, &n(80, 0, false), Kind::Notice), tomorrow);
        assert_eq!(room(100, 3_000, &n(99, 0, false), Kind::Link), Ok(()));
        assert_eq!(room(100, 3_000, &n(100, 0, false), Kind::Link), tomorrow);
        // The provider said so first.
        assert_eq!(room(100, 3_000, &n(12, 0, true), Kind::Link), tomorrow);
        // The month's, until the 1st.
        assert_eq!(room(100, 3_000, &n(10, 2_990, false), Kind::Link), Err("2026-11-01T00:00:00Z".to_string()));
        assert_eq!(room(100, 3_000, &n(10, 2_970, false), Kind::Notice), Err("2026-11-01T00:00:00Z".to_string()));
        // 0 is no cap: a paid plan has no day's.
        assert_eq!(room(0, 50_000, &n(5_000, 0, false), Kind::Notice), Ok(()));
    }

    #[test]
    fn mail_is_counted_by_server_and_a_full_plan_is_told_from_a_rate_limit() {
        assert_eq!(server_of("smtps://resend:secret@smtp.resend.com:465"), "smtp.resend.com:465");
        assert_eq!(server_of("smtp://u:p@SMTP.example.com:587?tls=required"), "smtp.example.com:587");
        assert_eq!(server_of("smtp://127.0.0.1:2525"), "127.0.0.1:2525");
        assert!(out_of_quota("the mail server said: permanent error (550): daily_quota_exceeded"));
        assert!(out_of_quota("the mail server said: 550 You have reached your monthly quota"));
        assert!(!out_of_quota("the mail server said: transient error (421): Too many requests, rate limit"));
    }

    #[test]
    fn mail_never_goes_in_the_clear_and_the_password_never_shows() {
        let e = Mailer::new("smtp://u:secret@smtp.example.com:587", "MorphScreen <support@morphscreen.com>").err().unwrap();
        assert!(e.contains("in the clear") && !e.contains("secret"), "{e}");
        assert!(Mailer::new("smtps://u:secret@smtp.example.com:465", "MorphScreen <support@morphscreen.com>").is_ok());
        assert!(Mailer::new("smtp://u:secret@smtp.example.com:587?tls=required", "MorphScreen <support@morphscreen.com>").is_ok());
        let e = Mailer::new("smtps://u:secret@smtp.example.com:465", "nobody").err().unwrap();
        assert!(e.contains("MORPHSCREEN_MAIL_FROM"), "{e}");
    }
}
