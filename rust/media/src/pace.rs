//! Outgoing calls paced to each source's rules (roadmap Q14), so heavy
//! traffic slows our searches down instead of getting us blocked.
//!
//! - Wikimedia's Action API (Commons and Wikidata): logged out, one call at a
//!   time and under 5 a second; logged in, three at a time and 10 a second;
//!   after a call slower than a second, five seconds before that slot's next
//!   (wikitech.wikimedia.org/wiki/Robot_policy).
//! - upload.wikimedia.org: two downloads at a time, 25 Mbps over 10 seconds.
//! - Openverse: 20 a minute and 200 a day anonymous, 100 and 10,000 for a
//!   registered client (its throttle settings), rolling windows as its own.
//!
//! Any source's 429 or 503 pauses it for its Retry-After (or a doubling
//! wait), and a rate-limit header that says nothing is left pauses it until
//! its reset. A call that would wait behind too many others, or past a
//! day's limit, is refused at once: the photo request stays `find`, and the
//! next answer that asks tries again.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::Instant;

#[derive(Clone, Debug)]
pub struct Rules {
    /// Calls at once.
    pub at_once: usize,
    /// Between one call's start and the next.
    pub gap: Duration,
    /// A call slower than `.0` keeps its slot `.1` longer.
    pub slow: Option<(Duration, Duration)>,
    pub per_minute: Option<usize>,
    pub per_day: Option<usize>,
    /// At most these many bytes in any `.1` (downloads).
    pub bytes: Option<(u64, Duration)>,
    /// Calls that may wait; more are refused.
    pub queue: usize,
}

impl Rules {
    /// Wikimedia's Action API, logged out or in.
    pub fn wikimedia(logged_in: bool) -> Rules {
        let slow = Some((Duration::from_secs(1), Duration::from_secs(5)));
        if logged_in {
            Rules { at_once: 3, gap: Duration::from_millis(110), slow, per_minute: None, per_day: None, bytes: None, queue: 300 }
        } else {
            Rules { at_once: 1, gap: Duration::from_millis(250), slow, per_minute: None, per_day: None, bytes: None, queue: 100 }
        }
    }

    /// upload.wikimedia.org.
    pub fn wikimedia_files() -> Rules {
        Rules { at_once: 2, gap: Duration::ZERO, slow: None, per_minute: None, per_day: None, bytes: Some((25_000_000 / 8 * 10, Duration::from_secs(10))), queue: 500 }
    }

    /// Openverse's API, anonymous or with a registered client.
    pub fn openverse(registered: bool) -> Rules {
        let (m, d) = if registered { (100, 10_000) } else { (20, 200) };
        Rules { at_once: 2, gap: Duration::ZERO, slow: None, per_minute: Some(m), per_day: Some(d), bytes: None, queue: 50 }
    }

    /// Anything else we fetch from (Flickr's files, an app's own provider):
    /// a few at a time, its own headers saying when to stop.
    pub fn other() -> Rules {
        Rules { at_once: 4, gap: Duration::ZERO, slow: None, per_minute: None, per_day: None, bytes: None, queue: 200 }
    }
}

struct State {
    /// When each slot is free again; None while a call holds it.
    slots: Vec<Option<Instant>>,
    next: Instant,
    paused: Instant,
    strikes: u32,
    minute: VecDeque<Instant>,
    day: VecDeque<Instant>,
    bytes: VecDeque<(Instant, u64)>,
    waiting: usize,
}

pub struct Gate {
    pub name: String,
    rules: Rules,
    state: Mutex<State>,
    freed: Notify,
}

/// A slot held for one call; dropped, it frees the slot.
pub struct Permit {
    gate: Arc<Gate>,
    slot: usize,
    start: Instant,
    extra: Duration,
}

const DAY: Duration = Duration::from_secs(86_400);
const MINUTE: Duration = Duration::from_secs(60);

impl Gate {
    pub fn new(name: &str, rules: Rules) -> Arc<Gate> {
        let now = Instant::now();
        let state = State { slots: vec![Some(now); rules.at_once.max(1)], next: now, paused: now, strikes: 0, minute: VecDeque::new(), day: VecDeque::new(), bytes: VecDeque::new(), waiting: 0 };
        Arc::new(Gate { name: name.to_string(), rules, state: Mutex::new(state), freed: Notify::new() })
    }

    /// Waits for a slot and for the source's rules to allow a call.
    pub async fn enter(self: &Arc<Gate>) -> Result<Permit, String> {
        {
            let mut s = self.state.lock().unwrap();
            if s.waiting >= self.rules.queue {
                return Err(format!("{}: too busy", self.name));
            }
            s.waiting += 1;
        }
        let r = self.wait().await;
        self.state.lock().unwrap().waiting -= 1;
        r
    }

