//! Recorded answers as a model: for tests, demos and load tests that should
//! not spend on a real one. A folder is a benchmark run (bench/raw/*): one
//! `ours__<brief>__r<n>.txt` per answer in our format, and `meta.jsonl` with
//! how long each took to write, whether it was cut off and its packs. An
//! answer is named `<folder>/<brief>__r<n>` and asked for as the model
//! `replay/<folder>/<brief>__r<n>`.

use crate::source::Usage;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

/// Bytes per piece: about four tokens, the way a model's stream arrives.
pub const PIECE: usize = 16;

/// How fast a recording plays.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pace {
    /// As it was written: the model's tokens came at a steady rate, the
    /// hidden reasoning first, so the text starts after that pause and then
    /// streams at the recorded rate.
    Recorded,
    /// All at once, piece after piece (tests, overhead measurements).
    None,
}

pub struct Recording {
    pub text: Arc<str>,
    /// How long the model took to write it, and how many tokens it wrote
    /// (its reasoning included).
    pub ms: u64,
    pub tokens: u64,
    /// How many tokens its prompt was.
    pub prompt_tokens: u64,
    pub truncated: bool,
    /// The packs its prompt had.
    pub packs: Vec<String>,
}

pub struct Replay {
    answers: BTreeMap<String, Recording>,
    pub pace: Pace,
}

impl Replay {
    pub fn new(pace: Pace) -> Replay {
        Replay { answers: BTreeMap::new(), pace }
    }

    pub fn add(&mut self, name: &str, r: Recording) {
        self.answers.insert(name.to_string(), r);
    }

    /// Every answer of ours in each folder.
    pub fn load<P: AsRef<Path>>(dirs: &[P], pace: Pace) -> std::io::Result<Replay> {
        let mut replay = Replay::new(pace);
        for dir in dirs {
            let dir = dir.as_ref();
            let folder = dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            let mut meta: BTreeMap<String, serde_json::Value> = BTreeMap::new();
            if let Ok(lines) = std::fs::read_to_string(dir.join("meta.jsonl")) {
                for l in lines.lines() {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(l) {
                        if let Some(id) = v.get("id").and_then(|i| i.as_str()) {
                            meta.insert(id.to_string(), v);
                        }
                    }
                }
            }
            for e in std::fs::read_dir(dir)? {
                let path = e?.path();
                let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                let Some(id) = file.strip_suffix(".txt") else { continue };
                let Some(brief) = id.strip_prefix("ours__") else { continue };
                let m = meta.get(id);
                let text: Arc<str> = std::fs::read_to_string(&path)?.into();
                replay.add(
                    &format!("{folder}/{brief}"),
                    Recording {
                        text,
                        ms: m.and_then(|m| m.get("ms")).and_then(|v| v.as_u64()).unwrap_or(0),
                        tokens: m.and_then(|m| m.get("outputTokens")).and_then(|v| v.as_u64()).unwrap_or(0),
                        prompt_tokens: m.and_then(|m| m.get("promptTokens")).and_then(|v| v.as_u64()).unwrap_or(0),
                        truncated: m.and_then(|m| m.get("truncated")).and_then(|v| v.as_bool()).unwrap_or(false),
                        packs: m.and_then(|m| m.get("packs")).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|p| p.as_str().map(String::from)).collect()).unwrap_or_default(),
                    },
                );
            }
        }
        Ok(replay)
    }

    pub fn len(&self) -> usize {
        self.answers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.answers.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Recording)> {
        self.answers.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub fn get(&self, name: &str) -> Option<&Recording> {
        self.answers.get(name)
    }

    /// The answer as a stream of pieces.
    pub fn play(&self, name: &str) -> Option<Playback> {
        let r = self.answers.get(name)?;
        let pieces = r.text.len().div_ceil(PIECE).max(1) as f64;
        // About four bytes to a token; without a recorded time, 50 tokens a second.
        let shown = (r.text.len() as f64 / 4.0).max(1.0);
        let (ms, tokens) = if r.ms > 0 && r.tokens > 0 { (r.ms as f64, (r.tokens as f64).max(shown)) } else { (shown * 20.0, shown) };
        let streaming = ms * shown / tokens;
        let (first, gap) = match self.pace {
            Pace::Recorded => (Duration::from_secs_f64((ms - streaming) / 1000.0), Duration::from_secs_f64(streaming / pieces / 1000.0)),
            Pace::None => (Duration::ZERO, Duration::ZERO),
        };
        let usage = Usage { prompt: r.prompt_tokens, completion: r.tokens, cost: None, raw: None };
        Some(Playback { text: r.text.clone(), at: 0, first, gap, due: None, truncated: r.truncated, usage })
    }
}

