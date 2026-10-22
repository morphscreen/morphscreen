//! Repair (roadmap G4): when an answer ends with errors, the same model, on
//! the customer's key, is shown the answer with its lines numbered and what
//! the core found wrong on which line, and asked for the fixed lines only.
//! Each fix must overlap the lines around one the core flagged and stay short
//! (a table, not the answer), or add to the end, where a closing tag goes; a
//! reply cut off by its token limit is not used; the result is read by the
//! core again and kept only when it has fewer errors than before. One round, within a time limit. On
//! by default (decided 2026-10-23); `repair: false` in the options turns it
//! off, and the fresh try for a blank answer with it.

use crate::model::Call;
use crate::pipeline::{self, Run};
use crate::source::{Source, Usage};
use crate::{Api, Kit};
use axum::http::HeaderMap;
use morphscreen_core::validate::Severity;
use morphscreen_core::Parser;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Instant;

/// How far from a flagged line a fix must reach, on either side, and the most
/// lines one fix may replace (a table or a list, never the whole answer).
const NEAR: usize = 5;
const LONGEST: usize = 30;

/// What it takes to ask the model again.
pub struct Repairer {
    pub api: Arc<Api>,
    pub call: Call,
    pub headers: HeaderMap,
    pub kit: Arc<Kit>,
    pub req: String,
}

/// How a repair went.
pub struct Report {
    pub fixed: Option<Fixed>,
    /// Errors before, and how long the repair took.
    pub errors: usize,
    pub ms: u128,
    pub usage: Option<Usage>,
    /// Who served the repair, through OpenRouter.
    pub provider: Option<String>,
    /// The model's reply as it came, for the bench tool to show; never logged
    /// or sent back by the server.
    pub reply: Option<String>,
    /// Why nothing was kept, when nothing was.
    pub why: &'static str,
}

/// The repaired answer, read by the core.
pub struct Fixed {
    pub text: String,
    pub core: Parser,
    /// The op stream of the repaired answer, whole.
    pub ops: String,
    /// The line ranges the model replaced, in the answer as it was.
    pub lines: Vec<(usize, usize)>,
}

impl Report {
    /// For the response: what was repaired, or why not (never the text itself).
    pub fn json(&self) -> Value {
        let mut v = json!({ "repaired": self.fixed.is_some(), "errors_before": self.errors, "ms": self.ms });
        if let Some(f) = &self.fixed {
            v["lines"] = json!(f.lines.iter().map(|(a, b)| if a == b { json!(a) } else { json!([a, b]) }).collect::<Vec<_>>());
        } else {
            v["why"] = json!(self.why);
        }
        if let Some(u) = &self.usage {
            v["usage"] = json!({ "prompt_tokens": u.prompt, "completion_tokens": u.completion, "cost": u.cost });
        }
        if let Some(p) = &self.provider {
            v["provider"] = json!(p);
        }
        v
    }
}

/// The errors the core found, by line.
pub fn errors(core: &Parser) -> Vec<(usize, &'static str, String)> {
    core.diags.iter().filter(|d| d.severity == Severity::Error).map(|d| (d.line, d.cls, d.detail.clone())).collect()
}

/// A problem in plain words, from the core's class and detail.
fn explain(cls: &str, detail: &str) -> String {
    let split = |d: &str| d.split_once('.').map(|(c, a)| (c.to_string(), a.to_string()));
    match cls {
        "signature-mismatch" if !detail.contains(' ') => match split(detail) {
            Some((c, a)) => format!("{c} has no attribute `{a}`"),
            None => detail.to_string(),
        },
        "enum-mismatch" => match detail.split_once('=').and_then(|(ca, v)| split(ca).map(|(c, a)| (c, a, v.to_string()))) {
            Some((c, a, v)) => format!("`{v}` is not one of {c}'s values for `{a}`"),
            None => detail.to_string(),
        },
        "required-field" if !detail.contains(' ') => match split(detail) {
            Some((c, a)) => format!("{c} needs `{a}`"),
            None => detail.to_string(),
        },
        "hallucinated-component" => format!("there is no component named {detail}"),
        _ => detail.to_string(),
    }
}

