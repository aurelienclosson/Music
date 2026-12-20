//! Pure JSON parsers for YouTube Music `account/account_menu` and `account/accounts_list`
//! payloads: Google Account full name (`Prénom Nom`), `@handle`, avatar URL, channel ID,
//! and subscription plan classification.
//!
//! Preserves 100% behavioral parity with `apps/desktop/shell/src/shared/auth/account.rs`.

use serde_json::Value;

use crate::sync::account_guard::SubscriptionPlan;

fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key).or_else(|| m.values().find_map(|x| find_key(x, key))),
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

fn text_from_runs_or_simple(v: &Value) -> Option<String> {
    if let Some(simple) = v.get("simpleText").and_then(Value::as_str) {
        return Some(simple.to_owned());
    }
    if let Some(runs) = v.get("runs").and_then(Value::as_array) {
        let joined: String = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .collect();
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    v.as_str().map(str::to_owned)
}

fn sanitize_google_full_name(raw: &str) -> Option<String> {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.starts_with('@') || trimmed.contains('@') {
        return None;
    }
    Some(trimmed.to_owned())
}

fn extract_google_header_name(header: &Value) -> Option<String> {
    header
        .get("name")
        .and_then(text_from_runs_or_simple)
        .and_then(|s| sanitize_google_full_name(&s))
}

fn subtree_has_selected_account(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            map.get("isSelected").and_then(Value::as_bool) == Some(true)
                || map.values().any(subtree_has_selected_account)
        }
        Value::Array(items) => items.iter().any(subtree_has_selected_account),
        _ => false,
    }
}

/// Extracts the signed-in user's Google Account full name (`Prénom Nom`) from an
/// `account/accounts_list` or `account/account_menu` payload via `googleAccountHeaderRenderer`,
/// rejecting `@handles` and email addresses.
pub fn google_account_full_name(payload: &Value) -> Option<String> {
    fn search_selected_section(value: &Value) -> Option<String> {
        match value {
            Value::Object(map) => {
                if let Some(section) = map.get("accountItemSectionRenderer") {
                    if subtree_has_selected_account(section) {
                        if let Some(found) = search_any(section) {
                            return Some(found);
                        }
                    }
                }
                map.values().find_map(search_selected_section)
            }
            Value::Array(items) => items.iter().find_map(search_selected_section),
            _ => None,
        }
    }

    fn search_any(value: &Value) -> Option<String> {
        match value {
            Value::Object(map) => {
                if let Some(name) = map.get("googleAccountHeaderRenderer").and_then(extract_google_header_name) {
                    return Some(name);
                }
                if let Some(name) = map
                    .get("accountItemSectionHeaderRenderer")
                    .and_then(|s| s.get("googleAccountHeaderRenderer"))
                    .and_then(extract_google_header_name)
                {
                    return Some(name);
                }
                map.values().find_map(search_any)
            }
            Value::Array(items) => items.iter().find_map(search_any),
            _ => None,
        }
    }

    search_selected_section(payload).or_else(|| search_any(payload))
}

