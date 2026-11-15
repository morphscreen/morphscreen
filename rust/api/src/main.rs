//! msapi: the API server.
//!
//!   msapi serve [--addr 127.0.0.1:8780] [--origin URL] [--admin-addr 100.x.y.z:8790]
//!               [--replay DIR]... [--replay-pace recorded|none]
//!   msapi admin account EMAIL [PLAN] | project EMAIL NAME | key EMAIL PROJECT | revoke PREFIX
//!         | plan EMAIL PLAN [--yearly] | suspend EMAIL | restore EMAIL | debug EMAIL PROJECT on|off
//!         | usage EMAIL | role EMAIL on|off | link EMAIL | totp-reset EMAIL | migrate | dodo-products
//!   msapi repair --model M [--packs a,b] [--provider JSON] [--replies] FILE...
//!                                                   repair saved answers, one JSON line each
//!                                                   (the key from OPENROUTER_API_KEY; for bench/repair.mjs)
//!
//! --origin is where apps reach the API (https://api.morphscreen.com).
//! --admin-addr (or MORPHSCREEN_ADMIN_ADDR) serves the admin (admin.rs) on an
//! address of its own: the box's Tailscale one, as it only lets the tailnet
//! in. Its page is MORPHSCREEN_ADMIN_DIR (/usr/local/share/morphscreen-admin),
//! its sign-in links point at MORPHSCREEN_ADMIN_URL (http:// and the address).
//! --replay serves the recorded answers in DIR (a bench/raw folder) as models
//! named replay/<folder>/<answer>. Models run through OpenRouter on each
//! caller's own key (MORPHSCREEN_OPENROUTER_URL, https://openrouter.ai/api/v1
//! by default). What photo searches on an app's key found is kept under
//! MORPHSCREEN_MEDIA_CACHE (~/.cache/morphscreen/media);
//! MORPHSCREEN_TRUST_PROXY=1 behind Caddy; MORPHSCREEN_PHOTO_WAIT is how long
//! a live answer's photo line waits for its photos, in seconds (3).
//! MORPHSCREEN_REPAIR_LIMIT is the
//! longest a repair may take, in seconds (30). MORPHSCREEN_DATABASE_URL
//! (postgres://...) turns on accounts, keys and metering: every request then
//! needs its X-MorphScreen-Key; without it the server is open. With accounts,
//! MORPHSCREEN_OPENROUTER_KEY is our own OpenRouter key: a call without the
//! customer's runs the included model on it (included.rs), and its balance is
//! looked at hourly, a warning under MORPHSCREEN_CREDIT_ALERT dollars (10), the
//! free trial on it paused under MORPHSCREEN_TRIAL_RESERVE (3). With accounts,
//! MORPHSCREEN_SMTP_URL and MORPHSCREEN_MAIL_FROM send the month's warnings
//! (mail.rs); with those and MORPHSCREEN_TURNSTILE_SECRET sign-up opens
//! (signup.rs), its links opening at MORPHSCREEN_APP_URL
//! (https://morphscreen.com), the welcome mail offering MORPHSCREEN_DEMO_URL.
//! MORPHSCREEN_GITHUB_CLIENT_ID and _CLIENT_SECRET (a GitHub OAuth app's,
//! its callback MORPHSCREEN_APP_URL/v1/signin/github/callback) let people
//! sign up and in with GitHub (github.rs).
//! MORPHSCREEN_DODO_API_KEY and _WEBHOOK_SECRET turn billing on with Dodo
//! Payments (billing.rs): a dodo_test_ key in its test mode, a live one live;
//! MORPHSCREEN_DODO_URL for another host (a stand-in).
//! MORPHSCREEN_COUNTRY_DB
//! is DB-IP's country file (tools/country-db.sh fetches it), to tell where a
//! sign-up came from; read again when it changes. MORPHSCREEN_MODEL_API=openai
//! for an OpenAI-compatible server at MORPHSCREEN_OPENROUTER_URL that isn't
//! OpenRouter (a measurement on Google's, say): no OpenRouter-only fields.


