//! The page's problems in the app's log (`js/webview-log.js`), checked here: the page is not trusted, so this side, not the
//! script, is the allowlist (logging guideline section 8). The page sends a structured entry; only what is listed below is
//! written, as a line of ours with target `webview` that this side renders, and anything else is dropped and counted, its
//! content never logged.
//!
//! Allowed: the level (`warn`, `error`), the source (`console`, `uncaught`, `rejection`), at most [`MAX_ITEMS`] items, each a
//! string (as `[string]`, never its text), a number, a boolean, null or undefined, or an object's `name`, `code` and `key`
//! (`name` as `...Error` or `...Exception`, `code` and `key` as a dotted code such as `voice.failure.model`, else `invalid`) and first stack frame (file name `[A-Za-z0-9._-]{1,64}`, line, column).
//! Besides those, an object may carry the structured reason of a call's end or of a machine that could not be reached, each field
//! from a closed grammar (else `invalid`): `step` (`locate`, `admission`, `socket`, `pairing`), `fp` (the first hex digits of the
//! machine's fingerprint) and `routes`, at most [`MAX_ROUTES`] of {`kind` (`loopback`, `lan`, `public`, `local_host`,
//! `same_origin`), `why` (the failure code, `[a-z0-9_]{1,32}`), `status`, `addr` (an IP literal or `localhost` with its port, written only
//! for a loopback or LAN route: a public host name is never written)}.
//! No other field, no free text. At most [`MAX_PER_WINDOW`] entries per [`WINDOW`]; the rest are counted.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;
use sidevoice_shared::error::SharedError;
use tauri::{Runtime, State, Webview};

use crate::Callers;

/// The target of every line this module writes. Only our own targets may reach the crash ring buffer, the mobile system log
/// and the handled-error events, and each of those must exclude or include this one by name: a line of the page's, even a
/// checked one, must not be written under any other (a test keeps every call here to it).
const TARGET: &str = sidevoice_shared::logging::WEBVIEW_TARGET;
const MAX_ITEMS: usize = 16;
const MAX_ROUTES: usize = 8;
/// The most a rendered detail holds, in bytes; the rest is cut and marked.
const MAX_DETAIL: usize = 1024;
const MAX_PER_WINDOW: u32 = 50;
const WINDOW: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Level {
    Warn,
    Error,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    Console,
    Uncaught,
    Rejection,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    file: String,
    line: u32,
    column: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    kind: String,
    why: String,
    status: Option<u16>,
    addr: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Item {
    String {},
    Number {
        value: f64,
    },
    Bool {
        value: bool,
    },
    Null {},
    Undefined {},
    Other {},
    Object {
        name: Option<String>,
        code: Option<String>,
        key: Option<String>,
        at: Option<Frame>,
        step: Option<String>,
        fp: Option<String>,
        routes: Option<Vec<Route>>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    level: Level,
    source: Source,
    items: Vec<Item>,
    at: Option<Frame>,
}

/// A line to write: the level (`true` for error), the source and the rendered detail.
#[derive(Debug, PartialEq)]
pub(crate) struct Line {
    pub error: bool,
    pub source: &'static str,
    pub detail: String,
}

/// `[A-Za-z0-9._-]{1,64}`, else `invalid`: a file name.
fn token(value: &str) -> &str {
    let ok = (1..=64).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if ok {
        value
    } else {
        "invalid"
    }
}

/// `[A-Za-z]{1,40}(Error|Exception)`, else `invalid`.
fn name(value: &str) -> &str {
    let stem = value.strip_suffix("Error").or_else(|| value.strip_suffix("Exception"));
    let ok = stem.is_some_and(|stem| (1..=40).contains(&stem.len()) && stem.bytes().all(|b| b.is_ascii_alphabetic()));
    if ok {
        value
    } else {
        "invalid"
    }
}

/// A dotted code, as the page's script allows (else `invalid`): `voice.failure.model` (a lowercase word of up to 32
/// characters, then two to four parts), or one of ours under `voice`, `core`, `engine`, `app` or `call` (one to four
/// parts after it). Parts are `[a-z0-9_]{1,32}`.
fn code(value: &str) -> &str {
    let part = |p: &str| {
        (1..=32).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    let mut parts = value.split('.');
    let first = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    let dotted = first.starts_with(|c: char| c.is_ascii_lowercase()) && part(first) && (2..=4).contains(&rest.len());
    let ours = ["voice", "core", "engine", "app", "call"].contains(&first) && (1..=4).contains(&rest.len());
    if (dotted || ours) && rest.iter().all(|p| part(p)) {
        value
    } else {
        "invalid"
    }
}

/// One of `allowed`, else `invalid`.
fn one_of<'a>(value: &'a str, allowed: &[&str]) -> &'a str {
    if allowed.contains(&value) {
        value
    } else {
        "invalid"
    }
}

const STEPS: [&str; 4] = ["locate", "admission", "socket", "pairing"];
const KINDS: [&str; 5] = ["loopback", "lan", "public", "local_host", "same_origin"];

/// `[0-9a-f]{4,16}`, else `invalid`: the first digits of a fingerprint.
fn fingerprint(value: &str) -> &str {
    if (4..=16).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        value
    } else {
        "invalid"
    }
}

