//! Parsing YouTube Music `account_menu` payloads for profile identity,
//! channel ID, subscription plan classification, and auth URL query hints.

use serde_json::Value;
#[cfg(any(not(target_os = "android"), test))]
use tauri::Url;

#[cfg(any(not(target_os = "android"), test))]
use super::cookies::is_trusted_auth_navigation;
use super::{Plan, Session};

fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m
            .get(key)
            .or_else(|| m.values().find_map(|x| find_key(x, key))),
        Value::Array(a) => a.iter().find_map(|x| find_key(x, key)),
        _ => None,
    }
}

fn collect_strings<'a>(v: &'a Value, keys: &[&str], out: &mut Vec<&'a str>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                match x.as_str() {
                    Some(s) if keys.contains(&k.as_str()) => out.push(s),
                    _ => collect_strings(x, keys, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_strings(x, keys, out)),
        _ => {}
    }
}

pub(super) fn account_identity(menu: &Value) -> (String, Option<String>) {
    let Some(h) = find_key(menu, "activeAccountHeaderRenderer") else {
        return (String::new(), None);
    };
    let name = h
        .pointer("/accountName/runs/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let avatar = h
        .pointer("/accountPhoto/thumbnails")
        .and_then(Value::as_array)
        .and_then(|t| t.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    (name, avatar)
}

fn channel_id(value: Option<&Value>) -> Option<String> {
    let id = value.and_then(Value::as_str)?;
    (id.len() == 24
        && id.starts_with("UC")
        && id
            .bytes()
            .skip(2)
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
    .then(|| id.to_owned())
}

fn account_channel_id(menu: &Value) -> Option<String> {
    fn own_channel_item(value: &Value) -> Option<String> {
        match value {
            Value::Object(object) => {
                for renderer in [
                    "compactLinkRenderer",
                    "menuNavigationItemRenderer",
                    "accountItemRenderer",
                ] {
                    if let Some(item) = object.get(renderer) {
                        let is_channel = item.pointer("/icon/iconType").and_then(Value::as_str)
                            == Some("ACCOUNT_BOX");
                        let switches_identity = item
                            .pointer("/serviceEndpoint/selectActiveIdentityEndpoint")
                            .is_some()
                            || item.get("isSelected").and_then(Value::as_bool) == Some(false);
                        if is_channel && !switches_identity {
                            if let Some(id) = channel_id(
                                item.pointer("/navigationEndpoint/browseEndpoint/browseId"),
                            ) {
                                return Some(id);
                            }
                        }
                    }
                }
                object.values().find_map(own_channel_item)
            }
            Value::Array(items) => items.iter().find_map(own_channel_item),
            _ => None,
        }
    }

    if let Some(id) = own_channel_item(menu) {
        return Some(id);
    }
    let header = find_key(menu, "activeAccountHeaderRenderer")?;
    channel_id(header.get("channelId"))
        .or_else(|| channel_id(header.pointer("/navigationEndpoint/browseEndpoint/browseId")))
        .or_else(|| {
            ["accountName", "channelHandle"].iter().find_map(|field| {
                header
                    .get(field)?
                    .get("runs")?
                    .as_array()?
                    .iter()
                    .find_map(|run| {
                        channel_id(run.pointer("/navigationEndpoint/browseEndpoint/browseId"))
                    })
            })
        })
}

pub(super) fn apply_channel_metadata(
    session: &mut Session,
    menu: &Value,
    identity: &(String, Option<String>, String),
) {
    if session.signed_in
        && session.authuser == identity.0
        && session.page_id == identity.1
        && session.sapisid == identity.2
    {
        session.channel_id = account_channel_id(menu);
    }
}

pub(super) fn classify_plan(menu: &Value) -> (Plan, Vec<String>) {
    let mut raw = Vec::new();
    collect_strings(menu, &["url", "browseId", "link"], &mut raw);
    let links: Vec<String> = raw.iter().map(|s| decode(s).to_lowercase()).collect();
    let has = |needles: &[&str]| links.iter().any(|l| needles.iter().any(|n| l.contains(n)));
    let plan = if has(&[
        "paid_memberships",
        "premium/benefits",
        "premium/manage",
        "de_cancellation",
    ]) {
        Plan::Premium
    } else if has(&[
        "musicpremium",
        "spunlimited",
        "youtube.com/premium",
        "premium/offers",
    ]) {
        Plan::Free
    } else {
        Plan::Unknown
    };
    let seen = links
        .iter()
        .filter(|l| {
            l.contains("premium")
                || l.contains("member")
                || l.contains("unlimited")
                || l.contains("cancellation")
        })
        .map(|l| {
            l.split(['?', '#'])
                .next()
                .unwrap_or("")
                .chars()
                .take(80)
                .collect::<String>()
        })
        .collect();
    (plan, seen)
}

fn decode(s: &str) -> String {
    s.replace("%2F", "/")
        .replace("%2f", "/")
        .replace("%3A", ":")
        .replace("%3a", ":")
}

#[cfg(any(not(target_os = "android"), test))]
pub(super) fn extract_authuser_from_url(url: &Url) -> (Option<String>, Option<String>) {
    if !is_trusted_auth_navigation(url) {
        return (None, None);
    }
    let mut user = None;
    let mut page = None;
    if let Some((_, v)) = url.query_pairs().find(|(k, _)| k == "authuser") {
        if !v.is_empty() {
            user = Some(v.to_string());
        }
    }
    if user.is_none() {
        let path = url.path();
        for prefix in ["/u/", "/b/"] {
            if let Some(rest) = path.strip_prefix(prefix) {
                let segment = rest.split('/').next().unwrap_or("");
                if !segment.is_empty() && segment.chars().all(|c| c.is_ascii_digit()) {
                    user = Some(segment.to_string());
                    break;
                }
            }
        }
    }
    if let Some((_, v)) = url.query_pairs().find(|(k, _)| k == "pageId") {
        if !v.is_empty() {
            page = Some(v.to_string());
        }
    }
    (user, page)
}
