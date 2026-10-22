//! Where an answer's text comes from: a recorded answer for now, the
//! customer's model through OpenRouter next (roadmap P2).

use crate::replay::Playback;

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

impl Source {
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

    /// What the run's log line calls this source.
    pub fn kind(&self) -> &'static str {
        match self {
            Source::Replay(_) => "replay",
        }
    }
}