/// Each answer's events are many small allocations; musl's malloc (the static
/// Linux build's) is slow at that, mimalloc isn't (roadmap G8).
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;
use morphscreen_api::country::Countries;
use morphscreen_api::meter::Meter;
use morphscreen_api::openrouter::OpenRouter;
use morphscreen_api::{accounts, db};
use morphscreen_api::replay::{Pace, Replay};
use morphscreen_api::{app, listen, Api};
use morphscreen_media::Media;
use std::net::SocketAddr;
use std::sync::Arc;

fn flag(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    args.remove(i);
    (i < args.len()).then(|| args.remove(i))
}

fn switch(args: &mut Vec<String>, name: &str) -> bool {
    let i = args.iter().position(|a| a == name);
    if let Some(i) = i {
        args.remove(i);
    }
    i.is_some()
}

/// The database MORPHSCREEN_DATABASE_URL names, its migrations applied; None
/// when it names none.
async fn database() -> Option<deadpool_postgres::Pool> {
    let url = std::env::var("MORPHSCREEN_DATABASE_URL").ok()?;
    let pool = db::pool(&url).expect("MORPHSCREEN_DATABASE_URL");
    for name in db::migrate(&pool).await.expect("migrations") {
        eprintln!("migration applied: {name}");
    }
    Some(pool)
}

