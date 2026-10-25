//! Where an answer's text comes from: the customer's model through
//! OpenRouter on the customer's key, or a recorded answer (`replay/...`, when
//! the server was started with recordings).
//!
//! A model streams a few tokens at a time. Each piece costs the same however
//! small: the core reads it, it's encoded, written to the socket, and Caddy
//! and the kernel pass it on. So after the first piece, which goes at once,
//! text that comes within [`BATCH`] of the last batch goes on as one piece:
//! far fewer of them, and nothing a reader can see (roadmap G8).

use crate::included::Payer;
use crate::model::Call;
use crate::openrouter;
use crate::replay::Playback;
use crate::{quote, Api, Failure};
use axum::http::StatusCode;
use serde_json::Value;
use std::time::Duration;
use tokio::time::Instant;

/// How long text is gathered before it goes on, after the first piece.
pub const BATCH: Duration = Duration::from_millis(50);
/// Gathered text goes on at this size whatever the time.
const MOST: usize = 8 << 10;

enum Feed {
    Replay(Playback),
    OpenRouter(openrouter::Stream),
}

pub struct Source {
    feed: Feed,
    /// Text gathered for the next piece, and when it goes.
    held: String,
    due: Option<Instant>,
    /// What came after the gathered text (reasoning, the end), next in line.
    after: Option<Piece>,
    started: bool,
    batch: Duration,
}

/// The next thing a source has to say.
pub enum Piece {
    Text(String),
    /// The model's reasoning, for apps that show it; not part of the answer.
    Reasoning(String),
    /// The model stopped; `truncated` when it ran out of room, not when it was done.
    End { truncated: bool },
    /// The model failed; `message` is for a person to read.
    Failed { message: String, code: &'static str },
}

/// Tokens the model read and wrote, and what OpenRouter charged the
/// customer's account for them, as the provider counted them.
#[derive(Clone)]
pub struct Usage {
    pub prompt: u64,
    pub completion: u64,
    pub cost: Option<f64>,
    /// OpenRouter's own usage object, every field of it, to pass on as it came.
    pub raw: Option<Value>,
}

/// What OpenRouter says about the run as it goes: its generation id (apps
/// look the generation up by it), the model that answered (a fallback, it
/// may be) and the provider that served it.
#[derive(Clone, Default)]
pub struct Upstream {
    pub id: Option<String>,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub fingerprint: Option<String>,
    /// How many times the model was started again before this answer came.
    pub retries: u32,
    /// Whether this answer is the fresh try after a blank one.
    pub fresh: bool,
    /// How many of the call's routes couldn't serve it before this one did.
    pub fell_back: u32,
}

impl Source {
    /// The model a call asks for, on the key `payer` names (the customer's,
    /// or ours for the included model: included.rs).
    pub async fn open(api: &Api, call: &Call, headers: &axum::http::HeaderMap, payer: &Payer) -> Result<Source, Failure> {
        let missing = || Failure::new(StatusCode::NOT_FOUND, "model_not_found", format!("no model named {}", quote(&call.model)));
        if let Some(name) = call.model.strip_prefix("replay/") {
            return api.replay.as_ref().and_then(|r| r.play(name)).map(|p| Source::new(Feed::Replay(p)).batched(api.batch)).ok_or_else(missing);
        }
        let Some(or) = &api.openrouter else { return Err(missing()) };
        if matches!(payer, Payer::Nobody) {
            return Err(Failure::new(StatusCode::UNAUTHORIZED, "openrouter_key_required", "send your OpenRouter key as the Authorization header: Bearer sk-or-..."));
        }
        Ok(Source::new(Feed::OpenRouter(or.open(call, payer.key(), headers).await?)).batched(api.batch))
    }

    fn new(feed: Feed) -> Source {
        Source { feed, held: String::new(), due: None, after: None, started: false, batch: BATCH }
    }

    /// Text gathered over `batch` instead of [`BATCH`]; zero sends each piece as it comes.
    fn batched(mut self, batch: Duration) -> Source {
        self.batch = batch;
        self
    }

    /// The model's own next piece.
    async fn raw(&mut self) -> Piece {
        match &mut self.feed {
            Feed::Replay(p) => match p.next().await {
                Some(t) => Piece::Text(t),
                None => Piece::End { truncated: p.truncated },
            },
            Feed::OpenRouter(s) => s.next().await,
        }
    }

