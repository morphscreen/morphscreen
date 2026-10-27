//! The tracking plan (roadmap V1, docs/tracking.md) and the server agree:
//! the events it lists are the ones the server writes, its quota limits are
//! the plans', and every query in it runs on the real schema, over a sign-up,
//! a payment and an answer with an error (MORPHSCREEN_DATABASE_URL; that test
//! is skipped without it).

use morphscreen_api::db;
use morphscreen_api::events::Event;
use morphscreen_api::plans::PLANS;
use serde_json::json;
use std::collections::BTreeSet;

const PLAN: &str = include_str!("../../../docs/tracking.md");

fn queries() -> Vec<&'static str> {
    PLAN.split("```sql\n").skip(1).map(|b| b.split("```").next().unwrap()).collect()
}

#[test]
fn the_events_written_down_are_the_ones_the_server_writes() {
    let events = &PLAN[PLAN.find("\n## Events").unwrap() + 1..];
    let events = &events[..events.find("\n## ").unwrap()];
    let listed: BTreeSet<&str> = events.lines().filter_map(|l| l.strip_prefix("| `")).filter_map(|l| l.split('`').next()).collect();
    let server: BTreeSet<&str> = Event::ALL.iter().map(|e| e.name()).collect();
    assert_eq!(listed, server);
}

