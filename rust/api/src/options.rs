//! The options every endpoint takes, in one shape wherever they ride: the
//! `morphscreen` object of a chat completion, an AG-UI run's
//! `forwardedProps`, the body of a render.
//!
//!   packs        ["data", "commerce"]          the core's packs to add: every one ("all") unless
//!                                               named, [] for the core alone
//!   components   [{"name": "crm", ...}, ...]   the app's own packs (pack JSON, spec/packs/*.json's shape)
//!   image_hosts  ["cdn.example.com"]            where the HTML's pictures may load from, besides our media origin
//!   output       what comes back; each endpoint has its own choices
//!   repair       false turns off repair and the fresh try for a blank answer (on by default)

use crate::Failure;
use serde_json::{Map, Value};

/// How many packs, and how much of the app's own, one request may name.
const MAX_PACKS: usize = 16;
const MAX_COMPONENTS: usize = 256 << 10;

pub struct Options {
    pub packs: Vec<String>,
    /// The app's own packs, each as JSON text.
    pub components: Vec<String>,
    pub image_hosts: Vec<String>,
    pub output: &'static str,
    pub repair: bool,
}

fn names(v: Option<&Value>, at: &str, what: &str) -> Result<Vec<String>, Failure> {
    match v {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) if a.len() <= MAX_PACKS => a
            .iter()
            .map(|p| p.as_str().filter(|s| !s.is_empty() && s.len() <= 200).map(String::from))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| Failure::bad("invalid_options", format!("{at} is a list of {what}"))),
        _ => Err(Failure::bad("invalid_options", format!("{at} is a list of at most {MAX_PACKS} {what}"))),
    }
}

impl Options {
    /// Reads the options from `o` (named `at` in errors). `outputs` are the
    /// endpoint's choices, the first the default.
    pub fn read(o: Option<&Map<String, Value>>, at: &str, outputs: &[&'static str]) -> Result<Options, Failure> {
        let get = |k: &str| o.and_then(|o| o.get(k));
        let key = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
        let packs = match get("packs") {
            None | Some(Value::Null) => vec![String::from(morphscreen_core::catalog::ALL)],
            p => names(p, &key("packs"), "pack names")?,
        };
        let image_hosts = names(get("image_hosts"), &key("image_hosts"), "hosts")?;
        let components = match get("components") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) if a.len() <= MAX_PACKS && a.iter().all(Value::is_object) => a.iter().map(|p| p.to_string()).collect(),
            _ => return Err(Failure::bad("invalid_options", format!("{} is a list of at most {MAX_PACKS} packs, each a JSON object", key("components")))),
        };
        if components.iter().map(String::len).sum::<usize>() > MAX_COMPONENTS {
            return Err(Failure::bad("invalid_options", format!("{} is over {} KB", key("components"), MAX_COMPONENTS >> 10)));
        }
        let output = match get("output") {
            None | Some(Value::Null) => outputs[0],
            Some(Value::String(s)) => *outputs.iter().find(|o| **o == s.as_str()).ok_or_else(|| Failure::bad("invalid_options", format!("{} is one of {}", key("output"), outputs.join(", "))))?,
            _ => return Err(Failure::bad("invalid_options", format!("{} is one of {}", key("output"), outputs.join(", ")))),
        };
        let repair = match get("repair") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(b)) => *b,
            _ => return Err(Failure::bad("invalid_options", format!("{} is true or false", key("repair")))),
        };
        Ok(Options { packs, components, image_hosts, output, repair })
    }
}
