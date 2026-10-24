//! Repair (roadmap G4): when an answer ends with errors, the same model, on
//! the customer's key, is shown the answer with its lines numbered and each
//! problem in plain words (which component, which lines, what to do), and
//! asked for the fixed lines only.
//!
//! A fix must lie inside the lines of a flagged component (from where it opens
//! to the end of the answer, for one never closed), the lines around a flagged
//! line, or the stretch broken nesting spans, and replace at most 60 lines,
//! so the model mends what is broken and rewrites nothing else; adding lines
//! at the end, where a closing tag goes, is allowed too. A
//! reply cut off by its token limit is not used. What comes back is read by
//! the core again and kept only when it has fewer errors.
//!
//! Broken nesting is mended first, with no model. Written out the way the
//! core already read it (a closing tag added at the end for what was never
//! closed, one put in place where a parent's closing tag closed a child too,
//! a stray one deleted), kept only when the core reads it as the same tree;
//! or, where that reading was wrong (each <Tab> closed with </Tabs>), by
//! trying those edits and swapping a parent's closing tag for the child's,
//! one at a time, keeping each that leaves fewer problems. Then the model,
//! for the rest. Problems are the core's errors and the tags it couldn't
//! read; which answer is valid is the core's word alone.
//!
//! Reasoning is always off for a repair, whatever the app set for its
//! answers (decided 2026-10-23): a fix is a few lines, and a model left to
//! think spent its whole allowance before writing one.
//!
//! Up to five rounds, each on the best version so far; a round that didn't
//! help is shown what it sent and why it wasn't used, and the next one is
//! asked a little less steadily (temperature 0.5, not 0), so it tries
//! something else rather than the same reply again. All of it within the
//! time limit (30 s). On by default (decided 2026-10-23); `repair: false` in
//! the options turns it off, and the fresh try for a blank answer with it.

use crate::model::Call;
use crate::pipeline::{self, Run};
use crate::source::{Source, Usage};
use crate::{Api, Kit};
use axum::http::HeaderMap;
use morphscreen_core::validate::Severity;
use morphscreen_core::Parser;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::time::Instant;

/// How far around a flagged line a fix may reach, and the most lines one fix
/// may replace (nesting broken through a short answer, a table; a long answer
/// is never rewritten whole).
const NEAR: usize = 5;
const LONGEST: usize = 60;
/// Rounds at most: a round mends what the one before left. Five fit in the
/// time limit on a fast model (three took 7 to 18 s, 2026-10-23).
const ROUNDS: usize = 5;

/// What it takes to ask the model again.
pub struct Repairer {
    pub api: Arc<Api>,
    pub call: Call,
    pub headers: HeaderMap,
    /// The key the answer ran on, which its repair runs on too.
    pub payer: crate::included::Payer,
    pub kit: Arc<Kit>,
    pub req: String,
}

/// How a repair went.
pub struct Report {
    pub fixed: Option<Fixed>,
    /// Errors before.
    pub errors: usize,
    pub ms: u128,
    pub rounds: usize,
    /// Whether broken nesting was written out as the core read it.
    pub nesting: bool,
    /// All rounds' tokens and cost together.
    pub usage: Option<Usage>,
    /// Who served the repair, through OpenRouter.
    pub provider: Option<String>,
    /// The model's last reply as it came, for the bench tool to show; never
    /// logged or sent back by the server.
    pub reply: Option<String>,
    /// Why nothing (or nothing more) was kept.
    pub why: &'static str,
}

/// The repaired answer, read by the core.
pub struct Fixed {
    pub text: String,
    pub core: Parser,
    /// The op stream of the repaired answer, whole.
    pub ops: String,
    /// The line ranges the first round replaced, in the answer as it was.
    pub lines: Vec<(usize, usize)>,
}

