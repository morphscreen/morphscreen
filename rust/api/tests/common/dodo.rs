//! A stand-in for Dodo Payments' API, as far as billing uses it. It keeps
//! every call, each checkout and each subscription's state, as Dodo would, and
//! its webhooks are signed as Dodo signs them (Standard Webhooks).

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{Method, StatusCode};
use axum::routing::any;
use axum::{Json, Router};
use base64::Engine;
use hmac::{Hmac, Mac};
use morphscreen_api::billing::Billing;
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// The webhook secret's key.
pub const KEY: &[u8] = b"the stand-in's webhook signing key";
/// The stand-in's next billing date: 27 Nov 2026.
pub const NEXT: &str = "2026-11-27T00:00:00Z";

pub type Calls = Arc<Mutex<Vec<(String, String, Value)>>>;

/// Dodo's side, as the stand-in keeps it: subscriptions and checkouts.
#[derive(Default)]
pub struct Books {
    pub subs: HashMap<String, Value>,
    pub checkouts: HashMap<String, Value>,
    /// A change now waits here for its charge, as Dodo's does, until a test applies it.
    pub charging: bool,
    /// Each payment's product: its one line item, which a part refund must name.
    pub paid_for: HashMap<String, Value>,
    /// The payments made, as Dodo lists them.
    pub payments: Vec<Value>,
}

#[derive(Clone)]
pub struct Dodo {
    pub base: String,
    pub calls: Calls,
    pub books: Arc<Mutex<Books>>,
}

pub fn uid(prefix: &str) -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    format!("{prefix}_t{}x{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

/// Seconds since 1970 as an ISO date, as Dodo writes its times.
pub fn iso(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

async fn answer(State(dodo): State<Dodo>, method: Method, Path(path): Path<String>, uri: axum::http::Uri, body: Bytes) -> (StatusCode, Json<Value>) {
    let b: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    dodo.calls.lock().unwrap().push((method.to_string(), format!("/{path}"), b.clone()));
    let p: Vec<&str> = path.split('/').collect();
    let mut d = dodo.books.lock().unwrap();
    let charging = d.charging;
    let ok = |v: Value| (StatusCode::OK, Json(v));
    let missing = || (StatusCode::NOT_FOUND, Json(json!({ "code": "NOT_FOUND", "message": "not found" })));
    match (method.as_str(), p.as_slice()) {
        ("POST", ["products"]) => ok(json!({ "product_id": uid("pdt"), "price": b["price"] })),
        ("POST", ["checkouts"]) => {
            let id = uid("cks");
            d.checkouts.insert(id.clone(), json!({ "id": id, "body": b, "payment_status": null, "payment_id": null }));
            ok(json!({ "session_id": id, "checkout_url": format!("https://test.checkout.dodopayments.com/session/{id}") }))
        }
        ("GET", ["checkouts", id]) => match d.checkouts.get(*id) {
            Some(k) => ok(json!({ "id": id, "payment_status": k["payment_status"], "payment_id": k["payment_id"] })),
            None => missing(),
        },
        // A subscription's payments, as Dodo lists them.
        ("GET", ["payments"]) => {
            let sub = uri.query().unwrap_or("").split('&').find_map(|kv| kv.strip_prefix("subscription_id=")).unwrap_or("");
            ok(json!({ "items": d.payments.iter().filter(|p| p["subscription_id"] == json!(sub)).cloned().collect::<Vec<_>>() }))
        }
        // A subscription's payment: no cart, as Dodo keeps the cart for one-time products.
        ("GET", ["payments", id]) => {
            let sub = d.checkouts.values().find(|k| k["payment_id"] == json!(id)).map(|k| k["subscription"].clone());
            let sub = sub.or_else(|| d.subs.keys().find(|s| id.starts_with(&format!("pay_{s}"))).map(|s| json!(s))).unwrap_or(Value::Null);
            ok(json!({ "payment_id": id, "subscription_id": sub, "product_cart": null, "status": "succeeded", "currency": "USD" }))
        }
        // Another test's subscription (they share the database): this Dodo doesn't know it.
        ("GET", ["subscriptions", id]) => match d.subs.get(*id) {
            Some(s) => ok(s.clone()),
            None => missing(),
        },
        ("PATCH", ["subscriptions", id]) => match d.subs.get_mut(*id) {
            Some(s) => {
                if let Some(c) = b.get("cancel_at_next_billing_date") {
                    s["cancel_at_next_billing_date"] = c.clone();
                }
                if b["status"] == json!("cancelled") {
                    s["status"] = json!("cancelled");
                    s["cancelled_at"] = json!(iso(now()));
                }
                ok(s.clone())
            }
            None => missing(),
        },
        // As Dodo answers: a change on the next billing date takes only full_immediately.
        ("POST", ["subscriptions", _, "change-plan"]) if b["effective_at"] == json!("next_billing_date") && b["proration_billing_mode"] != json!("full_immediately") => {
            (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "code": "INVALID_REQUEST", "message": "Only full_immediately proration mode is allowed with effective_at: next_billing_date" })))
        }
        ("POST", ["subscriptions", id, "change-plan"]) => match d.subs.get_mut(*id) {
            Some(s) => {
                if b["effective_at"] == json!("next_billing_date") {
                    s["scheduled_change"] = json!({ "id": uid("spc"), "product_id": b["product_id"], "quantity": 1, "effective_at": NEXT, "created_at": iso(now()), "addons": [] });
                } else if charging {
                    s["charging_for"] = b["product_id"].clone();
                } else {
                    s["product_id"] = b["product_id"].clone();
                    s["scheduled_change"] = Value::Null;
                }
                ok(json!({}))
            }
            None => missing(),
        },
        ("DELETE", ["subscriptions", id, "change-plan", "scheduled"]) => match d.subs.get_mut(*id) {
            Some(s) => {
                s["scheduled_change"] = Value::Null;
                ok(json!({}))
            }
            None => missing(),
        },
        ("POST", ["subscriptions", _, "charge"]) => ok(json!({ "payment_id": uid("pay") })),
        // As Dodo answers: a part refund names the product the payment was for.
        ("POST", ["refunds"]) => match (b["items"][0]["item_id"].as_str(), d.paid_for.get(b["payment_id"].as_str().unwrap_or(""))) {
            (Some(item), Some(product)) if json!(item) != *product => (StatusCode::BAD_REQUEST, Json(json!({ "code": "LINE_ITEM_NOT_FOUND", "message": format!("Line item {item} not found in payment") }))),
            _ => ok(json!({ "refund_id": uid("ref"), "payment_id": b["payment_id"], "status": "succeeded" })),
        },
        ("POST", ["customers", id, "customer-portal", "session"]) => ok(json!({ "link": format!("https://test.customer.dodopayments.com/{id}") })),
        _ => (StatusCode::BAD_REQUEST, Json(json!({ "code": "NOT_IN_STAND_IN", "message": format!("{method} /{path} isn't in the stand-in") }))),
    }
}