/// `[a-z0-9_]{1,32}`, else `invalid`: why a route failed.
fn why(value: &str) -> &str {
    if (1..=32).contains(&value.len())
        && value.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        value
    } else {
        "invalid"
    }
}

/// An IPv4 or bracketed IPv6 literal, or `localhost`, with an optional port (`127.0.0.1:18779`): nothing that can be a name.
fn address(value: &str) -> Option<&str> {
    let host = value.strip_prefix("localhost").filter(|rest| rest.is_empty() || rest.starts_with(':')).is_some();
    let literal = value.bytes().all(|b| b.is_ascii_digit() || b".:[]".contains(&b) || (b'a'..=b'f').contains(&b));
    ((1..=53).contains(&value.len()) && (host || literal)).then_some(value)
}

/// `kind[@addr]=why[/status]`: the address only for a route on this computer or its network.
fn route(route: &Route) -> String {
    let kind = one_of(&route.kind, &KINDS);
    let addr = route
        .addr
        .as_deref()
        .and_then(address)
        .filter(|_| kind == "loopback" || kind == "lan")
        .map(|a| format!("@{a}"))
        .unwrap_or_default();
    let status = route.status.filter(|s| (100..=599).contains(s)).map(|s| format!("/{s}")).unwrap_or_default();
    format!("{kind}{addr}={}{status}", why(&route.why))
}

/// A number as compactly as it reads: an integer below 1e15 as it is, anything else in exponent form.
fn number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        value.to_string()
    } else {
        format!("{value:e}")
    }
}

fn frame(at: &Frame) -> String {
    let column = at.column.map(|c| format!(":{c}")).unwrap_or_default();
    format!("{}:{}{column}", token(&at.file), at.line)
}

fn item(item: &Item) -> String {
    match item {
        Item::String {} => "[string]".into(),
        Item::Number { value } => number(*value),
        Item::Bool { value } => value.to_string(),
        Item::Null {} => "null".into(),
        Item::Undefined {} => "undefined".into(),
        Item::Other {} => "[other]".into(),
        Item::Object { name: n, code: c, key: k, at, step, fp, routes } => {
            let mut parts = Vec::new();
            for (field, value, valid) in [("name", n, name as fn(&str) -> &str), ("code", c, code), ("key", k, code)] {
                if let Some(value) = value {
                    parts.push(format!("{field}={}", valid(value)));
                }
            }
            if let Some(step) = step {
                parts.push(format!("step={}", one_of(step, &STEPS)));
            }
            if let Some(fp) = fp {
                parts.push(format!("fp={}", fingerprint(fp)));
            }
            if let Some(routes) = routes {
                parts.push(format!(
                    "routes=[{}]",
                    routes.iter().take(MAX_ROUTES).map(route).collect::<Vec<_>>().join(",")
                ));
            }
            if let Some(at) = at {
                parts.push(format!("at={}", frame(at)));
            }
            if parts.is_empty() {
                "[object]".into()
            } else {
                format!("{{{}}}", parts.join(" "))
            }
        }
    }
}

/// A page failure the app reports as a handled error (crash reports), by what its object says: a call that ended for a reason
/// that is not the person's (`call.ended.*`, but not `user`, `idle`, `forgotten` or `switch_machine`, which are choices) or a
/// machine that could not be located. The type is one of the shared crate's own codes; the summary has the step and each route's kind
/// and failure code, never an address, a host name, a fingerprint or a status that is not a number.
#[derive(Debug, PartialEq)]
pub(crate) struct Report {
    pub error: SharedError,
    pub detail: String,
}

