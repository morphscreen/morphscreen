//! Where an answer's text comes from: a recorded answer for now, the
//! customer's model through OpenRouter next (roadmap P2).

use crate::model::Call;
use crate::replay::Playback;
use crate::{quote, Api, Failure};
use axum::http::StatusCode;

pub enum Source {
    Replay(Playback),
}

/// The next thing a source has to say.
pub enum Piece {
    Text(String),
    /// The model stopped; `truncated` when it ran out of room, not when it was done.
    End { truncated: bool },
    /// The model failed; `message` is for a person to read.
    Failed { message: String, code: &'static str },
}

/// Tokens the model read and wrote, as the provider counted them.
#[derive(Clone, Copy)]
pub struct Usage {
    pub prompt: u64,
    pub completion: u64,
}

impl Source {
    /// The model a call asks for.
    pub fn open(api: &Api, call: &Call) -> Result<Source, Failure> {
        if let (Some(name), Some(replay)) = (call.model.strip_prefix("replay/"), &api.replay) {
            if let Some(p) = replay.play(name) {
                return Ok(Source::Replay(p));
            }
        }
        Err(Failure::new(StatusCode::NOT_FOUND, "model_not_found", format!("no model named {}", quote(&call.model))))
    }

    /// Waits for the next piece. Dropping the future part way loses nothing,
    /// so a caller can race it against a timer.
    pub async fn next(&mut self) -> Piece {
        match self {
            Source::Replay(p) => match p.next().await {
                Some(t) => Piece::Text(t),
                None => Piece::End { truncated: p.truncated },
            },
        }
    }

    /// Known once the source has ended.
    pub fn usage(&self) -> Option<Usage> {
        match self {
            Source::Replay(p) => p.usage(),
        }
    }

    /// What a run's log line calls this source.
    pub fn kind(&self) -> &'static str {
        match self {
            Source::Replay(_) => "replay",
        }
    }
}