impl Dodo {
    pub async fn start() -> Dodo {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dodo = Dodo { base: format!("http://{}", l.local_addr().unwrap()), calls: Calls::default(), books: Arc::default() };
        let router = Router::new().route("/{*path}", any(answer)).with_state(dodo.clone());
        tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
        dodo
    }

    /// Billing in test mode, talking to this stand-in, with its webhook secret.
    pub fn billing(&self) -> Billing {
        let mut b = Billing::new("dodo_test_k", &format!("whsec_{}", base64::engine::general_purpose::STANDARD.encode(KEY)));
        b.base = self.base.clone();
        b.pace = std::time::Duration::ZERO;
        b.wait = std::time::Duration::ZERO;
        b
    }

    /// The bodies of the calls made to `method path`, oldest first.
    pub fn called(&self, method: &str, path: &str) -> Vec<Value> {
        self.calls.lock().unwrap().iter().filter(|(m, p, _)| m == method && p == path).map(|c| c.2.clone()).collect()
    }

    /// The customer pays the checkout at `url` on Dodo's page: the subscription
    /// Dodo makes from it, active, its id. No webhook is sent here.
    pub fn pay(&self, url: &str) -> String {
        let session = url.rsplit('/').next().unwrap().to_string();
        let mut d = self.books.lock().unwrap();
        let k = d.checkouts.get(&session).cloned().expect("a checkout the stand-in made");
        let sub = uid("sub");
        d.subs.insert(sub.clone(), subscription(&sub, k["body"]["product_cart"][0]["product_id"].clone(), k["body"]["metadata"].clone(), &format!("cus_{session}")));
        d.paid_for.insert(format!("pay_{sub}1"), k["body"]["product_cart"][0]["product_id"].clone());
        d.payments.push(json!({ "payment_id": format!("pay_{sub}1"), "subscription_id": sub, "total_amount": 4_900, "currency": "USD", "status": "succeeded", "created_at": iso(now()), "metadata": {} }));
        let k = d.checkouts.get_mut(&session).unwrap();
        k["payment_status"] = json!("succeeded");
        k["payment_id"] = json!(format!("pay_{sub}1"));
        k["subscription"] = json!(sub);
        sub
    }