impl Report {
    /// For the response: what was repaired, or why not (never the text itself).
    pub fn json(&self) -> Value {
        let mut v = json!({ "repaired": self.fixed.is_some(), "errors_before": self.errors, "rounds": self.rounds, "nesting": self.nesting, "ms": self.ms });
        match &self.fixed {
            Some(f) => {
                v["lines"] = json!(f.lines.iter().map(|(a, b)| if a == b { json!(a) } else { json!([a, b]) }).collect::<Vec<_>>());
                let left = errors(&f.core).len();
                if left > 0 {
                    v["errors_left"] = json!(left);
                    v["why"] = json!(self.why);
                }
            }
            None => v["why"] = json!(self.why),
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

/// A problem, where it is and what to do about it.
pub struct Problem {
    pub line: usize,
    /// The component that starts on the line, as written, and its last line.
    pub component: Option<(String, usize)>,
    pub advice: String,
}

/// Where the component written as `name` that opens on `line` closes: its
/// matching closing tag, or the line itself when it closes there.
fn closing(lines: &[&str], line: usize, name: &str) -> usize {
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    let mut depth = 0i32;
    for (i, l) in lines.iter().enumerate().skip(line.saturating_sub(1)) {
        let opens = l.matches(&open).filter(|_| true).count() as i32 - l.matches(&format!("{open}/")).count() as i32;
        let self_closed = l.contains(&open) && l.trim_end().ends_with("/>");
        depth += opens - if self_closed { 1 } else { 0 };
        depth -= l.matches(&close).count() as i32;
        if depth <= 0 {
            return i + 1;
        }
    }
    line
}

/// What to do about each kind of problem, in plain words.
fn advice(cls: &str, detail: &str) -> String {
    let split = |d: &str| d.split_once('.').map(|(c, a)| (c.to_string(), a.to_string()));
    match cls {
        "signature-mismatch" if detail.ends_with(" data not numeric") => {
            let c = detail.trim_end_matches(" data not numeric");
            format!("a {c} draws numbers, so every column after the first must hold numbers only. If the data is words, keep its Markdown table and delete the <{c} ...> and </{c}> lines around it")
        }
        "signature-mismatch" if detail.ends_with(" not a number") => match split(detail.trim_end_matches(" not a number")) {
            Some((c, a)) => format!("{c}'s `{a}` must be a plain number in quotes, like {a}=\"75\""),
            None => detail.to_string(),
        },
        "signature-mismatch" if detail.ends_with(" not true/false") => match split(detail.trim_end_matches(" not true/false")) {
            Some((c, a)) => format!("{c}'s `{a}` must be true or false"),
            None => detail.to_string(),
        },
        "signature-mismatch" if !detail.contains(' ') => match split(detail) {
            Some((c, a)) => format!("{c} has no attribute `{a}`: remove it"),
            None => detail.to_string(),
        },
        "enum-mismatch" => match detail.split_once('=').and_then(|(ca, v)| split(ca).map(|(c, a)| (c, a, v.to_string()))) {
            Some((c, a, v)) if c == "Chart" && a == "type" && v == "table" => {
                "a Chart draws numbers and has no `table` type: for a table of words, keep the Markdown table and delete the <Chart ...> and </Chart> lines".to_string()
            }
            Some((c, a, v)) => format!("`{v}` is not one of {c}'s values for `{a}`: use one the format lists"),
            None => detail.to_string(),
        },
        "required-field" if detail.ends_with(" needs a list") => {
            let c = detail.trim_end_matches(" needs a list");
            format!("{c} holds a Markdown list between its tags, one `- item` a line, and nothing else")
        }
        "required-field" if detail.ends_with(" needs a Markdown table") => format!("{} holds a Markdown table between its tags", detail.trim_end_matches(" needs a Markdown table")),
        "required-field" if detail.ends_with(" needs images") => {
            format!("{} holds pictures, one a line, each written ![what it shows](find) so the right photo is found for it", detail.trim_end_matches(" needs images"))
        }
        "required-field" if detail.ends_with(" empty") => match split(detail.trim_end_matches(" empty")) {
            Some((c, a)) => format!("{c}'s `{a}` is empty: give it a value"),
            None => detail.to_string(),
        },
        "required-field" if !detail.contains(' ') => match split(detail) {
            Some((c, a)) => format!("{c} needs `{a}`"),
            None => detail.to_string(),
        },
        "placement" => match detail.split_once(" inside ").or_else(|| detail.split_once(" outside ")) {
            Some((child, parent)) if detail.contains(" outside ") => format!("{child} belongs inside a {parent}"),
            Some(("text directly", parent)) => format!("{parent} can't hold plain text: put the text in a component {parent} allows, or after {parent} closes"),
            Some(("components", parent)) => format!("{parent} holds text only: move the components out of it"),
            Some((child, parent)) => format!("{child} can't go inside {parent}: move it after {parent} closes"),
            None => detail.to_string(),
        },
        "malformed-syntax" if detail.starts_with("stray ") => format!("this {} closes nothing: delete it", detail.trim_start_matches("stray ").split(" (").next().unwrap_or("")),
        "malformed-syntax" if detail.contains(" never closed") => {
            let tag = detail.split(" never closed").next().unwrap_or("");
            let close = tag.replacen('<', "</", 1);
            format!("{tag} opened here is never closed: add {close} on its own line right after its content ends, which may be the end of the answer; keep every line of its content")
        }
        "malformed-syntax" if detail.contains(" closed by ") => {
            let (tag, by) = detail.split_once(" closed by ").unwrap_or(("", ""));
            format!("{} closes {tag} too early: close {tag} first, where it ends", by.split(" (").next().unwrap_or(""))
        }
        "hallucinated-component" => format!("there is no component named {detail}: use one the format lists, or plain Markdown"),
        _ => detail.to_string(),
    }
}

/// What a repair counts down: the core's errors and the tags it couldn't read.
pub fn score(text: &str, core: &Parser) -> usize {
    errors(core).len() + unread_tags(&text.lines().collect::<Vec<_>>(), core).len()
}

fn read_text(text: &str, core: &Parser) -> Parser {
    let mut p = Parser::shared(core.cat.clone());
    p.push(text);
    p.finish(false);
    p
}

fn join(lines: &[String], like: &str) -> String {
    let mut s = lines.join("\n");
    if like.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// Broken nesting mended edit by edit: for each nesting problem, the edits
/// that might mend it, the one that leaves fewest problems kept, until none
/// helps. None when nothing helped.
pub fn mend_nesting(text: &str, core: &Parser) -> Option<ClosedUp> {
    let tag = |s: &str| s.split(" (line").next().unwrap_or("").to_string();
    let (mut cur_text, mut cur_score) = (text.to_string(), score(text, core));
    let mut cur = read_text(text, core);
    let mut touched: Vec<(usize, usize)> = Vec::new();
    for _ in 0..24 {
        let lines: Vec<String> = cur_text.lines().map(String::from).collect();
        let mut tries: Vec<(Vec<String>, usize)> = Vec::new();
        for (line, cls, detail) in errors(&cur) {
            if cls != "malformed-syntax" || line == 0 || line > lines.len() {
                continue;
            }
            let edit = |f: &dyn Fn(&mut String) -> bool| {
                let mut ls = lines.clone();
                f(&mut ls[line - 1]).then_some(ls)
            };
            if let Some((open, by)) = detail.split_once(" closed by ") {
                let (child, by) = (open.replacen('<', "</", 1), tag(by));
                // The child's closing tag where the parent's was written, or put before it.
                tries.extend(edit(&|l: &mut String| l.find(&by).map(|i| l.replace_range(i..i + by.len(), &child)).is_some()).map(|t| (t, line)));
                tries.extend(edit(&|l: &mut String| l.find(&by).map(|i| l.insert_str(i, &format!("{child}\n"))).is_some()).map(|t| (t, line)));
            } else if let Some(rest) = detail.strip_prefix("stray ") {
                let closer = tag(rest);
                tries.extend(edit(&|l: &mut String| l.find(&closer).map(|i| l.replace_range(i..i + closer.len(), "")).is_some()).map(|t| (t, line)));
            } else if detail.contains(" never closed") {
                let mut ls = lines.clone();
                ls.push(detail.split(" never closed").next().unwrap_or("").replacen('<', "</", 1));
                tries.push((ls, lines.len() + 1));
            }
        }
        let best = tries
            .into_iter()
            .map(|(ls, line)| {
                let t = join(&ls, &cur_text);
                let p = read_text(&t, core);
                (score(&t, &p), t, p, line)
            })
            .min_by_key(|c| c.0);
        match best {
            Some((s, t, p, line)) if s < cur_score => {
                (cur_text, cur_score, cur) = (t, s, p);
                touched.push((line, line));
            }
            _ => break,
        }
    }
    (!touched.is_empty()).then_some((cur_text, touched, cur))
}

/// The answer with its nesting mended as far as edits with no model can: the
/// core's own reading written out, or mended edit by edit, on the answer or
/// on that reading, whichever leaves fewest problems (the core's reading wins
/// a tie). None when none of them leaves fewer problems than the answer had.
pub fn tidy(text: &str, core: &Parser) -> Option<ClosedUp> {
    let closed = close_up(text, core);
    let mended = mend_nesting(text, core);
    let both = closed.as_ref().and_then(|c| {
        mend_nesting(&c.0, &c.2).map(|(t, mut l, p)| {
            let mut lines = c.1.clone();
            lines.append(&mut l);
            (t, lines, p)
        })
    });
    let now = score(text, core);
    [closed, mended, both].into_iter().flatten().filter(|c| score(&c.0, &c.2) < now).min_by_key(|c| score(&c.0, &c.2))
}

/// Lines that start a known component's tag the core couldn't read (an
/// attribute without its `=`, say): shown as text, they break the nesting
/// around them, and only the knock-on errors are flagged, never the line.
fn unread_tags(lines: &[&str], core: &Parser) -> Vec<Problem> {
    let mut fenced = false;
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim_start();
        if t.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        let Some(rest) = t.strip_prefix('<').filter(|r| !fenced && r.starts_with(|c: char| c.is_ascii_uppercase())) else { continue };
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let known = core.cat.component(&name).is_some() || core.cat.alias(&name).is_some();
        if known && !core.nodes.iter().any(|n| n.component && n.line == i + 1 && n.written == name) {
            out.push(Problem { line: i + 1, component: None, advice: format!("this <{name} ...> can't be read as a tag, so it shows as text: write every attribute as name=\"value\" and end the tag with >") });
        }
    }
    out
}

/// The problems in an answer, each with its component's lines when one
/// starts on the line the core flagged.
pub fn problems(text: &str, core: &Parser) -> Vec<Problem> {
    let lines: Vec<&str> = text.lines().collect();
    let unread = unread_tags(&lines, core);
    errors(core)
        .into_iter()
        .map(|(line, cls, detail)| {
            // A component never closed runs to the end of the answer.
            let open = cls == "malformed-syntax" && detail.contains(" never closed");
            let component = core
                .nodes
                .iter()
                .find(|n| n.component && n.line == line && !n.written.starts_with('#'))
                .map(|n| (n.written.clone(), if open { lines.len() } else { closing(&lines, line, &n.written) }));
            Problem { line, component, advice: advice(cls, &detail) }
        })
        .chain(unread)
        .collect()
}

/// Where fixes may go: each flagged component's lines, the lines around each
/// flagged line, and the stretch between broken nesting's two ends; one past
/// the end counts as in, for what is added there.
pub fn regions(problems: &[Problem], core: &Parser) -> Vec<(usize, usize)> {
    let mut r: Vec<(usize, usize)> = problems.iter().map(|p| (p.line.saturating_sub(NEAR).max(1), p.component.as_ref().map_or(p.line, |c| c.1.max(p.line)) + NEAR.max(1))).collect();
    let nesting: Vec<usize> = errors(core).iter().filter(|e| e.1 == "malformed-syntax").map(|e| e.0).collect();
    if let (Some(a), Some(b)) = (nesting.iter().min(), nesting.iter().max()) {
        r.push((a.saturating_sub(NEAR).max(1), b + NEAR));
    }
    r
}

/// The written-out text, the lines touched, and the core's reading of it.
pub type ClosedUp = (String, Vec<(usize, usize)>, Parser);

/// Broken nesting written out the way the core read it: the text, the lines
/// touched, and the core's reading of it; None when there's nothing to write
/// out, or when the result wouldn't read as the same tree.
pub fn close_up(text: &str, core: &Parser) -> Option<ClosedUp> {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let (mut tail, mut touched, mut emptied) = (Vec::new(), Vec::new(), Vec::new());
    let tag = |s: &str| s.split(" (line").next().unwrap_or("").to_string();
    // A child a parent's closing tag closed gets two diagnostics in a row, the
    // "closed by" and a "never closed" for the same child: one fix covers both.
    let mut after_closed_by = false;
    for (line, cls, detail) in errors(core) {
        let paired = std::mem::take(&mut after_closed_by);
        if cls != "malformed-syntax" || line == 0 || line > lines.len() {
            continue;
        }
        let l = &mut lines[line - 1];
        if let Some(rest) = detail.strip_prefix("stray ") {
            let closer = tag(rest);
            if let Some(i) = l.find(&closer) {
                l.replace_range(i..i + closer.len(), "");
                touched.push((line, line));
                if l.trim().is_empty() {
                    emptied.push(line);
                }
            }
        } else if let Some((open, by)) = detail.split_once(" closed by ") {
            let (close, by) = (open.replacen('<', "</", 1), tag(by));
            if let Some(i) = l.find(&by) {
                l.insert_str(i, &format!("{close}\n"));
                touched.push((line, line));
            }
            after_closed_by = true;
        } else if let Some(open) = detail.split(" never closed").next().filter(|_| detail.contains(" never closed") && !paired) {
            // The core closes what is still open at the end, innermost first, in this order.
            tail.push(open.replacen('<', "</", 1));
        }
    }
    if touched.is_empty() && tail.is_empty() {
        return None;
    }
    if !tail.is_empty() {
        touched.push((lines.len() + 1, lines.len() + 1));
    }
    // A line that held only a stray tag goes, or stays as a blank line where
    // the tag kept two paragraphs apart: whichever reads as the same tree.
    let want = core.tree_json();
    for drop_emptied in [true, false] {
        let kept: Vec<&str> = lines.iter().enumerate().filter(|(i, _)| !(drop_emptied && emptied.contains(&(i + 1)))).map(|(_, l)| l.as_str()).collect();
        let mut new = kept.join("\n");
        if !tail.is_empty() {
            new.push('\n');
            new.push_str(&tail.join("\n"));
        }
        new.push('\n');
        let mut after = Parser::shared(core.cat.clone());
        after.push(&new);
        after.finish(false);
        if after.tree_json() == want && errors(&after).len() < errors(core).len() {
            return Some((new, touched, after));
        }
    }
    None
}

/// What the model is asked, after our system prompt. `before` is the last
/// round's reply that wasn't used, and why.
pub fn ask(text: &str, problems: &[Problem], before: Option<(&str, &str)>) -> String {
    let mut s = String::from("The answer below breaks some of the format's rules. Fix only what is listed, keeping everything else as it is.\n\nProblems:\n");
    for p in problems {
        match &p.component {
            Some((name, end)) if *end > p.line => s.push_str(&format!("- line {} (the {name}, lines {} to {end}): {}\n", p.line, p.line, p.advice)),
            Some((name, _)) => s.push_str(&format!("- line {} (the {name}): {}\n", p.line, p.advice)),
            None => s.push_str(&format!("- line {}: {}\n", p.line, p.advice)),
        }
    }
    s.push_str("\nThe answer, its lines numbered:\n");
    let lines: Vec<&str> = text.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        s.push_str(&format!("{}| {l}\n", i + 1));
    }
    s.push_str(&format!(
        "\nReply with only the fixed lines, each group headed by the line numbers it replaces, without the numbers in front of the lines. A group replaces every line in its range, so when a component's lines change, head the group with all of them. An empty group deletes its lines.\n@@ 4\nthe new line 4\n@@ 7-9\nthe new lines 7 to 9\nTo add lines after the last, head them @@ {}. Write nothing else.\n",
        lines.len() + 1
    ));
    if let Some((reply, why)) = before {
        s.push_str(&format!("\nYour last reply was not used ({why}). It was:\n{reply}\n"));
    }
    s
}

/// The model's fixes, as (first line, last line, new lines); None when the
/// reply isn't in that form or a fix strays outside `regions`.
pub fn read(reply: &str, total: usize, regions: &[(usize, usize)]) -> Option<Vec<(usize, usize, Vec<String>)>> {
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
            // A range in the answer, or reaching one line past its end (what
            // follows the last line is added there).
            if a == 0 || b < a || b > total + 1 || a > total + 1 {
                return None;
            }
            // Only adding after the last line (a closing tag that was missing) needs no region.
            let adding = a == total + 1;
            if b - a + 1 > LONGEST || (!adding && !regions.iter().any(|&(lo, hi)| a >= lo && b <= hi)) {
                return None;
            }
            fixes.push((a, b.min(total.max(a)), Vec::new()));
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
    // A group's trailing blank lines are the space before the next header, not part of the fix.
    for f in &mut fixes {
        while f.2.len() > 1 && f.2.last().is_some_and(|l| l.trim().is_empty()) {
            f.2.pop();
        }
        if f.2.len() == 1 && f.2[0].trim().is_empty() {
            f.2.clear();
        }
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

/// One round's reply, or why there is none.
struct Reply {
    text: String,
    usage: Option<Usage>,
    provider: Option<String>,
}

impl Repairer {
    fn read_again(&self, text: &str) -> Parser {
        let mut p = Parser::shared(self.kit.cat.clone());
        p.push(text);
        p.finish(false);
        p
    }

    /// Asks the model once, by `until`.
    async fn ask_model(&self, question: String, until: Instant, temperature: f64) -> Result<Reply, &'static str> {
        // The app's routing settings; the rest is ours: a short, steady reply.
        let mut params = serde_json::Map::new();
        for k in ["models", "provider"] {
            if let Some(v) = self.call.params.get(k) {
                params.insert(k.to_string(), v.clone());
            }
        }
        params.insert("temperature".into(), json!(temperature));
        params.insert("max_tokens".into(), json!(4000));
        // A few lines to fix: nothing to think about, whatever the app asked
        // for its answers (decided 2026-10-23). A model left to think spent
        // its whole allowance on it and wrote no fix (DeepSeek V4 Flash).
        // Only through OpenRouter, which adapts it per model; other servers
        // turn the field down for a model that doesn't reason.
        if self.api.openrouter.as_ref().is_some_and(|o| o.openrouter_fields) {
            params.insert("reasoning".into(), json!({ "effort": "none" }));
        }
        let call = Call {
            model: self.call.model.clone(),
            messages: vec![json!({ "role": "system", "content": self.kit.prompt }), json!({ "role": "user", "content": question })],
            params,
            blank_retry: false,
        };
        // A repair is part of its call: never counted on its own.
        let run = Run { req: self.req.clone(), endpoint: "repair", model: call.model.clone(), prompt: None, ours: self.payer.ours(), log: self.api.log, billing: None };
        // The limit holds from the moment the model is asked: a server slow to
        // start answering counts against it as much as a slow answer.
        let work = async move {
            let source = Source::open(&self.api, &call, &self.headers, &self.payer).await.map_err(|_| "the model couldn't be reached")?;
            let mut scratch = Parser::shared(self.kit.cat.clone());
            Ok::<_, &'static str>(pipeline::collect(run, &mut scratch, source, None).await)
        };
        // Boxed: a whole answer's run may call this, and this calls a run.
        let whole = match tokio::time::timeout_at(until, Box::pin(work)).await {
            Ok(Ok(w)) => w,
            Ok(Err(why)) => return Err(why),
            Err(_) => return Err("the model took too long"),
        };
        if whole.failed.is_some() {
            return Err("the model failed");
        }
        // Its last fix may be cut through a line: none of it is used.
        if whole.end.truncated {
            return Err("the model ran out of room before the fix was written");
        }
        Ok(Reply { text: whole.text, usage: whole.end.usage, provider: whole.upstream.and_then(|u| u.provider) })
    }

    /// Asks the model to fix what the core flagged, in rounds; None when
    /// nothing was flagged.
    pub async fn run(&self, text: &str, core: &Parser) -> Option<Report> {
        let first = errors(core).len();
        if first == 0 || !core.had_text {
            return None;
        }
        let t0 = Instant::now();
        let until = t0 + self.api.repair_limit;
        let mut report = Report { fixed: None, errors: first, ms: 0, rounds: 0, nesting: false, usage: None, provider: None, reply: None, why: "" };
        // The best version so far (by its problems), and the last reply that wasn't used.
        let (mut best_text, mut best_errors) = (text.to_string(), score(text, core));
        // Nesting first, with no model.
        if let Some((new, lines, mut after)) = tidy(text, core) {
            best_errors = score(&new, &after);
            let ops = after.take_ops();
            report.fixed = Some(Fixed { text: new.clone(), core: after, ops, lines });
            report.nesting = true;
            best_text = new;
            report.why = "errors were left after the last round";
        }
        let mut before: Option<(String, &'static str)> = None;
        while report.rounds < ROUNDS && best_errors > 0 {
            report.rounds += 1;
            let now_core = self.read_again(&best_text);
            let problems = problems(&best_text, &now_core);
            let question = ask(&best_text, &problems, before.as_ref().map(|(r, w)| (r.as_str(), *w)));
            let reply = match self.ask_model(question, until, if before.is_some() { 0.5 } else { 0.0 }).await {
                Ok(r) => r,
                Err(why) => {
                    report.why = why;
                    break;
                }
            };
            if let Some(u) = &reply.usage {
                let sum = report.usage.get_or_insert(Usage { prompt: 0, completion: 0, cost: Some(0.0), raw: None });
                sum.prompt += u.prompt;
                sum.completion += u.completion;
                sum.cost = match (sum.cost, u.cost) {
                    (Some(a), Some(b)) => Some(a + b),
                    _ => None,
                };
            }
            report.provider = reply.provider.or(report.provider.take());
            report.reply = Some(reply.text.clone());
            let total = best_text.lines().count();
            let Some(fixes) = read(&reply.text, total, &regions(&problems, &now_core)) else {
                report.why = "the reply wasn't a set of fixed lines near the problems";
                before = Some((reply.text, report.why));
                continue;
            };
            // The model's fix, with any closing tag it left behind tidied up.
            let mut new = apply(&best_text, &fixes);
            let mut after = self.read_again(&new);
            if let Some((t, _, p)) = tidy(&new, &after) {
                (new, after) = (t, p);
                report.nesting = true;
            }
            let left = score(&new, &after);
            if left >= best_errors || !after.had_text {
                report.why = "the fix wasn't better";
                before = Some((reply.text, report.why));
                continue;
            }
            let lines = match &report.fixed {
                Some(f) => f.lines.clone(),
                None => fixes.iter().map(|f| (f.0, f.1)).collect(),
            };
            let ops = after.take_ops();
            report.fixed = Some(Fixed { text: new.clone(), core: after, ops, lines });
            (best_text, best_errors) = (new, left);
            report.why = "errors were left after the last round";
            before = None;
        }
        report.ms = t0.elapsed().as_millis();
        Some(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use morphscreen_core::Catalog;

    const ANSWER: &str = "<Card title=\"Invoice\">\n<Stat label=\"Due\" value=\"$4,750\" />\n<Button style=\"wide\">Pay</Button>\n</Card>\n";

    fn core(text: &str) -> Parser {
        let mut p = Parser::new(Catalog::core());
        p.push(text);
        p.finish(false);
        p
    }

    #[test]
    fn each_problem_names_its_component_and_what_to_do() {
        let text = "Intro.\n\n<Chart type=\"table\" x=\"Name\" y=\"Role\">\n| Name | Role |\n|---|---|\n| Ana | Lead |\n</Chart>\n\n<Button style=\"wide\">Go</Button>\n";
        let c = core(text);
        let a = ask(text, &problems(text, &c), None);
        assert!(a.contains("- line 3 (the Chart, lines 3 to 7): a Chart draws numbers and has no `table` type: for a table of words, keep the Markdown table and delete the <Chart ...> and </Chart> lines"), "{a}");
        assert!(a.contains("- line 9 (the Button): Button has no attribute `style`: remove it"), "{a}");
        assert!(a.contains("9| <Button style=\"wide\">Go</Button>\n"), "{a}");
        assert!(a.contains("head them @@ 10."), "{a}");
        let again = ask(text, &problems(text, &c), Some(("@@ 9\nsame", "the fix wasn't better")));
        assert!(again.ends_with("Your last reply was not used (the fix wasn't better). It was:\n@@ 9\nsame\n"), "{again}");
    }

    #[test]
    fn the_advice_covers_each_kind_of_problem() {
        assert_eq!(advice("malformed-syntax", "stray </Chart> (line 67)"), "this </Chart> closes nothing: delete it");
        assert_eq!(advice("signature-mismatch", "Progress.value not a number"), "Progress's `value` must be a plain number in quotes, like value=\"75\"");
        assert!(advice("required-field", "Gallery needs images").contains("![what it shows](find)"));
        assert!(advice("required-field", "FollowUps needs a list").contains("one `- item` a line"));
        assert_eq!(advice("placement", "Callout inside Steps"), "Callout can't go inside Steps: move it after Steps closes");
        assert_eq!(advice("placement", "Step outside Steps"), "Step belongs inside a Steps");
    }

    #[test]
    fn fixed_lines_go_in_their_place() {
        let c = core(ANSWER);
        let r = regions(&problems(ANSWER, &c), &c);
        let fixes = read("```\n@@ 3\n<Button>Pay</Button>\n```", 4, &r).unwrap();
        assert_eq!(apply(ANSWER, &fixes), ANSWER.replace(" style=\"wide\"", ""));
        let more = read("@@ 2-3\n<Stat label=\"Due\" value=\"$4,750\" />\n\n<Button>Pay</Button>\n@@ 5\n<Callout>Paid</Callout>", 4, &r).unwrap();
        assert_eq!(apply(ANSWER, &more), "<Card title=\"Invoice\">\n<Stat label=\"Due\" value=\"$4,750\" />\n\n<Button>Pay</Button>\n</Card>\n<Callout>Paid</Callout>\n");
        let delete = read("@@ 3\n\n@@ 4\n</Card>", 4, &r).unwrap();
        assert_eq!(apply(ANSWER, &delete), "<Card title=\"Invoice\">\n<Stat label=\"Due\" value=\"$4,750\" />\n</Card>\n", "an empty group deletes its line");
    }

    #[test]
    fn a_reply_that_strays_or_rewrites_everything_is_turned_down() {
        let r = [(1, 8)];
        assert!(read("Here is the fix: <Button>Pay</Button>", 4, &r).is_none(), "prose");
        assert!(read("@@ 3\nx\n@@ 3\ny", 4, &r).is_none(), "overlapping");
        assert!(read("@@ 9\nx", 4, &r).is_none(), "past the end");
        assert!(read("@@ 1-8\nx", 40, &r).is_some(), "a range in the region");
        assert!(read("@@ 74-81\nx", 200, &[(69, 92)]).is_some(), "a chart and its table, from the flagged opening line");
        assert!(read("@@ 1-40\nx", 40, &r).is_none(), "the whole answer rewritten");
        assert!(read("@@ 20\nx", 40, &r).is_none(), "far from anything flagged");
    }

    #[test]
    fn a_component_never_closed_may_be_fixed_down_to_the_end() {
        // A Card opened on line 1 and never closed: its closing tag goes after
        // its content, which here runs to the end of the answer.
        let text = "<Card title=\"News\">\nWeekly updates.\n<Form name=\"n\">\n<Input label=\"Email\" name=\"email\" />\n<Button>Join</Button>\n</Form>\n";
        let c = core(text);
        let p = problems(text, &c);
        assert_eq!(p[0].component, Some(("Card".to_string(), 6)), "runs to the last line");
        assert!(p[0].advice.contains("add </Card> on its own line right after its content ends"), "{}", p[0].advice);
        let r = regions(&p, &c);
        let fixes = read("@@ 6-7\n</Form>\n</Card>", 6, &r).expect("replacing the last line and adding one after it");
        let fixed = apply(text, &fixes);
        assert!(errors(&core(&fixed)).is_empty(), "{fixed}");
        assert!(read("@@ 7\n</Card>", 6, &[]).is_some(), "adding after the last line needs no region");
    }

    #[test]
    fn a_tag_the_core_could_not_read_is_named_too() {
        // `subtitle "..."` without its `=`: the Card shows as text, and only the
        // closing tags after it are flagged.
        let text = "<Columns>\n<Card title=\"Ambient\" subtitle \"Eno\">\nCalm.\n</Card>\n</Columns>\n";
        let c = core(text);
        let p = problems(text, &c);
        assert!(p.iter().any(|p| p.line == 2 && p.advice.contains("can't be read as a tag")), "{:?}", p.iter().map(|p| (p.line, &p.advice)).collect::<Vec<_>>());
        let fixed = apply(text, &read("@@ 2\n<Card title=\"Ambient\" subtitle=\"Eno\">", 5, &regions(&p, &c)).unwrap());
        assert!(errors(&core(&fixed)).is_empty(), "{fixed}");
    }

    #[test]
    fn broken_nesting_is_written_out_as_the_core_read_it() {
        // Never closed, closed by a parent's tag, and a stray closing tag.
        let text = "<Card title=\"A\">\n<Columns>\n<Card title=\"B\">\nOne.\n</Columns>\nTwo.\n</Chart>\nThree.\n";
        let c = core(text);
        assert_eq!(errors(&c).len(), 4, "the inner Card twice: closed by </Columns>, and never closed");
        let (new, lines, after) = close_up(text, &c).expect("written out");
        assert_eq!(new, "<Card title=\"A\">\n<Columns>\n<Card title=\"B\">\nOne.\n</Card>\n</Columns>\nTwo.\n\nThree.\n</Card>\n", "the stray tag's line kept blank: it parted two paragraphs");
        assert!(errors(&after).is_empty(), "{:?}", errors(&after));
        assert_eq!(after.tree_json(), c.tree_json(), "what the reader saw, unchanged");
        assert_eq!(lines, vec![(5, 5), (7, 7), (9, 9)]);
        assert!(close_up(ANSWER, &core(ANSWER)).is_none(), "nothing to write out");
    }

    #[test]
    fn each_tab_closed_with_its_parents_tag_is_mended_too() {
        // A model's slip: every <Tab> closed with </Tabs>. The core's reading
        // leaves the later tabs outside; swapping the closers mends it.
        let text = "<Tabs>\n<Tab title=\"All\">\nEvery order.\n</Tabs>\n<Tab title=\"Late\">\nThe late ones.\n</Tabs>\nAfter.\n";
        let mut p = Parser::new(Catalog::core());
        p.push(text);
        p.finish(false);
        assert!(!errors(&p).is_empty());
        let (new, _, after) = mend_nesting(text, &p).expect("mended");
        assert!(errors(&after).is_empty(), "{new}\n{:?}", errors(&after));
        assert!(new.contains("Every order.\n</Tab>\n<Tab title=\"Late\">"), "{new}");
    }

    #[test]
    fn a_flagged_container_lets_a_fix_reach_its_whole_body() {
        // Flagged at the Steps line; the Callout to move is further down, inside it.
        let text = "<Steps>\n<Step title=\"One\">a</Step>\n<Step title=\"Two\">b</Step>\n<Step title=\"Three\">c</Step>\n<Step title=\"Four\">d</Step>\n<Step title=\"Five\">e</Step>\n<Step title=\"Six\">f</Step>\n<Callout>Note</Callout>\n</Steps>\n";
        let c = core(text);
        let p = problems(text, &c);
        assert!(p.iter().any(|p| p.component.as_ref().is_some_and(|(n, end)| n == "Steps" && *end == 9)), "{:?}", p.iter().map(|p| (p.line, &p.component)).collect::<Vec<_>>());
        assert!(read("@@ 8-9\n</Steps>\n<Callout>Note</Callout>", 9, &regions(&p, &c)).is_some());
    }
}
