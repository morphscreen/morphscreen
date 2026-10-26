//! The month's warnings by mail (roadmap G5), on a real database
//! (MORPHSCREEN_DATABASE_URL; skipped without it) and a stand-in mail server
//! on this machine that keeps what it's sent.

use morphscreen_api::mail::{send_queued, Mailer};
use morphscreen_api::{accounts, db};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// What the stand-in was sent: each mail's recipient and its text.
type Got = Arc<Mutex<Vec<(String, String)>>>;

/// A mail server that speaks just enough SMTP; with `refuse` set it turns every sender down.
async fn stand_in(refuse: Arc<AtomicBool>) -> (String, Got) {
    let got: Got = Arc::default();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("smtp://127.0.0.1:{}", l.local_addr().unwrap().port());
    let kept = got.clone();
    tokio::spawn(async move {
        loop {
            let (sock, _) = l.accept().await.unwrap();
            let (got, refuse) = (kept.clone(), refuse.clone());
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut lines = BufReader::new(r).lines();
                w.write_all(b"220 stand-in\r\n").await.unwrap();
                let (mut to, mut data, mut reading) = (String::new(), String::new(), false);
                while let Ok(Some(line)) = lines.next_line().await {
                    if reading {
                        if line == "." {
                            reading = false;
                            got.lock().unwrap().push((std::mem::take(&mut to), std::mem::take(&mut data)));
                            w.write_all(b"250 kept\r\n").await.unwrap();
                        } else {
                            data.push_str(&line);
                            data.push('\n');
                        }
                        continue;
                    }
                    let verb = line.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
                    let reply: &[u8] = match verb.as_str() {
                        "EHLO" | "HELO" => b"250 stand-in\r\n",
                        "MAIL" if refuse.load(Ordering::Relaxed) => b"550 not today\r\n",
                        "RCPT" => {
                            to = line.split(['<', '>']).nth(1).unwrap_or("").to_string();
                            b"250 ok\r\n"
                        }
                        "DATA" => {
                            reading = true;
                            b"354 go on\r\n"
                        }
                        "QUIT" => {
                            let _ = w.write_all(b"221 bye\r\n").await;
                            break;
                        }
                        _ => b"250 ok\r\n",
                    };
                    w.write_all(reply).await.unwrap();
                }
            });
        }
    });
    (url, got)
}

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
    c.execute("INSERT INTO usage_daily (account_id, day, calls) VALUES ($1, (now() AT TIME ZONE 'utc')::date, 20000)", &[&account]).await.unwrap();
    c.execute("INSERT INTO quota_warnings (account_id, month, percent) VALUES ($1, date_trunc('month', now() AT TIME ZONE 'utc')::date, 80)", &[&account]).await.unwrap();
    c.execute("INSERT INTO quota_warnings (account_id, month, percent) VALUES ($1, (date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date, 100)", &[&account]).await.unwrap();
    // As a mail app reads it: quoted-printable's soft line breaks joined.
    let mine = |got: &Got| got.lock().unwrap().iter().filter(|(to, _)| *to == email).map(|(_, d)| d.replace("=\n", "").replace("=3D", "=")).collect::<Vec<_>>();
    let sent_at = || async { c.query_one("SELECT count(*) FILTER (WHERE sent_at IS NOT NULL) FROM quota_warnings WHERE account_id = $1", &[&account]).await.unwrap().get::<_, i64>(0) };

    let refuse = Arc::new(AtomicBool::new(true));
    let (url, got) = stand_in(refuse.clone()).await;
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
    assert!(mail[0].contains("Past 25,000, calls go on as extra at $0.002 each"), "{}", mail[0]);
    assert_eq!(sent_at().await, 1);

    send_all(&pool, &mailer).await;
    assert_eq!(mine(&got).len(), 1, "once");
}