    /// A subscription Dodo has for an account, on `product`: one a test put in
    /// our database by hand.
    pub fn insert(&self, id: &str, account: i64, product: &str) {
        self.books.lock().unwrap().subs.insert(id.into(), subscription(id, json!(product), json!({ "account": account.to_string() }), &format!("cus_{id}")));
    }

    /// The subscription, as Dodo would now say it is.
    pub fn sub(&self, id: &str) -> Value {
        self.books.lock().unwrap().subs.get(id).cloned().expect("a subscription the stand-in has")
    }

    pub fn set(&self, id: &str, f: impl FnOnce(&mut Value)) {
        f(self.books.lock().unwrap().subs.get_mut(id).expect("a subscription the stand-in has"));
    }

    /// The subscription as a webhook carries it, with `status`.
    pub fn event(&self, id: &str, status: &str) -> Value {
        let mut s = self.sub(id);
        s["status"] = json!(status);
        s["payload_type"] = json!("Subscription");
        s
    }
}

fn subscription(id: &str, product: Value, metadata: Value, customer: &str) -> Value {
    json!({
        "subscription_id": id, "status": "active", "product_id": product, "quantity": 1, "metadata": metadata,
        "customer": { "customer_id": customer, "email": "x@test" }, "next_billing_date": NEXT, "previous_billing_date": "2026-10-27T00:00:00Z",
        "cancel_at_next_billing_date": false, "cancelled_at": null, "scheduled_change": null,
    })
}

/// A payment's webhook data.
pub fn payment(sub: &str, id: &str, amount: i64, currency: &str) -> Value {
    json!({ "payload_type": "Payment", "payment_id": id, "subscription_id": sub, "total_amount": amount, "currency": currency, "status": "succeeded", "metadata": {} })
}

/// The headers Dodo signs a webhook with: (id, timestamp, signature).
pub fn signed(id: &str, ts: i64, body: &str) -> (String, String, String) {
    let mut mac = Hmac::<Sha256>::new_from_slice(KEY).unwrap();
    mac.update(format!("{id}.{ts}.{body}").as_bytes());
    (id.to_string(), ts.to_string(), format!("v1,{}", base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes())))
}

/// A webhook sent to the server at `at`: its status and answer.
pub async fn send(at: &str, (id, ts, sig): (String, String, String), body: String) -> (u16, Value) {
    let res = reqwest::Client::new()
        .post(format!("{at}/v1/billing/dodo"))
        .header("webhook-id", id)
        .header("webhook-timestamp", ts)
        .header("webhook-signature", sig)
        .body(body)
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.json().await.unwrap_or(Value::Null))
}

/// A webhook as Dodo sends it, about something that happened at `when`, sent
/// twice, as Dodo may: the second changes nothing.
pub async fn hook_at(at: &str, id: &str, event: &str, data: Value, when: i64) {
    let body = json!({ "business_id": "bus_test", "type": event, "timestamp": iso(when), "data": data }).to_string();
    let msg = format!("msg_{}_{id}", std::process::id());
    let mut last = Value::Null;
    for _ in 0..2 {
        let (s, v) = send(at, signed(&msg, now(), &body), body.clone()).await;
        assert_eq!(s, 200, "{event}: {v}");
        last = v;
    }
    assert_eq!(last, json!({ "handled": "before" }), "the second delivery of {event} changed nothing");
}

/// A webhook about something that just happened (a second on, so it's after
/// whatever the request before it read from Dodo).
pub async fn hook(at: &str, id: &str, event: &str, data: Value) {
    hook_at(at, id, event, data, now() + 1).await
}
