// The core's contract, on small answers: what streaming must never change,
// and what the validator must catch. The recorded answers get the same checks
// at scale (hcore conformance, test/parity.test.ts).

use houndui_core::catalog::Catalog;
use houndui_core::parse::Parser;
use houndui_core::validate::Verdict;

fn parse(text: &str, chunk: usize, packs: &[&str]) -> (String, Verdict) {
    let mut p = Parser::new(Catalog::build(packs, &[]).unwrap());
    let chars: Vec<char> = text.chars().collect();
    for piece in chars.chunks(chunk.max(1)) {
        p.push(&piece.iter().collect::<String>());
    }
    p.finish(false);
    let v = p.verdict(false, 0, false);
    (p.tree_json(), v)
}

fn errs(text: &str) -> Vec<String> {
    parse(text, usize::MAX, &[]).1.errs.into_iter().map(|(c, d)| format!("{c}:{d}")).collect()
}

const ANSWER: &str = "# Weekend in Lisbon\n\n<Card title=\"Budget\">\n| Item | Cost |\n|---|---:|\n| Hotel | $240 |\n| Food | $90 |\n\n<Columns>\n<Stat label=\"Total\" value=\"$330\" tone=\"success\" />\n<Stat label=\"Per day\" value=\"$165\" />\n</Columns>\n\nPaid: <Badge tone=\"success\">yes</Badge>\n</Card>\n\n<FollowUps>\n- Find cheaper hotels\n- Add a day trip\n</FollowUps>\n";

#[test]
fn any_chunking_gives_the_same_tree() {
    let (whole, v) = parse(ANSWER, usize::MAX, &[]);
    assert!(v.complete, "{:?}", v.errs);
    for chunk in [1, 2, 3, 7, 16, 31, 64] {
        assert_eq!(parse(ANSWER, chunk, &[]).0, whole, "chunk {chunk}");
    }
}

#[test]
fn unknown_attributes_inside_text_are_reported() {
    // A component inside a sentence or table cell is checked like any other
    // (it used to be cleaned before the check, so these passed).
    assert_eq!(errs("Status: <Badge tone=\"current\">On track</Badge>\n"), ["enum-mismatch:Badge.tone=current"]);
    assert_eq!(errs("| Task | State |\n|---|---|\n| Ship | <Badge tone=\"todo\">Open</Badge> |\n"), ["enum-mismatch:Badge.tone=todo"]);
    assert_eq!(errs("  <Button variant=\"primary\" style=\"width: 100%\">\n    Join\n  </Button>\n"), ["signature-mismatch:Button.style"]);
}

#[test]
fn inline_errors_are_reported_once_however_the_text_arrives() {
    let text = "Status: <Badge tone=\"current\">On track</Badge> and <Badge tone=\"bogus\">x</Badge>\n";
    let whole = parse(text, usize::MAX, &[]).1.errs;
    assert_eq!(whole.len(), 2);
    for chunk in [1, 5, 13] {
        assert_eq!(parse(text, chunk, &[]).1.errs, whole, "chunk {chunk}");
    }
}

#[test]
fn a_label_that_is_only_emoji_is_empty() {
    assert_eq!(errs("Priority <Badge tone=\"danger\">\u{2757}</Badge>\n"), ["required-field:Badge label"]);
    assert!(errs("<Badge tone=\"danger\">\u{2757} Urgent</Badge>\n").is_empty());
}

#[test]
fn unknown_components_are_reported_and_their_text_kept() {
    let (tree, v) = parse("<Sparkle>Hello there</Sparkle>\n", usize::MAX, &[]);
    assert!(v.errs.iter().any(|(c, d)| c == "hallucinated-component" && d == "Sparkle"));
    assert!(tree.contains("Hello there"));
}

#[test]
fn device_components_need_the_device_pack() {
    let text = "<Camera label=\"Receipt\" />\n";
    assert!(errs(text).iter().any(|e| e.starts_with("hallucinated-component")));
    assert!(parse(text, usize::MAX, &["device"]).1.complete);
}

#[test]
fn unclosed_components_are_malformed_but_still_shown() {
    let (tree, v) = parse("<Card title=\"Open\">\nStill here.\n", 4, &[]);
    assert!(!v.complete);
    assert!(v.errs.iter().any(|(c, _)| c == "malformed-syntax"));
    assert!(tree.contains("Still here."));
}

#[test]
fn unsafe_urls_are_dropped() {
    let (tree, v) = parse("<Avatar name=\"A\" src=\"javascript:alert(1)\" />\n", usize::MAX, &[]);
    assert!(v.errs.iter().any(|(c, _)| c == "unsafe-url"));
    assert!(!tree.contains("javascript:"));
}

#[test]
fn emoji_never_reach_the_tree() {
    let (tree, _) = parse("Ready \u{1F680} to go \u{2705}\n", 3, &[]);
    assert!(tree.contains("Ready to go"), "{tree}");
    assert!(!tree.contains('\u{1F680}') && !tree.contains('\u{2705}'));
}