/// Extracts `(account_name, avatar_url)` from `activeAccountHeaderRenderer`.
pub fn account_identity(menu: &Value) -> (String, Option<String>) {
    let Some(header) = find_key(menu, "activeAccountHeaderRenderer") else {
        return (String::new(), None);
    };
    let name = header
        .get("accountName")
        .and_then(text_from_runs_or_simple)
        .map(|s| s.chars().filter(|c| !c.is_control()).collect::<String>())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    let avatar = header
        .pointer("/accountPhoto/thumbnails")
        .and_then(Value::as_array)
        .and_then(|t| t.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://") && !u.chars().any(char::is_control))
        .map(str::to_owned);
    (name, avatar)
}

/// Extracts the YouTube `@handle` from `activeAccountHeaderRenderer.channelHandle`, if present.
pub fn account_handle(menu: &Value) -> Option<String> {
    let header = find_key(menu, "activeAccountHeaderRenderer")?;
    let raw = header.get("channelHandle").and_then(text_from_runs_or_simple)?;
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    if trimmed.starts_with('@') {
        Some(trimmed.to_owned())
    } else if !trimmed.contains('@') && !trimmed.contains(' ') {
        Some(format!("@{trimmed}"))
    } else {
        None
    }
}

fn valid_channel_id(value: Option<&Value>) -> Option<String> {
    let id = value.and_then(Value::as_str)?;
    (id.len() == 24
        && id.starts_with("UC")
        && id.bytes().skip(2).all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
    .then(|| id.to_owned())
}

/// Extracts the active signed-in channel ID (`UC...`) from an `account_menu` payload.
pub fn account_channel_id(menu: &Value) -> Option<String> {
    fn own_channel_item(value: &Value) -> Option<String> {
        match value {
            Value::Object(object) => {
                for renderer in ["compactLinkRenderer", "menuNavigationItemRenderer", "accountItemRenderer"] {
                    if let Some(item) = object.get(renderer) {
                        let is_channel = item.pointer("/icon/iconType").and_then(Value::as_str) == Some("ACCOUNT_BOX");
                        let switches_identity = item.pointer("/serviceEndpoint/selectActiveIdentityEndpoint").is_some()
                            || item.get("isSelected").and_then(Value::as_bool) == Some(false);
                        if is_channel && !switches_identity {
                            if let Some(id) = valid_channel_id(item.pointer("/navigationEndpoint/browseEndpoint/browseId")) {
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
    valid_channel_id(header.get("channelId"))
        .or_else(|| valid_channel_id(header.pointer("/navigationEndpoint/browseEndpoint/browseId")))
        .or_else(|| {
            ["accountName", "channelHandle"].iter().find_map(|field| {
                header
                    .get(field)?
                    .get("runs")?
                    .as_array()?
                    .iter()
                    .find_map(|run| valid_channel_id(run.pointer("/navigationEndpoint/browseEndpoint/browseId")))
            })
        })
}

/// Classifies [`SubscriptionPlan`] from URL/browseId markers inside `account_menu`.
pub fn classify_plan(menu: &Value) -> SubscriptionPlan {
    let mut raw = Vec::new();
    collect_strings(menu, &["url", "browseId", "link"], &mut raw);
    let links: Vec<String> = raw
        .iter()
        .map(|s| {
            s.replace("%2F", "/")
                .replace("%2f", "/")
                .replace("%3A", ":")
                .replace("%3a", ":")
                .to_ascii_lowercase()
        })
        .collect();
    let has = |needles: &[&str]| links.iter().any(|l| needles.iter().any(|n| l.contains(n)));
    if has(&["paid_memberships", "premium/benefits", "premium/manage", "de_cancellation"]) {
        SubscriptionPlan::Premium
    } else if has(&["musicpremium", "spunlimited", "youtube.com/premium", "premium/offers"]) {
        SubscriptionPlan::Free
    } else {
        SubscriptionPlan::Unknown
    }
}

/// Resolves the preferred display name, favoring Google Account full name (`Prénom Nom`) over
/// brand/channel handles and preserving a previously verified full name during transient failures.
pub fn resolve_verified_display_name(
    menu_name: &str,
    menu: &Value,
    accounts_result: Result<&Value, &str>,
    preserve_prior_on_accounts_err: Option<&str>,
) -> String {
    if let Ok(accounts) = accounts_result {
        if let Some(full_name) = google_account_full_name(accounts) {
            return full_name;
        }
    }
    if let Some(full_name) = google_account_full_name(menu) {
        return full_name;
    }
    if accounts_result.is_err() {
        if let Some(prior) = preserve_prior_on_accounts_err.filter(|n| !n.trim().is_empty()) {
            return prior.to_owned();
        }
    }
    menu_name.to_owned()
}
