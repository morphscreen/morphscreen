//! Visits to the website, counted without cookies (roadmap N6): through the
//! API as morphscreen.com sends them, into the day's totals the admin reads
//! (MORPHSCREEN_DATABASE_URL; skipped without it).

mod common;

use common::serve;
use morphscreen_api::meter::Meter;
use morphscreen_api::{db, Api};
use serde_json::json;
use std::sync::Arc;

async fn visit(at: &str, from: &str, agent: &str, body: serde_json::Value) -> u16 {
    reqwest::Client::new().post(format!("{at}/v1/visit")).header("x-forwarded-for", from).header("user-agent", agent).body(body.to_string()).send().await.unwrap().status().as_u16()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_visit_counts_its_visitor_once_a_day_and_each_page_once() {
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the database tests");
        return;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    // This test's own page, so other runs' rows stay out of its sums.
    let page = format!("/test-{}", std::process::id());
    pool.get().await.unwrap().execute("DELETE FROM visits WHERE path LIKE '/test-%'", &[]).await.unwrap();
    let mut api = Api::new(None);
    api.meter = Some(Arc::new(Meter::new(pool.clone())));
    api.trust_proxy = true;
    let at = serve(api).await;
    let firefox = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15.6) Gecko/20100101 Firefox/140.0";
    let chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0 Safari/537.36";

    // One visitor from Hacker News, reloading; another browser on the same network; a bot.
    for _ in 0..3 {
        assert_eq!(visit(&at, "198.51.100.7", firefox, json!({ "path": page, "source": "news.ycombinator.com" })).await, 204);
    }
    assert_eq!(visit(&at, "198.51.100.7", chrome, json!({ "path": page, "source": "" })).await, 204);
    assert_eq!(visit(&at, "198.51.100.8", "Googlebot/2.1 (+http://www.google.com/bot.html)", json!({ "path": page })).await, 204);
    // A second page for the first visitor, and requests that aren't visits.
    assert_eq!(visit(&at, "198.51.100.7", firefox, json!({ "path": format!("{page}/pricing"), "source": "news.ycombinator.com" })).await, 204);
    for bad in [json!({ "path": "/<script>" }), json!({ "source": "x" }), json!("not an object")] {
        assert_eq!(visit(&at, "198.51.100.9", firefox, bad).await, 204, "the same answer, counted or not");
    }

    let c = pool.get().await.unwrap();
    let rows = c
        .query("SELECT path, source, country, pages, visitors FROM visits WHERE path LIKE $1 || '%' AND day = (now() AT TIME ZONE 'utc')::date ORDER BY path, source", &[&page])
        .await
        .unwrap();
    let got: Vec<(String, String, String, i32, i32)> = rows.iter().map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4))).collect();
    assert_eq!(
        got,
        vec![
            (page.clone(), "direct".into(), "--".into(), 1, 1),
            (page.clone(), "news.ycombinator.com".into(), "--".into(), 1, 1),
            (format!("{page}/pricing"), "news.ycombinator.com".into(), "--".into(), 1, 0),
        ],
        "two visitors, three pages: no reload, bot or malformed request counted"
    );
    // Nothing kept could tell a visitor again: no address, no hash.
    let columns: Vec<String> = c.query("SELECT column_name::text FROM information_schema.columns WHERE table_name = 'visits'", &[]).await.unwrap().iter().map(|r| r.get(0)).collect();
    assert!(columns.iter().all(|c| ["day", "path", "source", "country", "pages", "visitors"].contains(&c.as_str())), "{columns:?}");
    c.execute("DELETE FROM visits WHERE path LIKE $1 || '%'", &[&page]).await.unwrap();
}
