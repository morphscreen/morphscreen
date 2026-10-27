//! The month's warnings by mail (roadmap G5), on a real database
//! (MORPHSCREEN_DATABASE_URL; skipped without it) and a stand-in mail server
//! on this machine that keeps what it's sent.

mod common;

use common::{mail_server, Mails};
use morphscreen_api::mail::{send_queued, Mailer};
use morphscreen_api::{accounts, db};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

async fn pool() -> Option<deadpool_postgres::Pool> {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the mail tests");
        return None;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    Some(pool)
}

/// Every round until nothing more goes out (other tests' warnings may be queued too).
async fn send_all(pool: &deadpool_postgres::Pool, mailer: &Mailer) {
    for _ in 0..100 {
        if send_queued(pool, mailer).await.unwrap() == 0 {
            return;
        }
    }
}

/// A Build account at 80% gets one warning, saying what happens past its
/// month; a server that turns it down leaves it queued for the next round;
/// last month's never goes out late.
#[tokio::test(flavor = "multi_thread")]
async fn a_warning_goes_out_once_for_its_month() {
    let Some(pool) = pool().await else { return };
    static N: AtomicU32 = AtomicU32::new(0);
    let email = format!("mail{}-{}@test.morphscreen.com", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let account = accounts::create_account(&pool, &email, "build").await.unwrap();
    let c = pool.get().await.unwrap();
    // Paid for in rupees: extra calls go on, at the rupee price.
    c.execute("INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status) VALUES ($1, $2, 'build', false, 'INR', 'active')", &[&format!("sub_mail{}{account}", std::process::id()), &account]).await.unwrap();
    c.execute("INSERT INTO usage_daily (account_id, day, calls) VALUES ($1, (now() AT TIME ZONE 'utc')::date, 20000)", &[&account]).await.unwrap();
    c.execute("INSERT INTO quota_warnings (account_id, month, percent) VALUES ($1, date_trunc('month', now() AT TIME ZONE 'utc')::date, 80)", &[&account]).await.unwrap();
    c.execute("INSERT INTO quota_warnings (account_id, month, percent) VALUES ($1, (date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date, 100)", &[&account]).await.unwrap();
    let mine = |got: &Mails| got.lock().unwrap().iter().filter(|(to, _)| *to == email).map(|(_, d)| d.clone()).collect::<Vec<_>>();
    let sent_at = || async { c.query_one("SELECT count(*) FILTER (WHERE sent_at IS NOT NULL) FROM quota_warnings WHERE account_id = $1", &[&account]).await.unwrap().get::<_, i64>(0) };

    let refuse = Arc::new(AtomicBool::new(true));
    let (url, got) = mail_server(refuse.clone()).await;
    let mailer = Mailer::new(&url, "MorphScreen <support@morphscreen.com>").unwrap();
    send_all(&pool, &mailer).await;
    assert!(mine(&got).is_empty());
    assert_eq!(sent_at().await, 0, "turned down: still queued");

    refuse.store(false, Ordering::Relaxed);
    send_all(&pool, &mailer).await;
    let mail = mine(&got);
    assert_eq!(mail.len(), 1, "this month's one warning, not last month's: {mail:?}");
    assert!(mail[0].contains("Subject: MorphScreen: 80% of this month's calls used"), "{}", mail[0]);
    assert!(mail[0].contains("From: MorphScreen <support@morphscreen.com>"), "{}", mail[0]);
    assert!(mail[0].contains("20,000 of this month's 25,000 calls on the Build plan"), "{}", mail[0]);
    // The rupee sign goes out quoted-printable, as =E2=82=B9.
    assert!(mail[0].contains("Past 25,000, calls go on as extra at =E2=82=B90.20 plus GST each"), "{}", mail[0]);
    assert_eq!(sent_at().await, 1);

    send_all(&pool, &mailer).await;
    assert_eq!(mine(&got).len(), 1, "once");
}