    /// Waits for the next piece: the first as it comes, then the text of each
    /// [`BATCH`] together. Dropping the future part way loses nothing (what's
    /// gathered stays here), so a caller can race it against a timer.
    pub async fn next(&mut self) -> Piece {
        loop {
            if self.held.is_empty() {
                if let Some(p) = self.after.take() {
                    return p;
                }
            }
            let Some(due) = self.due else {
                match self.raw().await {
                    Piece::Text(t) if self.started && !self.batch.is_zero() => {
                        self.held = t;
                        self.due = Some(Instant::now() + self.batch);
                    }
                    Piece::Text(t) => {
                        self.started = true;
                        return Piece::Text(t);
                    }
                    other => return other,
                }
                continue;
            };
            if self.after.is_some() || self.held.len() >= MOST || Instant::now() >= due {
                self.due = None;
                return Piece::Text(std::mem::take(&mut self.held));
            }
            tokio::select! {
                p = self.raw() => match p {
                    Piece::Text(t) => self.held.push_str(&t),
                    other => self.after = Some(other),
                },
                _ = tokio::time::sleep_until(due) => {}
            }
        }
    }

    /// What OpenRouter has said about the run so far; nothing for a recording.
    pub fn upstream(&self) -> Option<&Upstream> {
        match &self.feed {
            Feed::Replay(_) => None,
            Feed::OpenRouter(s) => Some(&s.up),
        }
    }

    /// Known once the source has ended.
    pub fn usage(&self) -> Option<Usage> {
        match &self.feed {
            Feed::Replay(p) => p.usage(),
            Feed::OpenRouter(s) => s.usage(),
        }
    }

    /// What a run's log line calls this source.
    pub fn kind(&self) -> &'static str {
        match &self.feed {
            Feed::Replay(_) => "replay",
            Feed::OpenRouter(_) => "openrouter",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::{Pace, Recording, Replay};

    /// A recording of `n` 16-byte pieces, one every 20 ms after the first.
    fn source(n: usize, batch: Duration) -> (Source, String) {
        let text: String = (0..n).map(|i| format!("{:>15}\n", i)).collect();
        let mut r = Replay::new(Pace::Recorded);
        // Its tokens as long as its text, so it streams for all of `ms`, a gap a piece.
        r.add("t/a", Recording { text: text.as_str().into(), ms: 20 * n as u64, tokens: (text.len() / 4) as u64, prompt_tokens: 0, truncated: false, packs: Vec::new() });
        (Source::new(Feed::Replay(r.play("t/a").unwrap())).batched(batch), text)
    }

    async fn all(s: &mut Source) -> Vec<(String, Duration)> {
        let t0 = Instant::now();
        let mut out = Vec::new();
        loop {
            match s.next().await {
                Piece::Text(t) => out.push((t, t0.elapsed())),
                Piece::End { .. } => return out,
                _ => {}
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_piece_goes_at_once_and_the_rest_in_batches() {
        let (mut s, text) = source(50, BATCH);
        let got = all(&mut s).await;
        assert_eq!(got.iter().map(|g| g.0.as_str()).collect::<String>(), text, "nothing lost, nothing moved");
        assert_eq!(got[0].0.len(), 16, "the first piece alone");
        assert!(got[0].1 <= Duration::from_millis(25), "and at once: {:?}", got[0].1);
        // 49 pieces 20 ms apart in 50 ms batches: two or three a batch.
        assert!((15..=26).contains(&got.len()), "{} pieces", got.len());
        assert!(got.iter().skip(1).all(|g| g.0.len() <= 3 * 16), "{:?}", got.iter().map(|g| g.0.len()).collect::<Vec<_>>());
    }

    #[tokio::test(start_paused = true)]
    async fn with_no_batch_each_piece_goes_as_it_comes() {
        let (mut s, text) = source(10, Duration::ZERO);
        let got = all(&mut s).await;
        assert_eq!(got.len(), 10);
        assert_eq!(got.iter().map(|g| g.0.as_str()).collect::<String>(), text);
    }

    #[tokio::test(start_paused = true)]
    async fn a_wait_dropped_part_way_loses_nothing() {
        let (mut s, text) = source(40, BATCH);
        let mut got = String::new();
        loop {
            // A keep-alive timer that wins most races, as the pipeline's does.
            tokio::select! {
                p = s.next() => match p {
                    Piece::Text(t) => got.push_str(&t),
                    Piece::End { .. } => break,
                    _ => {}
                },
                _ = tokio::time::sleep(Duration::from_millis(7)) => {}
            }
        }
        assert_eq!(got, text);
    }
}