/// What the model is asked, after our system prompt.
pub fn ask(text: &str, errors: &[(usize, &'static str, String)]) -> String {
    let mut s = String::from("The answer below breaks some of the format's rules. Fix only what is listed, keeping everything else as it is.\n\nProblems:\n");
    for (line, cls, detail) in errors {
        s.push_str(&format!("- line {line}: {}\n", explain(cls, detail)));
    }
    s.push_str("\nThe answer, its lines numbered:\n");
    let lines: Vec<&str> = text.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        s.push_str(&format!("{}| {l}\n", i + 1));
    }
    s.push_str(&format!(
        "\nReply with only the fixed lines, each group headed by the line numbers it replaces, without the numbers in front of the lines:\n@@ 4\nthe new line 4\n@@ 7-8\nthe new lines 7 and 8\nTo add lines after the last, head them @@ {}. Write nothing else.\n",
        lines.len() + 1
    ));
    s
}

/// The model's fixes, as (first line, last line, new lines); None when the
/// reply isn't in that form or a fix strays from the flagged lines.
pub fn read(reply: &str, total: usize, flagged: &[usize]) -> Option<Vec<(usize, usize, Vec<String>)>> {
    let mut fixes: Vec<(usize, usize, Vec<String>)> = Vec::new();
    for line in reply.lines() {
        let t = line.trim_end();
        if t.starts_with("```") {
            continue;
        }
        if let Some(head) = t.strip_prefix("@@ ") {
            let head = head.trim().trim_end_matches("@@").trim();
            let (a, b) = match head.split_once('-') {
                Some((a, b)) => (a.trim().parse().ok()?, b.trim().parse().ok()?),
                None => {
                    let n: usize = head.parse().ok()?;
                    (n, n)
                }
            };
            // A range in the answer, or one line past its end (an addition there).
            let at_end = a == total + 1 && b == a;
            if a == 0 || b < a || (b > total && !at_end) {
                return None;
            }
            if !at_end && (b - a + 1 > LONGEST || !flagged.iter().any(|&f| a <= f + NEAR && b + NEAR >= f)) {
                return None;
            }
            fixes.push((a, b, Vec::new()));
        } else if let Some(f) = fixes.last_mut() {
            f.2.push(line.to_string());
        } else if !t.is_empty() {
            return None;
        }
    }
    fixes.sort_by_key(|f| f.0);
    if fixes.is_empty() || fixes.windows(2).any(|w| w[1].0 <= w[0].1) {
        return None;
    }
    Some(fixes)
}

/// The answer with the fixes in place.
pub fn apply(text: &str, fixes: &[(usize, usize, Vec<String>)]) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 1;
    for (a, b, new) in fixes {
        while i < *a && i <= lines.len() {
            out.push(lines[i - 1].to_string());
            i += 1;
        }
        out.extend(new.iter().cloned());
        i = b + 1;
    }
    while i <= lines.len() {
        out.push(lines[i - 1].to_string());
        i += 1;
    }
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

impl Repairer {
    /// Asks the model to fix what the core flagged; None when nothing was flagged.
    pub async fn run(&self, text: &str, core: &Parser) -> Option<Report> {
        let errors = errors(core);
        if errors.is_empty() || !core.had_text {
            return None;
        }
        let t0 = Instant::now();
        let mut report = Report { fixed: None, errors: errors.len(), ms: 0, usage: None, provider: None, reply: None, why: "" };
        let done = |mut r: Report, why: &'static str| {
            r.why = why;
            r.ms = t0.elapsed().as_millis();
            Some(r)
        };
        // The app's routing and reasoning settings; the rest is ours: a short, steady reply.
        let mut params = serde_json::Map::new();
        for k in ["models", "provider", "reasoning"] {
            if let Some(v) = self.call.params.get(k) {
                params.insert(k.to_string(), v.clone());
            }
        }
        params.insert("temperature".into(), json!(0));
        params.insert("max_tokens".into(), json!(4000));
        // A few lines to fix: nothing to think about, unless the app asked
        // for reasoning. A model left to think spent its whole allowance on
        // it and wrote no fix (DeepSeek V4 Flash, 2026-10-23). Only through
        // OpenRouter, which adapts it per model; other servers turn the field
        // down for a model that doesn't reason.
        if self.api.openrouter.as_ref().is_some_and(|o| o.openrouter_fields) {
            params.entry("reasoning").or_insert(json!({ "effort": "none" }));
        }
        let call = Call {
            model: self.call.model.clone(),
            messages: vec![json!({ "role": "system", "content": self.kit.prompt }), json!({ "role": "user", "content": ask(text, &errors) })],
            params,
            blank_retry: false,
        };
        let run = Run { req: self.req.clone(), endpoint: "repair", model: call.model.clone(), log: self.api.log };
        // The limit holds from the moment the model is asked: a server slow to
        // start answering counts against it as much as a slow answer.
        let work = async {
            let source = Source::open(&self.api, &call, &self.headers).await.map_err(|_| "the model couldn't be reached")?;
            let mut scratch = Parser::shared(self.kit.cat.clone());
            Ok::<_, &'static str>(pipeline::collect(&run, &mut scratch, source, None).await)
        };
        // Boxed: a whole answer's run may call this, and this calls a run.
        let whole = match tokio::time::timeout(self.api.repair_limit, Box::pin(work)).await {
            Ok(Ok(w)) => w,
            Ok(Err(why)) => return done(report, why),
            Err(_) => return done(report, "the model took too long"),
        };
        report.usage = whole.end.usage.clone();
        report.provider = whole.upstream.as_ref().and_then(|u| u.provider.clone());
        report.reply = Some(whole.text.clone());
        if whole.failed.is_some() {
            return done(report, "the model failed");
        }
        // Its last fix may be cut through a line: none of it is used.
        if whole.end.truncated {
            return done(report, "the model ran out of room before the fix was written");
        }
        let flagged: Vec<usize> = errors.iter().map(|e| e.0).collect();
        let total = text.lines().count();
        let Some(fixes) = read(&whole.text, total, &flagged) else { return done(report, "the reply wasn't a set of fixed lines near the problems") };
        let new = apply(text, &fixes);
        let mut after = Parser::shared(self.kit.cat.clone());
        after.push(&new);
        after.finish(false);
        if crate::repair::errors(&after).len() >= report.errors || !after.had_text {
            return done(report, "the fix wasn't better");
        }
        let ops = after.take_ops();
        report.fixed = Some(Fixed { text: new, core: after, ops, lines: fixes.iter().map(|f| (f.0, f.1)).collect() });
        done(report, "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = "<Card title=\"Invoice\">\n<Stat label=\"Due\" value=\"$4,750\" />\n<Button style=\"wide\">Pay</Button>\n</Card>\n";

    #[test]
    fn the_problems_are_said_in_plain_words_with_numbered_lines() {
        let a = ask(ANSWER, &[(3, "signature-mismatch", "Button.style".into()), (2, "enum-mismatch", "Badge.tone=current".into())]);
        assert!(a.contains("- line 3: Button has no attribute `style`"), "{a}");
        assert!(a.contains("- line 2: `current` is not one of Badge's values for `tone`"), "{a}");
        assert!(a.contains("3| <Button style=\"wide\">Pay</Button>\n"), "{a}");
        assert!(a.contains("head them @@ 5."), "{a}");
    }

    #[test]
    fn fixed_lines_go_in_their_place() {
        let fixes = read("```\n@@ 3\n<Button>Pay</Button>\n```", 4, &[3]).unwrap();
        assert_eq!(apply(ANSWER, &fixes), ANSWER.replace(" style=\"wide\"", ""));
        let more = read("@@ 2-3\n<Stat label=\"Due\" value=\"$4,750\" />\n\n<Button>Pay</Button>\n@@ 5\n<Callout>Paid</Callout>", 4, &[3]).unwrap();
        assert_eq!(apply(ANSWER, &more), "<Card title=\"Invoice\">\n<Stat label=\"Due\" value=\"$4,750\" />\n\n<Button>Pay</Button>\n</Card>\n<Callout>Paid</Callout>\n");
    }

    #[test]
    fn a_reply_that_strays_or_rewrites_everything_is_turned_down() {
        assert!(read("Here is the fix: <Button>Pay</Button>", 4, &[3]).is_none(), "prose");
        assert!(read("@@ 3\nx\n@@ 3\ny", 4, &[3]).is_none(), "overlapping");
        assert!(read("@@ 9\nx", 4, &[3]).is_none(), "past the end");
        assert!(read("@@ 1-8\nx", 40, &[3]).is_some(), "a range around the flagged line");
        assert!(read("@@ 74-81\nx", 200, &[74]).is_some(), "a chart and its table, from the flagged opening line");
        assert!(read("@@ 1-40\nx", 40, &[3]).is_none(), "the whole answer rewritten");
        assert!(read("@@ 20\nx", 40, &[3]).is_none(), "far from anything flagged");
    }
}