#[test]
fn the_quota_limits_written_down_are_the_plans() {
    for p in PLANS {
        assert!(PLAN.contains(&format!("('{}', {})", p.name, p.monthly)), "{} at {} calls a month", p.name, p.monthly);
        // The margin's prices: a month, a year, an extra call, the month's calls.
        let extra = p.extra.map_or("0".to_string(), |e| format!("{e}"));
        assert!(PLAN.contains(&format!("('{}', {}, {}, {extra}, {})", p.name, p.usd_month, p.usd_year, p.monthly)), "{}'s prices", p.name);
        // Recurring revenue reads each subscription's recorded price, so no price is written down for it to fall behind.
        assert!(!PLAN.contains(&format!("('{}', 'INR', {}, {})", p.name, p.inr_month, p.inr_year)), "no rupee price written down for {}", p.name);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_number_written_down_has_a_query_that_runs() {
    let qs = queries();
    assert!(qs.len() >= 15, "{} queries", qs.len());
    let Ok(url) = std::env::var("MORPHSCREEN_DATABASE_URL") else {
        eprintln!("skipped: set MORPHSCREEN_DATABASE_URL to run the queries");
        return;
    };
    let pool = db::pool(&url).unwrap();
    db::migrate(&pool).await.unwrap();
    let mut c = pool.get().await.unwrap();
    // All in a transaction that's thrown away: the rows are only for the queries to read.
    let t = c.transaction().await.unwrap();
    let email = format!("tracking-{}@test.morphscreen.com", std::process::id());
    let account: i64 = t.query_one("INSERT INTO accounts (email, email_key, plan) VALUES ($1, $1, 'build') RETURNING id", &[&email]).await.unwrap().get(0);
    let project: i64 = t.query_one("INSERT INTO projects (account_id, name) VALUES ($1, 'app') RETURNING id", &[&account]).await.unwrap().get(0);
    let hash = morphscreen_api::accounts::hash(&email);
    let key: i64 = t.query_one("INSERT INTO api_keys (project_id, prefix, hash) VALUES ($1, 'ms_live_test', $2) RETURNING id", &[&project, &hash]).await.unwrap().get(0);
    let event = "INSERT INTO events (at, name, account_id, country, props) VALUES (now() - $1 * interval '1 day', $2, $3, $4, $5)";
    t.execute(event, &[&10f64, &"signed_up", &account, &Some("IN"), &json!({ "utm_source": "hn" })]).await.unwrap();
    t.execute(event, &[&10f64, &"email_verified", &account, &None::<&str>, &json!({})]).await.unwrap();
    t.execute(event, &[&9f64, &"plan_started", &account, &None::<&str>, &json!({ "plan": "build", "yearly": false, "amount": 4900, "currency": "USD" })]).await.unwrap();
    let call = "INSERT INTO calls (account_id, project_id, key_id, at, endpoint, model, outcome, counted, ms, valid, repaired, prompt, answered_by, model_valid, model_errors, repair_rounds, first_ms)
                VALUES ($1, $2, $3, now() - $4 * interval '1 day', $5, 'deepseek/deepseek-v4-flash', 'done', true, 2400, true, $6, 'a1b2c3d4e5f6', 'deepseek/deepseek-v4-flash', $7, $8, $9, $10)";
    for day in [9f64, 3.0] {
        t.execute(call, &[&account, &project, &key, &day, &"chat", &Some(true), &Some(false), &json!([{ "component": "Table", "class": "unknown-prop" }]), &Some(1i16), &Some(310i32)]).await.unwrap();
    }
    t.execute(call, &[&account, &project, &key, &1f64, &"render", &None::<bool>, &None::<bool>, &json!([]), &None::<i16>, &None::<i32>]).await.unwrap();
    t.execute("INSERT INTO usage_daily (account_id, day, calls, renders) VALUES ($1, (now() AT TIME ZONE 'utc')::date, 2, 1)", &[&account]).await.unwrap();
    t.execute("INSERT INTO subscriptions (id, account_id, plan, yearly, currency, status, price) VALUES ($1, $2, 'build', false, 'INR', 'active', 399900)", &[&format!("sub_tracking_{}", std::process::id()), &account]).await.unwrap();
    t.execute("INSERT INTO quota_warnings (account_id, month, percent) VALUES ($1, date_trunc('month', now() AT TIME ZONE 'utc')::date, 80)", &[&account]).await.unwrap();
    for (i, q) in qs.iter().enumerate() {
        let rows = match t.query(*q, &[]).await {
            Ok(rows) => rows,
            Err(e) => panic!("query {} doesn't run: {}\n{q}", i + 1, db::said(e)),
        };
        if q.contains("AS sign_ups") {
            assert!(rows.iter().any(|r| r.get::<_, String>("source") == "hn" && r.get::<_, String>("country") == "IN"), "the sign-up, by its source and country");
        }
        if q.contains("jsonb_array_elements") {
            assert!(rows.iter().any(|r| r.get::<_, String>("component") == "Table" && r.get::<_, i64>("errors") >= 2), "the errors, by component");
        }
        if q.contains("AS monthly_recurring") {
            let r = rows.iter().find(|r| r.get::<_, String>("currency") == "INR").expect("the rupee subscription");
            assert!(r.get::<_, i64>("paying") >= 1, "the active subscription");
            let mrr: f64 = t.query_one(&format!("SELECT monthly_recurring::float8 FROM ({}) m WHERE currency = 'INR'", q.trim().trim_end_matches(';')), &[]).await.unwrap().get(0);
            assert!(mrr >= 3999.0, "₹3,999 a month from its recorded price, not a price written in the query: {mrr}");
        }
        if q.contains("AS called_in_week_2") {
            let r = rows.iter().find(|r| r.get::<_, String>("source") == "hn").expect("the sign-up's week");
            let n = |c: &str| r.get::<_, i64>(c);
            assert!(n("paid") >= 1 && n("called_in_week_1") >= 1 && n("called_in_week_2") >= 1, "the account at every step");
        }
    }
    // The admin's analytics run the same queries (analytics.rs), each row in its columns' order.
    for n in morphscreen_api::analytics::numbers() {
        let v = morphscreen_api::analytics::run(&t, &n).await.unwrap_or_else(|e| panic!("{}: {e}", n.title));
        let width = v["columns"].as_array().unwrap().len();
        assert!(width > 0 && v["rows"].as_array().unwrap().iter().all(|r| r.as_array().unwrap().len() == width), "{}", n.title);
        if n.title == "Sign-ups" {
            assert_eq!(v["columns"], json!(["week", "source", "country", "sign_ups"]));
            assert!(v["rows"].as_array().unwrap().iter().any(|r| r[1] == json!("hn") && r[2] == json!("IN")));
        }
    }
    t.rollback().await.unwrap();
}
