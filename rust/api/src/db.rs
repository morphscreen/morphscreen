//! Postgres (roadmap G6): accounts, keys and what they used. Migrations are
//! SQL files named by when they were written, applied once each, in order,
//! when the server starts. No prompt or answer is kept, except for projects
//! that opt into debug logs, and those go after 7 days.

use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod, Runtime};
use std::time::Duration;
use tokio_postgres::NoTls;

/// The migrations, oldest first: (name, SQL).
pub const MIGRATIONS: &[(&str, &str)] = &[
    ("20261023120000_accounts", include_str!("../migrations/20261023120000_accounts.sql")),
    ("20261023143000_tracking", include_str!("../migrations/20261023143000_tracking.sql")),
    ("20261024100000_included", include_str!("../migrations/20261024100000_included.sql")),
    ("20261026120000_signup", include_str!("../migrations/20261026120000_signup.sql")),
    ("20261026150000_admin", include_str!("../migrations/20261026150000_admin.sql")),
    ("20261026180000_billing", include_str!("../migrations/20261026180000_billing.sql")),
    ("20261026210000_github", include_str!("../migrations/20261026210000_github.sql")),
    ("20261027120000_billing_state", include_str!("../migrations/20261027120000_billing_state.sql")),
    ("20261027180000_visits", include_str!("../migrations/20261027180000_visits.sql")),
    ("20261028180000_dodo", include_str!("../migrations/20261028180000_dodo.sql")),
    ("20261030120000_mail_daily", include_str!("../migrations/20261030120000_mail_daily.sql")),
    ("20261115120000_playground", include_str!("../migrations/20261115120000_playground.sql")),
];

/// How long a project's debug logs are kept.
pub const DEBUG_DAYS: i32 = 7;

/// A pool of connections to the database at `url` (postgres://...).
pub fn pool(url: &str) -> Result<Pool, String> {
    let cfg: tokio_postgres::Config = url.parse().map_err(|e| format!("the database URL: {e}"))?;
    let mgr = Manager::from_config(cfg, NoTls, ManagerConfig { recycling_method: RecyclingMethod::Fast });
    // A request that can't get a connection in 5 s fails, rather than waits for good.
    Pool::builder(mgr).max_size(16).runtime(Runtime::Tokio1).wait_timeout(Some(Duration::from_secs(5))).create_timeout(Some(Duration::from_secs(5))).build().map_err(|e| e.to_string())
}

/// A database error with Postgres's own message (tokio-postgres says only
/// "db error" otherwise).
pub fn said(e: tokio_postgres::Error) -> String {
    match e.as_db_error() {
        Some(d) => format!("{} ({})", d.message(), d.code().code()),
        None => e.to_string(),
    }
}

/// Applies the migrations not applied yet, in order; the names of those it
/// applied. Servers starting together take turns (an advisory lock).
pub async fn migrate(pool: &Pool) -> Result<Vec<&'static str>, String> {
    const LOCK: i64 = 0x4d53_4d49_4752; // "MSMIGR"
    let mut c = pool.get().await.map_err(|e| format!("the database: {e}"))?;
    c.execute("SELECT pg_advisory_lock($1)", &[&LOCK]).await.map_err(said)?;
    let result = async {
        c.batch_execute("CREATE TABLE IF NOT EXISTS schema_migrations (name text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())").await.map_err(said)?;
        let mut applied = Vec::new();
        for (name, sql) in MIGRATIONS {
            if c.query_opt("SELECT 1 FROM schema_migrations WHERE name = $1", &[name]).await.map_err(said)?.is_some() {
                continue;
            }
            let t = c.transaction().await.map_err(said)?;
            t.batch_execute(sql).await.map_err(|e| format!("{name}: {}", said(e)))?;
            t.execute("INSERT INTO schema_migrations (name) VALUES ($1)", &[name]).await.map_err(said)?;
            t.commit().await.map_err(said)?;
            applied.push(*name);
        }
        Ok(applied)
    }
    .await;
    c.execute("SELECT pg_advisory_unlock($1)", &[&LOCK]).await.map_err(said)?;
    result
}

/// Deletes debug logs older than their 7 days, magic links and GitHub
/// sign-ins' states a day old and sessions past their end; how many debug
/// logs went.
pub async fn retention(pool: &Pool) -> Result<u64, String> {
    let c = pool.get().await.map_err(|e| e.to_string())?;
    c.execute("DELETE FROM magic_links WHERE created_at < now() - interval '1 day'", &[]).await.map_err(said)?;
    c.execute("DELETE FROM oauth_states WHERE created_at < now() - interval '1 day'", &[]).await.map_err(said)?;
    c.execute("DELETE FROM sessions WHERE expires_at < now()", &[]).await.map_err(said)?;
    c.execute("DELETE FROM debug_logs WHERE at < now() - make_interval(days => $1)", &[&DEBUG_DAYS]).await.map_err(said)
}

/// Runs the retention every hour, for as long as the server does.
pub fn keep_retention(pool: Pool) {
    tokio::spawn(async move {
        loop {
            match retention(&pool).await {
                Ok(n) if n > 0 => eprintln!("debug logs past {DEBUG_DAYS} days deleted: {n}"),
                Err(e) => eprintln!("debug log retention: {e}"),
                _ => {}
            }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}
