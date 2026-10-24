//! Where an answer's text comes from: the customer's model through
//! OpenRouter on the customer's key, or a recorded answer (`replay/...`, when
//! the server was started with recordings).

use crate::included::Payer;
use crate::model::Call;
use crate::openrouter;
use crate::replay::Playback;
use crate::{quote, Api, Failure};
use axum::http::StatusCode;
use serde_json::Value;

pub enum Source {
    Replay(Playback),
    OpenRouter(openrouter::Stream),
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
}

impl Source {
    /// The model a call asks for, on the key `payer` names (the customer's,
    /// or ours for the included model: included.rs).
    pub async fn open(api: &Api, call: &Call, headers: &axum::http::HeaderMap, payer: &Payer) -> Result<Source, Failure> {
        let missing = || Failure::new(StatusCode::NOT_FOUND, "model_not_found", format!("no model named {}", quote(&call.model)));
        if let Some(name) = call.model.strip_prefix("replay/") {
            return api.replay.as_ref().and_then(|r| r.play(name)).map(Source::Replay).ok_or_else(missing);
        }
        let Some(or) = &api.openrouter else { return Err(missing()) };
        if matches!(payer, Payer::Nobody) {
            return Err(Failure::new(StatusCode::UNAUTHORIZED, "openrouter_key_required", "send your OpenRouter key as the Authorization header: Bearer sk-or-..."));
        }
        Ok(Source::OpenRouter(or.open(call, payer.key(), headers).await?))
    }

    /// Waits for the next piece. Dropping the future part way loses nothing,
    /// so a caller can race it against a timer.
    pub async fn next(&mut self) -> Piece {
        match self {
            Source::Replay(p) => match p.next().await {
                Some(t) => Piece::Text(t),
                None => Piece::End { truncated: p.truncated },
            },
            Source::OpenRouter(s) => s.next().await,
        }
    }

    /// What OpenRouter has said about the run so far; nothing for a recording.
    pub fn upstream(&self) -> Option<&Upstream> {
        match self {
            Source::Replay(_) => None,
            Source::OpenRouter(s) => Some(&s.up),
        }
    }

    /// Known once the source has ended.
    pub fn usage(&self) -> Option<Usage> {
        match self {
            Source::Replay(p) => p.usage(),
            Source::OpenRouter(s) => s.usage(),
        }
    }

    /// What a run's log line calls this source.
    pub fn kind(&self) -> &'static str {
        match self {
            Source::Replay(_) => "replay",
            Source::OpenRouter(_) => "openrouter",
        }
    }
}
