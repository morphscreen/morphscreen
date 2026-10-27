//! The mail we send (roadmap G5, K9): an account's warnings as it nears and
//! reaches its month's calls, and later the sign-up links (N3). It goes out
//! through any SMTP account, MORPHSCREEN_SMTP_URL, as the provider gives it
//! (smtps://user:password@smtp.example.com:465, or smtp://...?tls=required
//! for STARTTLS), from MORPHSCREEN_MAIL_FROM ("MorphScreen
//! <support@morphscreen.com>"), so a reply reaches us. Without one, warnings
//! wait in quota_warnings and go out once a sender is set, for the month
//! they're about. A mail never carries a prompt, an answer or a key.

use crate::plans::{self, Plan};
use deadpool_postgres::Pool;
use lettre::message::header::ContentType;
use lettre::message::Mailbox;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::sync::Arc;
use std::time::Duration;

pub struct Mailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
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
        Ok(Mailer { transport, from })
    }

    /// A mail to ourselves, at the address mail comes from: an alert.
    pub async fn to_us(&self, subject: &str, text: String) -> Result<(), String> {
        let us = self.from.email.to_string();
        self.send(&us, subject, text).await
    }

    /// One plain-text mail to `to`.
    pub async fn send(&self, to: &str, subject: &str, text: String) -> Result<(), String> {
        let to: Mailbox = to.parse().map_err(|_| format!("not an address: {to}"))?;
        let message = Message::builder().from(self.from.clone()).to(to).subject(subject).header(ContentType::TEXT_PLAIN).body(text).map_err(|e| e.to_string())?;
        self.transport.send(message).await.map(|_| ()).map_err(|e| format!("the mail server said: {e}"))
    }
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
    fn mail_never_goes_in_the_clear_and_the_password_never_shows() {
        let e = Mailer::new("smtp://u:secret@smtp.example.com:587", "MorphScreen <support@morphscreen.com>").err().unwrap();
        assert!(e.contains("in the clear") && !e.contains("secret"), "{e}");
        assert!(Mailer::new("smtps://u:secret@smtp.example.com:465", "MorphScreen <support@morphscreen.com>").is_ok());
        assert!(Mailer::new("smtp://u:secret@smtp.example.com:587?tls=required", "MorphScreen <support@morphscreen.com>").is_ok());
        let e = Mailer::new("smtps://u:secret@smtp.example.com:465", "nobody").err().unwrap();
        assert!(e.contains("MORPHSCREEN_MAIL_FROM"), "{e}");
    }
}