    async fn wait(self: &Arc<Gate>) -> Result<Permit, String> {
        loop {
            let freed = self.freed.notified();
            match self.step()? {
                Ok(permit) => return Ok(permit),
                Err(Some(until)) => tokio::select! {
                    _ = tokio::time::sleep_until(until) => {}
                    _ = freed => {}
                },
                Err(None) => freed.await,
            }
        }
    }

    /// A permit now, or when to look again (None: when a slot is freed).
    fn step(self: &Arc<Gate>) -> Result<Result<Permit, Option<Instant>>, String> {
        let mut s = self.state.lock().unwrap();
        let now = Instant::now();
        trim(&mut s, now);
        if self.rules.per_day.is_some_and(|d| s.day.len() >= d) {
            return Err(format!("{}: today's limit reached", self.name));
        }
        // The slot free soonest.
        let Some((slot, free)) = s.slots.iter().enumerate().filter_map(|(i, t)| t.map(|t| (i, t))).min_by_key(|(_, t)| *t) else {
            return Ok(Err(None));
        };
        let mut until = free.max(s.next).max(s.paused);
        if let Some(m) = self.rules.per_minute {
            if s.minute.len() >= m {
                until = until.max(s.minute[s.minute.len() - m] + MINUTE);
            }
        }
        if let Some((most, window)) = self.rules.bytes {
            // Oldest first: until enough of them leave the window.
            let recent: Vec<(Instant, u64)> = s.bytes.iter().filter(|b| now.duration_since(b.0) < window).copied().collect();
            let mut sum: u64 = recent.iter().map(|b| b.1).sum();
            for (t, b) in recent {
                if sum < most {
                    break;
                }
                until = until.max(t + window);
                sum -= b;
            }
        }
        if until > now {
            return Ok(Err(Some(until)));
        }
        s.slots[slot] = None;
        s.next = now + self.rules.gap;
        s.minute.push_back(now);
        if self.rules.per_day.is_some() {
            s.day.push_back(now);
        }
        Ok(Ok(Permit { gate: self.clone(), slot, start: now, extra: Duration::ZERO }))
    }

    /// Pauses every call until `until`.
    fn pause(&self, until: Instant) {
        let mut s = self.state.lock().unwrap();
        s.paused = s.paused.max(until);
    }

    /// Calls in the last day, for limits and logs.
    pub fn today(&self) -> usize {
        let mut s = self.state.lock().unwrap();
        trim(&mut s, Instant::now());
        s.day.len()
    }
}

fn trim(s: &mut State, now: Instant) {
    while s.minute.front().is_some_and(|t| now.duration_since(*t) >= MINUTE) {
        s.minute.pop_front();
    }
    while s.day.front().is_some_and(|t| now.duration_since(*t) >= DAY) {
        s.day.pop_front();
    }
    while s.bytes.front().is_some_and(|b| now.duration_since(b.0) >= Duration::from_secs(60)) {
        s.bytes.pop_front();
    }
}

