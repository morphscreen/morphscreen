//! hcore: run the core over saved answers.
//!
//!   hcore ops FILE [--packs a,b] [--chunk N]   the op stream
//!   hcore tree FILE [--packs a,b]              the finished tree as JSON
//!   hcore verdict FILE [--reqs N] [--strict]   the validator's verdict
//!   hcore conformance DIR...                    every split gives the same tree

use houndui_core::{Catalog, Parser};
use std::{env, fs, path::Path, process::exit};

fn catalog(args: &[String]) -> Catalog {
    let packs: Vec<String> = flag(args, "--packs").map(|p| p.split(',').map(String::from).collect()).unwrap_or_default();
    let refs: Vec<&str> = packs.iter().map(|s| s.as_str()).collect();
    Catalog::build(&refs, &[]).unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(2)
    })
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}

/// Parses `text` fed in pieces of `sizes` (cycled), returning the tree JSON.
fn parse_chunked(cat: &Catalog, text: &str, sizes: &[usize]) -> (String, Parser) {
    let mut p = Parser::new(cat.clone());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut k = 0;
    while i < chars.len() {
        let n = sizes[k % sizes.len()].max(1);
        let piece: String = chars[i..i.saturating_add(n).min(chars.len())].iter().collect();
        p.push(&piece);
        i = i.saturating_add(n);
        k += 1;
    }
    p.finish(false);
    (p.tree_json(), p)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("");
    match cmd {
        "ops" | "tree" | "verdict" => {
            let file = args.get(2).expect("file");
            let text = fs::read_to_string(file).expect("read");
            let cat = catalog(&args);
            let chunk: usize = flag(&args, "--chunk").map(|c| c.parse().unwrap()).unwrap_or(usize::MAX);
            let (tree, mut p) = parse_chunked(&cat, &text, &[chunk]);
            match cmd {
                "ops" => {
                    let mut q = Parser::new(cat.clone());
                    let chars: Vec<char> = text.chars().collect();
                    for piece in chars.chunks(chunk.min(chars.len().max(1))) {
                        q.push(&piece.iter().collect::<String>());
                        print!("{}", q.take_ops());
                    }
                    q.finish(false);
                    print!("{}", q.take_ops());
                }
                "tree" => println!("{tree}"),
                _ => {
                    let reqs = flag(&args, "--reqs").map(|r| r.parse().unwrap()).unwrap_or(0);
                    let v = p.verdict(false, reqs, args.iter().any(|a| a == "--strict"));
                    let _ = p.take_ops();
                    println!("complete={} n={} errs={:?} notes={:?}", v.complete, v.n, v.errs, v.notes);
                }
            }
        }
        "html" => {
            let file = args.get(2).expect("file");
            let text = fs::read_to_string(file).expect("read");
            let (_, p) = parse_chunked(&catalog(&args), &text, &[usize::MAX]);
            println!("{}", houndui_core::html::render(&p));
        }
        "htmls" => {
            // One JSON line per answer with its HTML, for comparing with render/html.ts.
            for dir in args[2..].iter().filter(|d| Path::new(d).is_dir()) {
                let mut entries: Vec<_> = fs::read_dir(dir).expect("dir").filter_map(|e| e.ok()).map(|e| e.path()).collect();
                entries.sort();
                for path in entries {
                    let name = path.file_name().unwrap().to_string_lossy().to_string();
                    if !name.starts_with("ours__") || !name.ends_with(".txt") {
                        continue;
                    }
                    let packs = packs_for(&path);
                    let refs: Vec<&str> = packs.iter().map(|s| s.as_str()).collect();
                    let cat = Catalog::build(&refs, &[]).unwrap();
                    let text = fs::read_to_string(&path).unwrap();
                    let (_, p) = parse_chunked(&cat, &text, &[usize::MAX]);
                    let mut line = String::from("{\"file\":");
                    houndui_core::json::write_str(&mut line, &path.display().to_string());
                    line.push_str(",\"html\":");
                    houndui_core::json::write_str(&mut line, &houndui_core::html::render(&p));
                    line.push('}');
                    println!("{line}");
                }
            }
        }
        "verdicts" => {
            // One JSON line per answer: the verdict, for comparing with the TypeScript validator.
            for dir in args[2..].iter().filter(|d| Path::new(d).is_dir()) {
                let mut entries: Vec<_> = fs::read_dir(dir).expect("dir").filter_map(|e| e.ok()).map(|e| e.path()).collect();
                entries.sort();
                for path in entries {
                    let name = path.file_name().unwrap().to_string_lossy().to_string();
                    if !name.starts_with("ours__") || !name.ends_with(".txt") {
                        continue;
                    }
                    let packs = packs_for(&path);
                    let refs: Vec<&str> = packs.iter().map(|s| s.as_str()).collect();
                    let cat = Catalog::build(&refs, &[]).unwrap();
                    let text = fs::read_to_string(&path).unwrap();
                    let (_, p) = parse_chunked(&cat, &text, &[usize::MAX]);
                    let v = p.verdict(false, 0, false);
                    let mut line = String::from("{\"file\":");
                    houndui_core::json::write_str(&mut line, &path.display().to_string());
                    line.push_str(&format!(",\"complete\":{},\"n\":{},\"errs\":[", v.complete, v.n));
                    for (i, (c, d)) in v.errs.iter().enumerate() {
                        if i > 0 {
                            line.push(',');
                        }
                        line.push('[');
                        houndui_core::json::write_str(&mut line, c);
                        line.push(',');
                        houndui_core::json::write_str(&mut line, d);
                        line.push(']');
                    }
                    line.push_str("]}");
                    println!("{line}");
                }
            }
        }
        "conformance" => {
            let mut files = 0;
            let mut fails = 0;
            let mut splits = 0u64;
            for dir in args[2..].iter().filter(|d| Path::new(d).is_dir()) {
                let mut entries: Vec<_> = fs::read_dir(dir).expect("dir").filter_map(|e| e.ok()).map(|e| e.path()).collect();
                entries.sort();
                for path in entries {
                    let name = path.file_name().unwrap().to_string_lossy().to_string();
                    if !name.starts_with("ours__") || !name.ends_with(".txt") {
                        continue;
                    }
                    let packs = packs_for(&path);
                    let refs: Vec<&str> = packs.iter().map(|s| s.as_str()).collect();
                    let cat = Catalog::build(&refs, &[]).unwrap();
                    let text = fs::read_to_string(&path).unwrap();
                    files += 1;
                    let (whole, _) = parse_chunked(&cat, &text, &[usize::MAX]);
                    let mut bad: Option<String> = None;
                    for sizes in [&[1usize][..], &[2], &[3], &[7], &[13], &[32], &[100], &[5, 1, 17, 2, 64, 3]] {
                        splits += 1;
                        let (t, _) = parse_chunked(&cat, &text, sizes);
                        if t != whole {
                            bad = Some(format!("chunks {:?}", sizes));
                            break;
                        }
                    }
                    // Every two-way split (every 7th point on long answers).
                    let chars: Vec<char> = text.chars().collect();
                    let stride = if chars.len() > 3000 { 7 } else { 1 };
                    if bad.is_none() {
                        let mut at = 1;
                        while at < chars.len() {
                            splits += 1;
                            let (t, _) = parse_chunked(&cat, &text, &[at, usize::MAX]);
                            if t != whole {
                                bad = Some(format!("split at char {at}"));
                                break;
                            }
                            at += stride;
                        }
                    }
                    if let Some(b) = bad {
                        fails += 1;
                        println!("DIFF {} ({b})", path.display());
                    }
                }
            }
            println!("{files} answers, {splits} splits, {fails} with a different tree");
            if fails > 0 {
                exit(1);
            }
        }
        _ => {
            eprintln!("usage: hcore ops|tree|verdict FILE | conformance DIR...");
            exit(2);
        }
    }
}

/// The packs an answer's prompt had (bench/run.ts records them in meta.jsonl).
fn packs_for(path: &Path) -> Vec<String> {
    let meta = path.parent().unwrap().join("meta.jsonl");
    let id = path.file_stem().unwrap().to_string_lossy().to_string();
    let Ok(text) = fs::read_to_string(meta) else { return Vec::new() };
    for line in text.lines() {
        if line.contains(&format!("\"id\":\"{id}\"")) {
            if let Some(p) = line.find("\"packs\":[") {
                let rest = &line[p + 9..];
                let end = rest.find(']').unwrap_or(0);
                return rest[..end].split(',').map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty()).collect();
            }
        }
    }
    Vec::new()
}
