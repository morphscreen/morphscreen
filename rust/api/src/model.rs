//! What goes to the model: our system prompt, then the app's conversation as
//! chat messages in OpenAI's shape (OpenRouter's), and the app's own model
//! parameters passed through as they came.

use crate::Failure;
use serde_json::{json, Map, Value};

#[derive(Clone)]
pub struct Call {
    pub model: String,
    pub messages: Vec<Value>,
    /// temperature, max_tokens, provider, models... whatever the app set.
    pub params: Map<String, Value>,
    /// A blank answer gets one fresh try (with repair, on unless turned off).
    pub blank_retry: bool,
    /// Where the call goes next, in order, when its model can't serve it
    /// before a word of the answer is out (a call on our key: included.rs).
    pub fallbacks: Vec<Route>,
}

/// A model and the providers it may run on: one step of a call's fallbacks.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub model: String,
    /// OpenRouter's provider preferences for it.
    pub provider: Value,
}

const ROLES: &[&str] = &["system", "developer", "user", "assistant", "tool"];

/// Our prompt, with today's date (UTC) after it, so "this year" in a question
/// is this year. After, so the prompt itself stays the same, cached, all day.
pub fn with_today(prompt: &str) -> String {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400);
    format!("{}\n{}\n", prompt.trim_end(), today(days as i64))
}

/// What the model is told about pictures beyond the prompt, after it (so the
/// prompt itself stays the same, cached): with the app's own photo key it may
/// ask for photos; the app's own pictures (the `images` option) are listed by
/// id, their addresses never going to it, so it can't mangle them, and an id
/// costs fewer tokens than a URL. An app with none of these and no image
/// hosts of its own shows no pictures, so the model is told to write none:
/// told only that an address must come from the conversation, DeepSeek V4
/// Flash still made some up in 2 of 28 everyday answers (2026-10-26).
pub fn with_pictures(prompt: String, photos: bool, hosts: &[String], images: &[(String, String)]) -> String {
    let mut p = prompt;
    if !photos && hosts.is_empty() && images.is_empty() {
        p.push_str("This app has no pictures to show: write no images.\n");
    }
    if photos {
        p.push_str("Photos: when an answer is about real places, food, animals, plants, artworks, things in space or how something works, show them: write ![what it shows](find) and a photo is found for it, and put several in a Gallery. Make what it shows specific, the subject and the kind of picture: ![Mars in true colour from the Hubble telescope](find), not ![Mars](find). Don't ask for photos of people.\n");
    }
    if !images.is_empty() {
        p.push_str("The app's own pictures, each only beside what it shows: write ![what it shows](img:ID), or image=\"img:ID\" on a Product, with the ID below, never another address");
        p.push_str(if photos { ", and ask for a photo with find only for what none of these shows.\n" } else { ".\n" });
        for (id, alt) in images {
            if alt.is_empty() {
                p.push_str(&format!("- img:{id}\n"));
            } else {
                p.push_str(&format!("- img:{id}: {alt}\n"));
            }
        }
    }
    p
}

/// "Today is Friday, 2026-10-23." for a day counted from 1970-01-01.
fn today(days: i64) -> String {
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    const WEEK: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];
    format!("Today is {}, {y}-{m:02}-{d:02}.", WEEK[days.rem_euclid(7) as usize])
}

impl Call {
    /// A chat completion's messages, as the app sent them, after our prompt.
    pub fn chat(model: &str, prompt: &str, messages: &[Value], params: Map<String, Value>) -> Result<Call, Failure> {
        for (i, m) in messages.iter().enumerate() {
            let role = m.get("role").and_then(Value::as_str).unwrap_or("");
            if !ROLES.contains(&role) {
                return Err(Failure::bad("invalid_messages", format!("messages[{i}].role is one of {}", ROLES.join(", "))));
            }
        }
        let mut all = vec![json!({ "role": "system", "content": prompt })];
        all.extend(messages.iter().cloned());
        Ok(Call { model: model.to_string(), messages: all, params, blank_retry: true, fallbacks: Vec::new() })
    }

    /// An AG-UI run's messages, turned into chat messages, after our prompt.
    /// Activity and reasoning messages are the app's to show, not the model's to read.
    pub fn agui(model: &str, prompt: &str, messages: &[Value]) -> Result<Call, Failure> {
        let mut all = vec![json!({ "role": "system", "content": prompt })];
        for (i, m) in messages.iter().enumerate() {
            if let Some(c) = from_agui(m).map_err(|e| Failure::bad("invalid_messages", format!("messages[{i}]: {e}")))? {
                all.push(c);
            }
        }
        Ok(Call { model: model.to_string(), messages: all, params: Map::new(), blank_retry: true, fallbacks: Vec::new() })
    }
}

/// One AG-UI message (protocol 1.0) as a chat message.
fn from_agui(m: &Value) -> Result<Option<Value>, String> {
    let role = m.get("role").and_then(Value::as_str).ok_or("it has no role")?;
    let content = m.get("content").cloned().unwrap_or(Value::Null);
    Ok(Some(match role {
        "system" | "developer" => json!({ "role": role, "content": text(&content)? }),
        "user" => json!({ "role": "user", "content": user_content(&content)? }),
        "assistant" => {
            let mut a = json!({ "role": "assistant", "content": if content.is_null() { Value::Null } else { Value::String(text(&content)?) } });
            if let Some(calls) = m.get("toolCalls").and_then(Value::as_array).filter(|c| !c.is_empty()) {
                a["tool_calls"] = Value::Array(calls.clone());
            }
            a
        }
        "tool" => json!({
            "role": "tool",
            "tool_call_id": m.get("toolCallId").and_then(Value::as_str).ok_or("a tool message has no toolCallId")?,
            "content": text(&content)?,
        }),
        "activity" | "reasoning" => return Ok(None),
        r => return Err(format!("no role named {}", crate::quote(r))),
    }))
}