impl Permit {
    /// What the source answered: its status and headers pace what follows.
    pub fn answered(&mut self, status: reqwest::StatusCode, headers: &reqwest::header::HeaderMap) {
        let now = Instant::now();
        let header = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).map(str::trim);
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS || status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            let strikes = {
                let mut s = self.gate.state.lock().unwrap();
                s.strikes = (s.strikes + 1).min(8);
                s.strikes
            };
            let wait = header("retry-after").and_then(|v| v.parse::<u64>().ok()).map(Duration::from_secs).unwrap_or(Duration::from_secs(2u64.pow(strikes)));
            self.gate.pause(now + wait.min(Duration::from_secs(3600)));
            return;
        }
        self.gate.state.lock().unwrap().strikes = 0;
        // Pexels' and Unsplash's own count: nothing left until the reset.
        if header("x-ratelimit-remaining") == Some("0") {
            let reset = header("x-ratelimit-reset").and_then(|v| v.parse::<u64>().ok());
            let wait = match reset {
                // Pexels: when, in seconds since 1970.
                Some(at) if at > 1_000_000_000 => Duration::from_secs(at.saturating_sub(crate::now())),
                _ => Duration::from_secs(3600),
            };
            self.gate.pause(now + wait.min(Duration::from_secs(3600)));
        }
    }

    /// Bytes downloaded under this permit, for a source that limits them.
    pub fn downloaded(&self, n: u64) {
        self.gate.state.lock().unwrap().bytes.push_back((Instant::now(), n));
    }

    /// The call is over; a slow one keeps its slot a while (Wikimedia's rule).
    fn release(&mut self) {
        let now = Instant::now();
        if let Some((slow, wait)) = self.gate.rules.slow {
            if now.duration_since(self.start) > slow {
                self.extra = wait;
            }
        }
        self.gate.state.lock().unwrap().slots[self.slot] = Some(now + self.extra);
        self.gate.freed.notify_waiters();
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn rules(at_once: usize) -> Rules {
        Rules { at_once, gap: Duration::ZERO, slow: None, per_minute: None, per_day: None, bytes: None, queue: 1000 }
    }

    /// `n` calls of `took` each through `gate`, all at once: the most that
    /// ran together, and how long they all took.
    async fn crowd(gate: Arc<Gate>, n: usize, took: Duration) -> (usize, Duration, usize) {
        let now = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let t0 = Instant::now();
        let mut tasks = Vec::new();
        for _ in 0..n {
            let (gate, now, most) = (gate.clone(), now.clone(), most.clone());
            tasks.push(tokio::spawn(async move {
                let Ok(_p) = gate.enter().await else { return false };
                let k = now.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(k, Ordering::SeqCst);
                tokio::time::sleep(took).await;
                now.fetch_sub(1, Ordering::SeqCst);
                true
            }));
        }
        let mut refused = 0;
        for t in tasks {
            if !t.await.unwrap() {
                refused += 1;
            }
        }
        (most.load(Ordering::SeqCst), t0.elapsed(), refused)
    }

    #[tokio::test(start_paused = true)]
    async fn never_more_at_once_than_a_source_allows() {
        for at_once in [1, 2, 3] {
            let (most, took, _) = crowd(Gate::new("t", rules(at_once)), 50, Duration::from_millis(100)).await;
            assert_eq!(most, at_once);
            // 50 calls of 100 ms, `at_once` at a time.
            let want = Duration::from_millis(100 * 50 / at_once as u64);
            assert!(took >= want && took < want + Duration::from_millis(150), "{at_once}: {took:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn wikimedia_logged_out_is_one_at_a_time_under_five_a_second() {
        let (most, took, _) = crowd(Gate::new("wikimedia", Rules::wikimedia(false)), 20, Duration::from_millis(10)).await;
        assert_eq!(most, 1);
        assert!(took >= Duration::from_millis(250 * 19), "20 calls, 250 ms apart: {took:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_call_holds_its_slot_five_seconds() {
        let gate = Gate::new("wikimedia", Rules::wikimedia(false));
        let t0 = Instant::now();
        {
            let _p = gate.enter().await.unwrap();
            tokio::time::sleep(Duration::from_millis(1500)).await;
        }
        let _p = gate.enter().await.unwrap();
        assert!(t0.elapsed() >= Duration::from_millis(6500), "{:?}", t0.elapsed());
    }

    #[tokio::test(start_paused = true)]
    async fn openverse_anonymous_is_twenty_a_minute_and_two_hundred_a_day() {
        let gate = Gate::new("openverse", Rules::openverse(false));
        let t0 = Instant::now();
        for _ in 0..40 {
            drop(gate.enter().await.unwrap());
        }
        assert!(t0.elapsed() >= MINUTE, "the 21st waits for the minute: {:?}", t0.elapsed());
        for _ in 40..200 {
            drop(gate.enter().await.unwrap());
        }
        assert_eq!(gate.today(), 200);
        assert!(gate.enter().await.err().unwrap().contains("today's limit"), "the 201st is refused, not held a day");
    }

    #[tokio::test(start_paused = true)]
    async fn a_crowd_past_the_queue_is_refused_at_once() {
        let mut r = rules(1);
        r.queue = 5;
        let (_, _, refused) = crowd(Gate::new("t", r), 20, Duration::from_millis(100)).await;
        // One runs, five wait, the other fourteen go back at once.
        assert_eq!(refused, 14);
    }

    #[tokio::test(start_paused = true)]
    async fn a_429_pauses_the_source_for_its_retry_after() {
        let gate = Gate::new("t", rules(2));
        let mut h = reqwest::header::HeaderMap::new();
        h.insert("retry-after", "30".parse().unwrap());
        let t0 = Instant::now();
        gate.enter().await.unwrap().answered(reqwest::StatusCode::TOO_MANY_REQUESTS, &h);
        let _p = gate.enter().await.unwrap();
        assert!(t0.elapsed() >= Duration::from_secs(30), "{:?}", t0.elapsed());
    }

    #[tokio::test(start_paused = true)]
    async fn downloads_keep_under_their_bytes_a_window() {
        let gate = Gate::new("files", Rules { bytes: Some((1000, Duration::from_secs(10))), ..rules(2) });
        let t0 = Instant::now();
        for _ in 0..3 {
            let p = gate.enter().await.unwrap();
            p.downloaded(600);
        }
        // 600 + 600 is over 1000: the third waits for the first to leave the window.
        assert!(t0.elapsed() >= Duration::from_secs(10), "{:?}", t0.elapsed());
    }
}