pub struct Playback {
    text: Arc<str>,
    at: usize,
    /// The wait before the first piece (the reasoning), and between pieces.
    first: Duration,
    gap: Duration,
    /// When the next piece is due, once something has waited for it.
    due: Option<Instant>,
    pub truncated: bool,
    usage: Usage,
}

impl Playback {
    /// The recording's tokens, once it has played to the end.
    pub fn usage(&self) -> Option<Usage> {
        (self.at >= self.text.len()).then(|| self.usage.clone())
    }

    /// The next piece, when it is due; None at the end. The time it is due
    /// is kept, so a call dropped part way (a keep-alive won the race) loses
    /// nothing and the next call waits only for what is left.
    pub async fn next(&mut self) -> Option<String> {
        if self.at >= self.text.len() {
            return None;
        }
        let wait = if self.at == 0 { self.first } else { self.gap };
        let due = *self.due.get_or_insert_with(|| Instant::now() + wait);
        // The timer ticks once a millisecond: a piece already due goes at once.
        if Instant::now() < due {
            tokio::time::sleep_until(due).await;
        }
        self.due = None;
        let mut cut = (self.at + PIECE).min(self.text.len());
        while !self.text.is_char_boundary(cut) {
            cut += 1;
        }
        let piece = self.text[self.at..cut].to_string();
        self.at = cut;
        Some(piece)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str, ms: u64, tokens: u64, pace: Pace) -> Playback {
        let mut r = Replay::new(pace);
        r.add("a", Recording { text: text.into(), ms, tokens, prompt_tokens: 0, truncated: false, packs: Vec::new() });
        r.play("a").unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn a_recording_plays_its_reasoning_pause_then_streams_at_its_rate() {
        // 400 bytes shown (about 100 tokens) of 1,000 written in 10 s: 9 s of
        // reasoning, then the text over the last second.
        let text = "x".repeat(400);
        let mut p = one(&text, 10_000, 1_000, Pace::Recorded);
        let t0 = Instant::now();
        let (mut first, mut got) = (None, String::new());
        while let Some(piece) = p.next().await {
            first.get_or_insert(t0.elapsed());
            got.push_str(&piece);
        }
        assert_eq!(got, text);
        assert_eq!(first.unwrap().as_millis(), 9_000);
        assert_eq!(t0.elapsed().as_millis(), 10_000 - 40);
    }

    #[tokio::test(start_paused = true)]
    async fn a_wait_cut_short_by_a_keepalive_resumes_where_it_was() {
        // A 50 s pause raced against a 15 s keep-alive, the way a run reads its
        // source: the piece still comes at 50 s, after three keep-alives.
        let mut p = one("hello", 50_000, 1_000, Pace::Recorded);
        let t0 = Instant::now();
        let mut pings = 0;
        let piece = loop {
            tokio::select! {
                piece = p.next() => break piece,
                _ = tokio::time::sleep(Duration::from_secs(15)) => pings += 1,
            }
        };
        assert_eq!(piece.as_deref(), Some("hello"));
        assert_eq!(pings, 3);
        assert_eq!(t0.elapsed().as_secs(), 49);
    }

    #[tokio::test]
    async fn pieces_never_split_a_character() {
        let text = "Caf\u{e9} na\u{ef}ve \u{1f600} r\u{e9}sum\u{e9} ".repeat(20);
        let mut p = one(&text, 0, 0, Pace::None);
        let mut got = String::new();
        while let Some(piece) = p.next().await {
            assert!(piece.len() >= PIECE || got.len() + piece.len() == text.len());
            got.push_str(&piece);
        }
        assert_eq!(got, text);
    }
}