fn text(c: &Value) -> Result<String, String> {
    match c {
        Value::String(s) => Ok(s.clone()),
        Value::Null => Ok(String::new()),
        _ => Err("its content is text".into()),
    }
}

/// A user's content: text, or parts (text, and files as binary parts with a
/// URL or base64 data).
fn user_content(c: &Value) -> Result<Value, String> {
    let Value::Array(parts) = c else { return text(c).map(Value::String) };
    parts
        .iter()
        .map(|p| match p.get("type").and_then(Value::as_str) {
            Some("text") => Ok(json!({ "type": "text", "text": p.get("text").and_then(Value::as_str).unwrap_or("") })),
            Some("binary") => {
                let mime = p.get("mimeType").and_then(Value::as_str).ok_or("a binary part has no mimeType")?;
                let url = match (p.get("url").and_then(Value::as_str), p.get("data").and_then(Value::as_str)) {
                    (Some(u), _) => u.to_string(),
                    (None, Some(d)) => format!("data:{mime};base64,{d}"),
                    _ => return Err("a binary part needs a url or data".into()),
                };
                Ok(if mime.starts_with("image/") {
                    json!({ "type": "image_url", "image_url": { "url": url } })
                } else {
                    json!({ "type": "file", "file": { "filename": p.get("filename").and_then(Value::as_str).unwrap_or("file"), "file_data": url } })
                })
            }
            _ => Err("a content part is text or binary".into()),
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Value::Array)
}

#[cfg(test)]
mod tests {
    #[test]
    fn today_is_the_utc_date_and_its_weekday() {
        assert_eq!(super::today(0), "Today is Thursday, 1970-01-01.");
        assert_eq!(super::today(19_782), "Today is Thursday, 2024-02-29.", "a leap day");
        assert_eq!(super::today(20_749), "Today is Friday, 2026-10-23.");
        assert_eq!(super::today(-1), "Today is Wednesday, 1969-12-31.");
    }

    use super::*;

    #[test]
    fn pictures_follow_the_prompt_photos_with_a_key_and_the_apps_own_by_id() {
        assert_eq!(with_pictures("P\n".into(), false, &[], &[]), "P\nThis app has no pictures to show: write no images.\n", "no key, hosts or pictures: none");
        assert_eq!(with_pictures("P\n".into(), false, &["cdn.shop.example".into()], &[]), "P\n", "the app's hosts: pictures from the conversation");
        let photos = with_pictures("P\n".into(), true, &[], &[]);
        assert!(photos.starts_with("P\nPhotos: ") && photos.contains("](find)"), "{photos}");
        let own = with_pictures("P\n".into(), false, &[], &[("3".into(), "Blue mug".into()), ("g-1".into(), String::new())]);
        assert!(own.starts_with("P\nThe app's own pictures") && !own.contains("find") && own.ends_with("- img:3: Blue mug\n- img:g-1\n"), "{own}");
        assert!(with_pictures("P\n".into(), true, &[], &[("3".into(), String::new())]).contains("ask for a photo with find only for what none of these shows"));
    }

    #[test]
    fn our_prompt_goes_first_and_the_apps_messages_follow_unchanged() {
        let msgs = vec![json!({"role": "system", "content": "You help with invoices."}), json!({"role": "user", "content": "Show March"})];
        let c = Call::chat("m", "PROMPT", &msgs, Map::new()).unwrap();
        assert_eq!(c.messages[0], json!({"role": "system", "content": "PROMPT"}));
        assert_eq!(&c.messages[1..], &msgs[..]);
        assert!(Call::chat("m", "P", &[json!({"role": "robot", "content": "x"})], Map::new()).is_err());
    }

    #[test]
    fn an_agui_conversation_becomes_chat_messages() {
        let msgs = vec![
            json!({"id": "u1", "role": "user", "content": [{"type": "text", "text": "What's this?"}, {"type": "binary", "mimeType": "image/png", "data": "iVBO"}, {"type": "binary", "mimeType": "application/pdf", "url": "https://x/a.pdf", "filename": "a.pdf"}]}),
            json!({"id": "a1", "role": "assistant", "content": "Looking", "toolCalls": [{"id": "c1", "type": "function", "function": {"name": "lookup", "arguments": "{}"}}]}),
            json!({"id": "t1", "role": "tool", "toolCallId": "c1", "content": "found"}),
            json!({"id": "x1", "role": "activity", "activityType": "progress", "content": {"pct": 50}}),
            json!({"id": "u2", "role": "user", "content": "Thanks"}),
        ];
        let c = Call::agui("m", "PROMPT", &msgs).unwrap();
        assert_eq!(c.messages.len(), 5, "the activity message stays with the app");
        assert_eq!(c.messages[1]["content"][1], json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,iVBO"}}));
        assert_eq!(c.messages[1]["content"][2], json!({"type": "file", "file": {"filename": "a.pdf", "file_data": "https://x/a.pdf"}}));
        assert_eq!(c.messages[2]["tool_calls"][0]["function"]["name"], "lookup");
        assert_eq!(c.messages[3], json!({"role": "tool", "tool_call_id": "c1", "content": "found"}));
        assert_eq!(c.messages[4], json!({"role": "user", "content": "Thanks"}));
        assert!(Call::agui("m", "P", &[json!({"role": "user", "content": [{"type": "binary", "mimeType": "image/png"}]})]).is_err());
        assert!(Call::agui("m", "P", &[json!({"role": "tool", "content": "x"})]).is_err());
    }
}
