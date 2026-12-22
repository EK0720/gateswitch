//! "A newer Claude model is available" for apps set up through this tool.
//!
//! Only suggests: nothing is written until the user clicks Switch. A newer model
//! means same gateway prefix, same family and same `[1m]` suffix with a higher
//! version, so Opus is only ever offered Opus and Fable only Fable.

use crate::probe::Status;
use crate::providers::Provider;
use serde::Serialize;
use std::path::{Path, PathBuf};

const FAMILIES: &[&str] = &["opus", "sonnet", "haiku", "fable"];

#[derive(Debug, Clone, PartialEq)]
struct Parsed<'a> {
    prefix: &'a str,
    family: &'a str,
    version: (u32, u32),
    dated: bool,
    one_m: bool,
}

/// `[prefix/]claude-<family>-<major>[-|.<minor>][-YYYYMMDD][[1m]]`. Anything else
/// (aliases such as `claude-opus`, `-thinking` variants, other vendors) is None.
fn parse(id: &str) -> Option<Parsed<'_>> {
    let (prefix, name) = match id.rfind('/') {
        Some(i) => id.split_at(i + 1),
        None => ("", id),
    };
    let (name, one_m) = match name.strip_suffix("[1m]") {
        Some(n) => (n, true),
        None => (name, false),
    };
    let (family, version) = name.strip_prefix("claude-")?.split_once('-')?;
    if !FAMILIES.contains(&family) {
        return None;
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts: Vec<&str> = version.split(['-', '.']).collect();
    if !parts.iter().all(|p| digits(p)) {
        return None;
    }
    let dated = parts.last().is_some_and(|p| p.len() == 8);
    if dated {
        parts.pop();
    }
    let num = |s: &str| if s.len() <= 3 { s.parse::<u32>().ok() } else { None };
    let version = match parts[..] {
        [major] => (num(major)?, 0),
        [major, minor] => (num(major)?, num(minor)?),
        _ => return None,
    };
    Some(Parsed { prefix, family, version, dated, one_m })
}

/// "Opus 5.6" for `cc/claude-opus-5-6`; the id itself when it is not a versioned Claude id.
pub fn label(id: &str) -> String {
    let Some(p) = parse(id) else { return id.into() };
    let family = p.family[..1].to_uppercase() + &p.family[1..];
    let version = if p.version.1 == 0 { p.version.0.to_string() } else { format!("{}.{}", p.version.0, p.version.1) };
    format!("{family} {version}{}", if p.one_m { " · 1M" } else { "" })
}

/// Newest model of the same line as `current`, if it is newer. Models the
/// gateway already answered "not found" for are ignored.
pub fn newest(p: &Provider, current: &str) -> Option<String> {
    let cur = parse(current)?;
    p.models
        .iter()
        .filter(|m| p.probes.get(*m).map(|r| r.status) != Some(Status::Missing))
        .filter_map(|m| parse(m).map(|v| (m, v)))
        .filter(|(_, v)| v.prefix == cur.prefix && v.family == cur.family && v.one_m == cur.one_m && v.version > cur.version)
        // Same version twice: prefer the id without a date.
        .max_by_key(|(_, v)| (v.version, !v.dated))
        .map(|(m, _)| m.clone())
}

