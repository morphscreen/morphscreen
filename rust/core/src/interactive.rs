//! The interactive pack's components, worked out once here: which of a
//! Question's choices is right, a Checklist's done marks, and a What-if
//! Result's formula with its first value.

use crate::inline::{self, Span};
use crate::tree::Node;
use alloc::string::String;
use alloc::vec::Vec;

/// A choice or an answer as plain words: no Markdown, no "B." or "(2)" in front.
fn words(s: &str) -> String {
    let mut t = String::new();
    inline::plain(&inline::parse(s), &mut t);
    let t = t.trim();
    let label_end = t.find(|c: char| c == '.' || c == ')' || c == ':').filter(|&i| i <= 3 && t[..i].trim_start_matches('(').chars().all(|c| c.is_ascii_alphanumeric()) && t[i + 1..].starts_with(' '));
    let t = match label_end {
        Some(i) => t[i + 1..].trim(),
        None => t,
    };
    t.to_lowercase().trim_end_matches(['.', '!', '?']).trim().into()
}

/// Which choice the answer names: its letter ("B", "b)"), its number ("2"),
/// or its words, the way a quiz key is written.
pub fn answer_index(answer: &str, choices: &[&str]) -> Option<usize> {
    let a = answer.trim();
    let key = a.trim_start_matches('(').trim_end_matches(['.', ')', ':']);
    if key.chars().count() == 1 {
        let c = key.chars().next()?;
        if c.is_ascii_alphabetic() {
            let i = (c.to_ascii_uppercase() as u8 - b'A') as usize;
            if i < choices.len() {
                return Some(i);
            }
        }
    }
    if let Ok(n) = key.parse::<usize>() {
        if (1..=choices.len()).contains(&n) {
            return Some(n - 1);
        }
    }
    let want = words(a);
    if want.is_empty() {
        return None;
    }
    let mine: Vec<String> = choices.iter().map(|c| words(c)).collect();
    mine.iter().position(|c| *c == want).or_else(|| {
        // "Chlorophyll" for "Chlorophyll in the chloroplasts": only when one choice holds it.
        let holds: Vec<usize> = mine.iter().enumerate().filter(|(_, c)| want.chars().count() >= 3 && (c.contains(want.as_str()) || want.contains(c.as_str()))).map(|(i, _)| i).collect();
        (holds.len() == 1).then(|| holds[0])
    })
}

/// A slider's name in a formula: its name, or its label as one word
/// ("Unit price ($)" is unit_price).
pub fn slider_name(n: &Node) -> String {
    if let Some(name) = n.attr("name").filter(|s| !s.trim().is_empty()) {
        return name.trim().into();
    }
    let label = n.attr("label").unwrap_or("").to_lowercase();
    let mut out = String::new();
    for c in label.chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_end_matches('_').into()
}

/// A slider's starting value: its value, or its min.
pub fn slider_value(n: &Node) -> Option<f64> {
    n.attr("value").or_else(|| n.attr("min")).and_then(|v| v.trim().replace(',', "").parse().ok())
}

/// A checklist item and whether it's done: "[x] Book flights" is done.
pub fn check(item: &str) -> (bool, Vec<Span>) {
    let t = item.trim_start();
    for (mark, done) in [("[x]", true), ("[X]", true), ("[ ]", false), ("[]", false)] {
        if let Some(rest) = t.strip_prefix(mark) {
            return (done, inline::parse(rest.trim_start()));
        }
    }
    (false, inline::parse(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_names_its_choice() {
        let c = ["A. Stomata", "B. Chlorophyll", "C. Xylem"];
        for (a, want) in [("B", Some(1)), ("b)", Some(1)), ("2", Some(1)), ("Chlorophyll", Some(1)), ("B. Chlorophyll", Some(1)), ("chlorophyll.", Some(1)), ("D", None), ("Mitochondria", None)] {
            assert_eq!(answer_index(a, &c), want, "{a}");
        }
        let plain = ["Paris", "Lyon", "**Marseille**"];
        assert_eq!(answer_index("Marseille", &plain), Some(2));
        assert_eq!(answer_index("C", &plain), Some(2));
    }
}