fn report(entry: &Entry) -> Option<Report> {
    entry.items.iter().find_map(|item| {
        let Item::Object { code: Some(code), step, routes, .. } = item else { return None };
        let error = match code.as_str() {
            "call.ended.refused" => SharedError::WebCallEndedRefused,
            "call.ended.room_full" => SharedError::WebCallEndedRoomFull,
            "call.ended.pairing_revoked" => SharedError::WebCallEndedPairingRevoked,
            "call.ended.unreachable" => SharedError::WebCallEndedUnreachable,
            "call.ended.join_failed" => SharedError::WebCallEndedJoinFailed,
            "call.ended.move_failed" => SharedError::WebCallEndedMoveFailed,
            "call.ended.unknown" => SharedError::WebCallEndedUnknown,
            "app.reach.locate_failed" => SharedError::WebReachLocateFailed,
            _ => return None,
        };
        let mut parts = Vec::new();
        if let Some(step) = step {
            parts.push(format!("step={}", one_of(step, &STEPS)));
        }
        let routes = routes.iter().flatten().take(MAX_ROUTES);
        let routes: Vec<String> = routes
            .map(|r| {
                let status = r.status.filter(|s| (100..=599).contains(s)).map(|s| format!("/{s}")).unwrap_or_default();
                format!("{}:{}{status}", one_of(&r.kind, &KINDS), why(&r.why))
            })
            .collect();
        if !routes.is_empty() {
            parts.push(format!("routes={}", routes.join(",")));
        }
        Some(Report { error, detail: parts.join(" ") })
    })
}

/// The line an entry makes, or `None` when it is not exactly what is allowed.
#[cfg_attr(not(test), allow(dead_code))]
fn render(entry: Value) -> Option<Line> {
    render_entry(&serde_json::from_value(entry).ok()?)
}

fn render_entry(entry: &Entry) -> Option<Line> {
    if entry.items.len() > MAX_ITEMS {
        return None;
    }
    let mut detail = entry.items.iter().map(item).collect::<Vec<_>>().join(" ");
    if let Some(at) = &entry.at {
        detail.push_str(&format!(" at {}", frame(at)));
    }
    if detail.len() > MAX_DETAIL {
        // Every part is ASCII, so any index is a character boundary.
        detail.truncate(MAX_DETAIL);
        detail.push_str("[truncated]");
    }
    let source = match entry.source {
        Source::Console => "console",
        Source::Uncaught => "uncaught",
        Source::Rejection => "rejection",
    };
    Some(Line { error: matches!(entry.level, Level::Error), source, detail })
}

/// The rate of entries, and how many were dropped (refused or over the rate) since the last report.
#[derive(Default)]
pub struct Limiter {
    rate: Mutex<(Option<Instant>, u32, u32)>,
    /// How many times each reported type was seen in this run.
    seen: Mutex<HashMap<&'static str, u64>>,
}

/// What one entry makes: the dropped count of the window that just ended, if any, and the line to write.
#[derive(Debug, PartialEq)]
pub(crate) struct Outcome {
    pub lost: u32,
    pub line: Option<Line>,
    /// The handled error this entry is, and how many times its type was seen in this run (this one included).
    pub report: Option<(Report, u64)>,
}

impl Limiter {
    pub(crate) fn handle(&self, now: Instant, entry: Value) -> Outcome {
        let mut state = self.rate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let (start, sent, dropped) = &mut *state;
        let mut lost = 0;
        if start.is_none_or(|start| now.duration_since(start) > WINDOW) {
            lost = std::mem::take(dropped);
            *start = Some(now);
            *sent = 0;
        }
        let parsed = serde_json::from_value::<Entry>(entry).ok();
        let line = if *sent >= MAX_PER_WINDOW { None } else { parsed.as_ref().and_then(render_entry) };
        if line.is_some() {
            *sent += 1;
        } else {
            *dropped += 1;
        }
        let report = parsed.as_ref().filter(|_| line.is_some()).and_then(report).map(|report| {
            let mut seen = self.seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let count = seen.entry(report.error.code()).or_insert(0);
            *count += 1;
            (report, *count)
        });
        Outcome { lost, line, report }
    }
}