/// An app set up through this tool, with the saved gateway it uses.
#[derive(Debug, Clone)]
pub struct Link {
    pub app: &'static str,
    pub provider: Provider,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Offer {
    pub app: String,
    pub provider_id: String,
    pub provider_name: String,
    pub from: String,
    pub to: String,
    pub from_label: String,
    pub to_label: String,
}

fn skip_key(app: &str, provider_id: &str, to: &str) -> String {
    format!("{app}|{provider_id}|{to}")
}

pub fn offer(link: &Link, skipped: &[String]) -> Option<Offer> {
    // Codex runs GPT lines whose variants (sol, astra, mini) are not versions of one another.
    if link.app == "codex" {
        return None;
    }
    let to = newest(&link.provider, &link.model)?;
    if skipped.contains(&skip_key(link.app, &link.provider.id, &to)) {
        return None;
    }
    Some(Offer {
        app: link.app.into(),
        provider_id: link.provider.id.clone(),
        provider_name: link.provider.name.clone(),
        from_label: label(&link.model),
        to_label: label(&to),
        from: link.model.clone(),
        to,
    })
}

fn skips_path(data: &Path) -> PathBuf {
    data.join("skipped-models.json")
}

pub fn skipped(data: &Path) -> Vec<String> {
    std::fs::read(skips_path(data)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Never offer `to` for this app again. A later version is offered as usual.
pub fn skip(data: &Path, app: &str, provider_id: &str, to: &str) -> Result<(), String> {
    let mut list = skipped(data);
    let key = skip_key(app, provider_id, to);
    if !list.contains(&key) {
        list.push(key);
    }
    let bytes = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
    crate::store::atomic_write(&skips_path(data), &bytes)
}

/// Saved gateway with this URL whose stored key is the one the app uses. The key
/// matters: two gateways may share a URL.
pub fn match_provider<'a>(saved: &'a [Provider], base_url: &str, key: &str, key_of: &dyn Fn(&str) -> Option<String>) -> Option<&'a Provider> {
    if base_url.is_empty() || key.trim().is_empty() {
        return None;
    }
    let root = crate::claude::base_root(base_url);
    saved.iter().find(|p| crate::claude::base_root(&p.base_url) == root && key_of(&p.id).as_deref().map(str::trim) == Some(key.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::Probe;

    fn gw(models: &[&str]) -> Provider {
        let mut p: Provider = serde_json::from_value(serde_json::json!({ "id": "gw", "name": "GW", "base_url": "https://x.dev/v1" })).unwrap();
        p.models = models.iter().map(|s| s.to_string()).collect();
        p
    }
    fn up(models: &[&str], cur: &str) -> Option<String> {
        newest(&gw(models), cur)
    }

    #[test]
    fn newest_stays_in_the_same_line() {
        let list = ["cc/claude-opus-5-5", "cc/claude-fable-5", "cc/claude-fable-5-2", "cc/claude-haiku-4-5-20251001", "cc/claude-haiku-5-5", "claude-opus", "gpt-6"];
        // The gateway does not list Opus 5.6 yet: nothing to offer until it is added by hand.
        assert_eq!(up(&list, "cc/claude-opus-5-5"), None);
        let mut more = list.to_vec();
        more.push("cc/claude-opus-5-6");
        assert_eq!(up(&more, "cc/claude-opus-5-5").as_deref(), Some("cc/claude-opus-5-6"));
        assert_eq!(up(&more, "cc/claude-fable-5").as_deref(), Some("cc/claude-fable-5-2"));
        assert_eq!(up(&more, "cc/claude-haiku-4-5-20251001").as_deref(), Some("cc/claude-haiku-5-5"));
        // Never down, never another prefix, never from an alias or another vendor.
        assert_eq!(up(&more, "cc/claude-opus-5-6"), None);
        assert_eq!(up(&more, "claude-opus-5-5"), None);
        assert_eq!(up(&more, "claude-opus"), None);
        assert_eq!(up(&more, "opus"), None);
        assert_eq!(up(&more, "gpt-6"), None);
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(up(&["claude-opus-5-10", "claude-opus-5-9"], "claude-opus-5-9").as_deref(), Some("claude-opus-5-10"));
        assert_eq!(up(&["claude-opus-5.6"], "claude-opus-5-5").as_deref(), Some("claude-opus-5.6"));
        assert_eq!(up(&["claude-opus-6"], "claude-opus-5-9").as_deref(), Some("claude-opus-6"));
        // A date is not a version; the undated id wins a tie.
        assert_eq!(up(&["claude-opus-4-20250514"], "claude-opus-4-5"), None);
        assert_eq!(up(&["claude-opus-5-6-20261201", "claude-opus-5-6"], "claude-opus-5-5").as_deref(), Some("claude-opus-5-6"));
        // [1m] stays [1m]; unknown variants are left alone.
        assert_eq!(up(&["claude-opus-5-6"], "claude-opus-5-5[1m]"), None);
        assert_eq!(up(&["claude-opus-5-6[1m]"], "claude-opus-5-5[1m]").as_deref(), Some("claude-opus-5-6[1m]"));
        assert_eq!(up(&["claude-opus-5-6-thinking"], "claude-opus-5-5"), None);
        assert_eq!(label("cc/claude-opus-5-6[1m]"), "Opus 5.6 · 1M");
        assert_eq!(label("claude-fable-5"), "Fable 5");
        assert_eq!(label("claude-opus"), "claude-opus");
    }

    #[test]
    fn missing_and_skipped_models_are_not_offered() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = gw(&["claude-opus-5-5", "claude-opus-5-6"]);
        let link = |p: &Provider, app| Link { app, provider: p.clone(), model: "claude-opus-5-5".into() };
        let o = offer(&link(&p, "claude-code"), &[]).unwrap();
        assert_eq!((o.from_label.as_str(), o.to_label.as_str()), ("Opus 5.5", "Opus 5.6"));
        assert!(offer(&link(&p, "codex"), &[]).is_none());
        skip(dir.path(), "claude-code", "gw", "claude-opus-5-6").unwrap();
        assert!(offer(&link(&p, "claude-code"), &skipped(dir.path())).is_none());
        assert!(offer(&link(&p, "claude-desktop"), &skipped(dir.path())).is_some());
        p.models.push("claude-opus-5-7".into());
        assert_eq!(offer(&link(&p, "claude-code"), &skipped(dir.path())).unwrap().to, "claude-opus-5-7");
        p.probes.insert("claude-opus-5-7".into(), Probe { status: Status::Missing, latency_ms: None, message: String::new(), checked_at: String::new() });
        assert_eq!(newest(&p, "claude-opus-5-5").as_deref(), Some("claude-opus-5-6"));
    }

    #[test]
    fn provider_is_matched_by_url_and_key() {
        let (mut a, mut b) = (gw(&[]), gw(&[]));
        a.id = "a".into();
        b.id = "b".into();
        let saved = [a, b];
        let keys = |id: &str| Some(format!("key-{id}"));
        assert_eq!(match_provider(&saved, "https://x.dev", "key-b", &keys).unwrap().id, "b");
        assert!(match_provider(&saved, "https://x.dev", "other", &keys).is_none());
        assert!(match_provider(&saved, "https://y.dev", "key-a", &keys).is_none());
        assert!(match_provider(&saved, "", "", &|_| Some(String::new())).is_none());
    }
}