/// Accounts, projects, keys and plans, by hand until sign-up and the admin pages.
async fn admin(args: Vec<String>) {
    let Some(pool) = database().await else {
        eprintln!("set MORPHSCREEN_DATABASE_URL");
        std::process::exit(2);
    };
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match a.as_slice() {
        ["account", email] => accounts::create_account(&pool, email, "free").await.map(|id| format!("account {id}")),
        ["account", email, plan] => accounts::create_account(&pool, email, plan).await.map(|id| format!("account {id}")),
        ["project", email, name] => accounts::create_project(&pool, email, name).await.map(|id| format!("project {id}")),
        // The only time the key is shown: it is kept as a hash.
        ["key", email, project] => accounts::create_key(&pool, email, project).await,
        ["revoke", prefix] => accounts::revoke_key(&pool, prefix).await.map(|n| format!("{n} revoked")),
        ["plan", email, plan] => accounts::set_plan(&pool, email, plan, false, "admin").await.map(|_| "done".into()),
        ["plan", email, plan, "--yearly"] => accounts::set_plan(&pool, email, plan, true, "admin").await.map(|_| "done, yearly".into()),
        ["suspend", email] => accounts::set_suspended(&pool, email, true, "admin").await.map(|_| "suspended".into()),
        ["restore", email] => accounts::set_suspended(&pool, email, false, "admin").await.map(|_| "restored".into()),
        ["debug", email, project, on @ ("on" | "off")] => accounts::set_debug(&pool, email, project, *on == "on", "admin").await.map(|_| format!("debug logs {on}")),
        ["usage", email] => match accounts::find(&pool, email).await {
            Ok(id) => accounts::usage(&pool, id).await.map(|u| format!("this month {} calls, today {}, renders {}", u.month_calls, u.today_calls, u.month_renders)),
            Err(e) => Err(e),
        },
        ["role", email, on @ ("on" | "off")] => morphscreen_api::admin::set_role(&pool, email, *on == "on").await.map(|n| format!("admin {on} for {n} account")),
        // The admin's sign-in link printed here, for the first sign-in or with mail down.
        ["link", email] => {
            let url = std::env::var("MORPHSCREEN_ADMIN_URL").unwrap_or_else(|_| "http://127.0.0.1:8790".into());
            morphscreen_api::admin::admin_link(&pool, email, &url).await.and_then(|l| l.ok_or_else(|| format!("{email} isn't an admin")))
        }
        ["totp-reset", email] => morphscreen_api::admin::reset_totp(&pool, email).await.map(|n| format!("{n} reset: the next sign-in sets the authenticator up")),
        ["migrate"] => Ok("migrations applied".into()),
        // Dodo's product for every plan, cycle and currency, made where it isn't yet (before going live).
        ["dodo-products"] => match morphscreen_api::billing::Billing::from_env() {
            Some(b) => b.products(&pool).await.map(|lines| lines.join("\n")),
            None => Err("billing is off: MORPHSCREEN_DODO_API_KEY and MORPHSCREEN_DODO_WEBHOOK_SECRET aren't set".into()),
        },
        _ => {
            eprintln!("msapi admin account EMAIL [PLAN] | project EMAIL NAME | key EMAIL PROJECT | revoke PREFIX | plan EMAIL PLAN [--yearly] | suspend EMAIL | restore EMAIL | debug EMAIL PROJECT on|off | usage EMAIL | role EMAIL on|off | link EMAIL | totp-reset EMAIL | migrate | dodo-products");
            std::process::exit(2);
        }
    };
    match done {
        Ok(s) => println!("{s}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

/// OpenRouter, or the OpenAI-compatible server the environment names.
fn model_api() -> OpenRouter {
    let mut or = OpenRouter::new(&std::env::var("MORPHSCREEN_OPENROUTER_URL").unwrap_or_else(|_| "https://openrouter.ai/api/v1".into()));
    or.openrouter_fields = std::env::var("MORPHSCREEN_MODEL_API").map_or(true, |v| v != "openai");
    or
}

fn repair_limit() -> std::time::Duration {
    std::time::Duration::from_secs(std::env::var("MORPHSCREEN_REPAIR_LIMIT").ok().and_then(|v| v.parse().ok()).unwrap_or(30))
}

/// Ctrl-C, or SIGTERM from podman or systemd.
async fn stopped() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    eprintln!("stopping: no new connections; streams in progress run to their end");
}

#[tokio::main]
async fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = if args.is_empty() { String::new() } else { args.remove(0) };
    if cmd == "repair" {
        return repair(args).await;
    }
    if cmd == "admin" {
        return admin(args).await;
    }
    if cmd != "serve" {
        eprintln!("msapi serve [--addr 127.0.0.1:8780] [--origin URL] [--admin-addr ADDR] [--replay DIR]... [--replay-pace recorded|none]");
        std::process::exit(2);
    }
    let addr = flag(&mut args, "--addr").unwrap_or_else(|| "127.0.0.1:8780".into());
    let admin_addr = flag(&mut args, "--admin-addr").or_else(|| std::env::var("MORPHSCREEN_ADMIN_ADDR").ok().filter(|a| !a.is_empty()));
    let origin = flag(&mut args, "--origin").unwrap_or_else(|| format!("http://{addr}"));
    let pace = match flag(&mut args, "--replay-pace").as_deref() {
        None | Some("recorded") => Pace::Recorded,
        Some("none") => Pace::None,
        Some(p) => panic!("--replay-pace recorded or none, not {p}"),
    };
    let mut dirs = Vec::new();
    while let Some(d) = flag(&mut args, "--replay") {
        dirs.push(d);
    }
    if !args.is_empty() {
        panic!("unknown arguments: {}", args.join(" "));
    }
    let replay = if dirs.is_empty() {
        None
    } else {
        let r = Replay::load(&dirs, pace).expect("--replay: read the folder");
        eprintln!("replaying {} recorded answers ({pace:?} pace)", r.len());
        Some(r)
    };
    let mut api = Api::new(replay);
    api.repair_limit = repair_limit();
    api.media = Some(Arc::new(Media::from_env()));
    if let Some(s) = std::env::var("MORPHSCREEN_PHOTO_WAIT").ok().and_then(|v| v.parse::<f64>().ok()).filter(|s| s.is_finite() && *s >= 0.0) {
        api.photo_wait = std::time::Duration::from_secs_f64(s);
    }
    api.openrouter = Some(model_api());
    api.trust_proxy = std::env::var("MORPHSCREEN_TRUST_PROXY").is_ok_and(|v| v == "1");
    if let Ok(path) = std::env::var("MORPHSCREEN_COUNTRY_DB") {
        let c = Arc::new(Countries::open(&path).expect("MORPHSCREEN_COUNTRY_DB"));
        c.clone().keep_fresh();
        api.countries = Some(c);
    }
    let pool = database().await;
    if let Some(pool) = &pool {
        db::keep_retention(pool.clone());
        api.meter = Some(Arc::new(Meter::new(pool.clone())));
        eprintln!("accounts on: every request needs its X-MorphScreen-Key");
        // A sender set wrong leaves mail off, not the API down.
        let mailer: Option<Arc<morphscreen_api::mail::Mailer>> = match morphscreen_api::mail::Mailer::from_env().and_then(|m| Ok(m.zip(Some(morphscreen_api::mail::Mailer::caps_from_env()?)))) {
            Ok(Some((m, (per_day, per_month)))) => {
                let m = Arc::new(m.counted(pool.clone(), per_day, per_month));
                morphscreen_api::mail::keep_sending(pool.clone(), m.clone());
                eprintln!("mail: warnings go out through MORPHSCREEN_SMTP_URL, {per_day} a day and {per_month} a month at most (0: no cap)");
                Some(m)
            }
            Ok(None) => {
                eprintln!("mail: no sender (MORPHSCREEN_SMTP_URL), so warnings wait in quota_warnings");
                None
            }
            Err(e) => {
                eprintln!("mail: off: {e}");
                None
            }
        };
        morphscreen_api::included::keep_free_budget(pool.clone(), api.free.clone(), mailer.clone());
        api.mailer = mailer;
        api.signup = Arc::new(morphscreen_api::signup::Signup::from_env());
        match morphscreen_api::billing::Billing::from_env() {
            Some(b) => {
                let b = Arc::new(b);
                morphscreen_api::billing::keep_billing(b.clone(), api.mailer.clone(), pool.clone());
                eprintln!("billing: Dodo Payments on, {} mode", if b.live() { "live" } else { "test" });
                api.billing = Some(b);
            }
            None => eprintln!("billing: off until MORPHSCREEN_DODO_API_KEY and MORPHSCREEN_DODO_WEBHOOK_SECRET are set"),
        }
        match morphscreen_api::github::GitHub::from_env() {
            Some(g) => {
                eprintln!("sign-in with GitHub: on");
                api.github = Some(Arc::new(g));
            }
            None => eprintln!("sign-in with GitHub: off until MORPHSCREEN_GITHUB_CLIENT_ID and _CLIENT_SECRET are set"),
        }
        if api.signup.turnstile.is_none() || api.mailer.is_none() {
            eprintln!("sign-up: closed until MORPHSCREEN_TURNSTILE_SECRET and a mail sender are set");
        }
    }
    // Our key, for the model included on paid plans; it needs accounts to count against.
    if let Some(key) = std::env::var("MORPHSCREEN_OPENROUTER_KEY").ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
        if pool.is_none() {
            eprintln!("MORPHSCREEN_OPENROUTER_KEY is set without a database: the included model needs accounts, so it stays off");
        } else {
            let alert = std::env::var("MORPHSCREEN_CREDIT_ALERT").ok().and_then(|v| v.parse().ok()).unwrap_or(10.0);
            let reserve = std::env::var("MORPHSCREEN_TRIAL_RESERVE").ok().and_then(|v| v.parse().ok()).unwrap_or(3.0);
            let base = std::env::var("MORPHSCREEN_OPENROUTER_URL").unwrap_or_else(|_| "https://openrouter.ai/api/v1".into());
            morphscreen_api::included::keep_watch(base.trim_end_matches('/').to_string(), key.clone(), alert, reserve, api.trial_paused.clone(), pool.clone());
            api.included = Some(key);
            let pg = Arc::new(morphscreen_api::playground::Playground::new(pool.clone()));
            if let Err(e) = pg.load().await {
                eprintln!("playground: today's spend: {e}");
            }
            api.playground = Some(pg);
            eprintln!("the playground: ${:.2} a day on our key, {} prompts a visitor", morphscreen_api::playground::BUDGET, morphscreen_api::playground::PER_VISITOR);
            eprintln!("the model included on paid plans: {} on our key", morphscreen_api::included::MODEL);
        }
    }
    let api = Arc::new(api);
    if let Some(at) = admin_addr {
        if api.meter.is_none() {
            eprintln!("--admin-addr without a database: the admin stays off");
        } else {
            let admin = Arc::new(morphscreen_api::admin::Admin {
                api: api.clone(),
                dir: std::env::var("MORPHSCREEN_ADMIN_DIR").map(std::path::PathBuf::from).unwrap_or_else(|_| "/usr/local/share/morphscreen-admin".into()),
                url: std::env::var("MORPHSCREEN_ADMIN_URL").unwrap_or_else(|_| format!("http://{at}")),
                // On this machine only, for trying the page out: never on the box, whose admin listens on its tailnet address.
                allow_loopback: at.starts_with("127.0.0.1:") && std::env::var("MORPHSCREEN_ADMIN_LOOPBACK").is_ok_and(|v| v == "1"),
            });
            // The tailnet's address may come up after msapi does: the admin waits for it, the API never does.
            tokio::spawn(async move {
                let l = loop {
                    match listen(&at).await {
                        Ok(l) => break l,
                        Err(e) => {
                            eprintln!("admin: can't listen on {at} yet ({e}); trying again in 30 s");
                            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                        }
                    }
                };
                eprintln!("admin on {at}, the tailnet only");
                if let Err(e) = axum::serve(l, morphscreen_api::admin::app(admin).into_make_service_with_connect_info::<SocketAddr>()).await {
                    eprintln!("admin: stopped: {e}");
                }
            });
        }
    }
    let router = app(api);
    let l = listen(&addr).await.expect("bind");
    eprintln!("api on {origin}");
    axum::serve(l, router.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(stopped()).await.expect("serve");
}

/// Repairs saved answers the way a run would, and says how each went.
async fn repair(mut args: Vec<String>) {
    use morphscreen_api::options::Options;
    use morphscreen_api::repair::Repairer;
    let model = flag(&mut args, "--model").expect("--model M");
    let packs: Vec<String> = flag(&mut args, "--packs").map(|p| p.split(',').filter(|s| !s.is_empty()).map(String::from).collect()).unwrap_or_default();
    // OpenRouter's routing preferences, as an app would send them.
    let provider: Option<serde_json::Value> = flag(&mut args, "--provider").map(|p| serde_json::from_str(&p).expect("--provider: JSON"));
    // The model's own replies beside each result, to see why one was turned down.
    let replies = switch(&mut args, "--replies");
    let key = std::env::var("OPENROUTER_API_KEY").expect("OPENROUTER_API_KEY");
    let mut api = Api::new(None);
    api.log = false;
    api.repair_limit = repair_limit();
    api.openrouter = Some(model_api());
    let api = Arc::new(api);
    let opts = Options { packs, components: Vec::new(), image_hosts: Vec::new(), images: Default::default(), image_alts: Vec::new(), photos: None, output: "text", repair: true };
    let kit = api.kit(&opts).map_err(|f| f.message).expect("packs");
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(axum::http::header::AUTHORIZATION, format!("Bearer {key}").parse().expect("key"));
    let mut params = serde_json::Map::new();
    if let Some(p) = provider {
        params.insert("provider".into(), p);
    }
    let call = morphscreen_api::model::Call { model: model.clone(), messages: Vec::new(), params, blank_retry: false, fallbacks: Vec::new() };
    let r = Repairer { api: api.clone(), call, headers, payer: morphscreen_api::included::Payer::Theirs(key.clone()), kit: kit.clone(), req: "bench".into() };
    for file in &args {
        let text = std::fs::read_to_string(file).expect("read");
        let mut core = morphscreen_core::Parser::shared(kit.cat.clone());
        core.push(&text);
        core.finish(false);
        let line = match r.run(&text, &core).await {
            None => serde_json::json!({ "file": file, "errors_before": 0 }),
            Some(rep) => {
                let mut v = rep.json();
                v["file"] = serde_json::json!(file);
                v["errors_after"] = serde_json::json!(rep.fixed.as_ref().map(|f| morphscreen_api::repair::errors(&f.core).len()));
                if replies {
                    v["reply"] = serde_json::json!(rep.reply);
                    v["problems"] = serde_json::json!(morphscreen_api::repair::problems(&text, &core).iter().map(|p| format!("{} {}", p.line, p.advice)).collect::<Vec<_>>());
                }
                v
            }
        };
        println!("{line}");
    }
}