/// One of the page's problems for the app's log (the log script). Same caller rule as the voice commands. What is not
/// allowed is dropped without an answer that tells the page why.
#[tauri::command]
pub fn webview_log<R: Runtime>(
    webview: Webview<R>,
    callers: State<'_, Callers<R>>,
    limiter: State<'_, Limiter>,
    entry: Value,
) -> Result<(), String> {
    callers.check(&webview)?;
    let outcome = limiter.handle(Instant::now(), entry);
    if outcome.lost > 0 {
        tracing::warn!(target: TARGET, dropped = outcome.lost, "the page's log entries were dropped (refused or too many)");
    }
    if let Some(Line { error, source, detail }) = outcome.line {
        if error {
            tracing::error!(target: TARGET, source, detail = %detail, "the page reported a problem");
        } else {
            tracing::warn!(target: TARGET, source, detail = %detail, "the page reported a problem");
        }
    }
    if let Some((Report { error, detail }, count)) = outcome.report {
        crate::web_failure::report(error, count, &detail);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn line(entry: Value) -> Option<String> {
        render(entry).map(|l| format!("{} {} {}", if l.error { "error" } else { "warn" }, l.source, l.detail))
    }

    #[test]
    fn an_allowed_entry_is_written_as_rendered_here() {
        let entry = json!({
            "level": "error", "source": "console",
            "items": [
                { "kind": "string" }, { "kind": "number", "value": 3 }, { "kind": "bool", "value": true },
                { "kind": "object", "code": "voice.failure.model", "at": { "file": "app.js", "line": 4, "column": 9 } }
            ]
        });
        assert_eq!(line(entry).unwrap(), "error console [string] 3 true {code=voice.failure.model at=app.js:4:9}");
    }

    #[test]
    fn what_is_not_listed_is_dropped() {
        for entry in [
            json!({ "level": "info", "source": "console", "items": [] }),
            json!({ "level": "warn", "source": "page", "items": [] }),
            json!({ "level": "warn", "source": "console", "items": [], "message": "text" }),
            json!({ "level": "warn", "source": "console", "items": [{ "kind": "string", "value": "text" }] }),
            json!({ "level": "warn", "source": "console", "items": [{ "kind": "object", "message": "text" }] }),
            json!({ "level": "warn", "source": "console", "items": [{ "kind": "number", "value": "text" }] }),
            json!({ "level": "warn", "source": "console", "items": vec![json!({ "kind": "null" }); MAX_ITEMS + 1] }),
            json!("free text"),
            json!(null),
        ] {
            assert_eq!(line(entry.clone()), None, "{entry}");
        }
    }

    #[test]
    fn a_name_code_key_or_file_outside_the_grammar_is_invalid_and_never_written() {
        let hostile = "canary words 7f3a\nforged line";
        let long = "a".repeat(65);
        let entry = json!({
            "level": "warn", "source": "uncaught", "items": [
                { "kind": "object", "name": hostile, "code": long, "key": "" }
            ],
            "at": { "file": "/home/canary-user-7f3a/x.js", "line": 1 }
        });
        let written = line(entry).unwrap();
        assert_eq!(written, "warn uncaught {name=invalid code=invalid key=invalid} at invalid:1");
        assert!(!written.contains("canary"));
    }

    #[test]
    fn a_code_key_or_name_that_is_not_the_pages_grammar_is_invalid() {
        let entry = |field: &str, value: &str| json!({ "level": "warn", "source": "console", "items": [{ "kind": "object", field: value }] });
        for (field, value) in [
            ("code", "K7Q2-9XPD"),
            ("key", "KeyA"),
            ("code", "a.b"),
            ("name", "Error"),
            ("name", "NotAnError "),
            ("name", "T1Error"),
        ] {
            assert_eq!(
                line(entry(field, value)).unwrap(),
                format!("warn console {{{field}=invalid}}"),
                "{field} {value}"
            );
        }
        assert_eq!(line(entry("code", "core.refused")).unwrap(), "warn console {code=core.refused}");
        assert_eq!(line(entry("name", "AbortError")).unwrap(), "warn console {name=AbortError}");
    }

    #[test]
    fn a_detail_is_capped_and_numbers_are_compact() {
        let items = vec![json!({ "kind": "number", "value": 1e308 }); MAX_ITEMS];
        let written = render(json!({ "level": "warn", "source": "console", "items": items })).unwrap().detail;
        assert!(written.starts_with("1e308 1e308"), "{written}");
        assert!(written.len() < MAX_DETAIL);
        assert_eq!(number(3.0), "3");
        assert_eq!(number(0.1), "1e-1");
        let many = vec![
            json!({ "kind": "object", "name": "a".repeat(40) + "Exception", "code": "voice.failure.model" });
            MAX_ITEMS
        ];
        let cut = render(json!({ "level": "warn", "source": "console", "items": many })).unwrap().detail;
        assert_eq!(cut.len(), MAX_DETAIL + "[truncated]".len());
        assert!(cut.ends_with("[truncated]"));
    }

    #[test]
    fn every_line_this_module_writes_has_the_webview_target() {
        let source = include_str!("webview_log.rs").replace("\r\n", "\n");
        let code = source.split("#[cfg(test)]").next().unwrap();
        let calls = code.matches("tracing::").count();
        assert!(calls >= 3);
        assert_eq!(code.matches("target: TARGET").count(), calls, "a tracing call without the webview target");
        assert_eq!(TARGET, "webview");
    }

    fn failure() -> Value {
        json!({ "level": "warn", "source": "console", "items": [
            { "kind": "string" },
            { "kind": "object", "code": "call.ended.move_failed", "step": "locate", "fp": "0a1b2c3d", "routes": [
                { "kind": "loopback", "why": "timeout", "addr": "127.0.0.1:18779" },
                { "kind": "lan", "why": "refused", "addr": "192.168.1.20:8443" },
                { "kind": "public", "why": "http_status", "status": 503, "addr": "sidevoice.example.com" }
            ] }
        ] })
    }

    #[test]
    fn a_failure_is_written_with_its_step_machine_and_routes_and_a_public_host_is_not() {
        let written = line(failure()).unwrap();
        assert_eq!(
            written,
            "warn console [string] {code=call.ended.move_failed step=locate fp=0a1b2c3d routes=[loopback@127.0.0.1:18779=timeout,lan@192.168.1.20:8443=refused,public=http_status/503]}"
        );
        assert!(!written.contains("example"));
    }

    #[test]
    fn a_step_fingerprint_kind_reason_or_address_outside_the_grammar_is_invalid_and_never_written() {
        let entry = json!({ "level": "warn", "source": "console", "items": [
            { "kind": "object", "step": "canary words", "fp": "Canary-7F", "routes": [
                { "kind": "somewhere", "why": "canary words 7f3a", "addr": "canary-host.local" },
                { "kind": "lan", "why": "timeout", "status": 7, "addr": "canary-host.local" }
            ] }
        ] });
        let written = line(entry).unwrap();
        assert_eq!(written, "warn console {step=invalid fp=invalid routes=[invalid=invalid,lan=timeout]}");
    }

    #[test]
    fn a_call_end_that_is_not_the_persons_and_a_failed_locate_are_reported_with_counts_and_closed_words() {
        let limiter = Limiter::default();
        let now = Instant::now();
        let first = limiter.handle(now, failure()).report.unwrap();
        assert_eq!(first.0.error, SharedError::WebCallEndedMoveFailed);
        assert_eq!(first.0.detail, "step=locate routes=loopback:timeout,lan:refused,public:http_status/503");
        assert_eq!(first.1, 1);
        assert_eq!(limiter.handle(now, failure()).report.unwrap().1, 2);
        let locate = json!({ "level": "warn", "source": "console", "items": [
            { "kind": "object", "code": "app.reach.locate_failed", "step": "locate", "fp": "0a1b2c3d" }
        ] });
        let located = limiter.handle(now, locate).report.unwrap();
        assert_eq!(
            (located.0.error, located.0.detail.as_str(), located.1),
            (SharedError::WebReachLocateFailed, "step=locate", 1)
        );
        for code in [
            "call.ended.user",
            "call.ended.idle",
            "call.ended.forgotten",
            "call.ended.switch_machine",
            "app.reach.no_candidates",
            "core.refused",
        ] {
            let entry = json!({ "level": "warn", "source": "console", "items": [{ "kind": "object", "code": code }] });
            assert!(limiter.handle(now, entry).report.is_none(), "{code}");
        }
    }

    #[test]
    fn a_flood_is_dropped_and_counted_then_reported_once() {
        let limiter = Limiter::default();
        let ok = || json!({ "level": "warn", "source": "console", "items": [{ "kind": "null" }] });
        let start = Instant::now();
        for _ in 0..MAX_PER_WINDOW {
            assert!(limiter.handle(start, ok()).line.is_some());
        }
        assert_eq!(limiter.handle(start, ok()), Outcome { lost: 0, line: None, report: None });
        assert_eq!(limiter.handle(start, json!("refused")), Outcome { lost: 0, line: None, report: None });
        let later = limiter.handle(start + WINDOW + Duration::from_secs(1), ok());
        assert_eq!(later.lost, 2);
        assert!(later.line.is_some());
        assert_eq!(limiter.handle(start + WINDOW + Duration::from_secs(1), ok()).lost, 0);
    }
}
