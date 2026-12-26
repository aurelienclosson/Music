//! Strict SemVer 2.0 parsing and ordering primitives for the Seaow Desktop updater.

use super::updater_verify::UpdaterError;

/// Parsed SemVer 2.0 release triple with optional pre-release tag.
#[derive(Debug, Clone)]
pub struct ParsedSemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Option<String>,
}

fn is_ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_semver_part(part: Option<&str>, raw: &str) -> Result<u64, UpdaterError> {
    part.filter(|s| is_ascii_digits(s))
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| UpdaterError::InvalidVersion(raw.to_owned()))
}

fn cmp_prerelease_ident(a: &str, b: &str) -> std::cmp::Ordering {
    match (is_ascii_digits(a), is_ascii_digits(b)) {
        (true, true) => match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            _ => {
                let (ta, tb) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
                ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb))
            }
        },
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (false, false) => a.cmp(b),
    }
}

fn cmp_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut ia, mut ib) = (a.split('.'), b.split('.'));
    loop {
        match (ia.next(), ib.next()) {
            (Some(sa), Some(sb)) => match cmp_prerelease_ident(sa, sb) {
                std::cmp::Ordering::Equal => continue,
                non_eq => return non_eq,
            },
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
        }
    }
}

impl ParsedSemVer {
    pub fn parse(raw: &str) -> Result<Self, UpdaterError> {
        let raw_trimmed = raw.trim();
        let trimmed = raw_trimmed.strip_prefix('v').unwrap_or(raw_trimmed);
        if trimmed.is_empty() {
            return Err(UpdaterError::InvalidVersion(raw.to_owned()));
        }
        let without_build = match trimmed.split_once('+') {
            Some((core_pre, build)) if !build.is_empty() => core_pre,
            Some(_) => return Err(UpdaterError::InvalidVersion(raw.to_owned())),
            None => trimmed,
        };
        let (core, prerelease) = match without_build.split_once('-') {
            Some((c, pre))
                if !pre.is_empty()
                    && pre.split('.').all(|s| {
                        !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    }) =>
            {
                (c, Some(pre.to_owned()))
            }
            Some(_) => return Err(UpdaterError::InvalidVersion(raw.to_owned())),
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parse_semver_part(parts.next(), raw)?;
        let minor = parse_semver_part(parts.next(), raw)?;
        let patch = parse_semver_part(parts.next(), raw)?;
        if parts.next().is_some() {
            return Err(UpdaterError::InvalidVersion(raw.to_owned()));
        }
        Ok(Self { major, minor, patch, prerelease })
    }
}

impl PartialEq for ParsedSemVer {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}
impl Eq for ParsedSemVer {}

impl Ord for ParsedSemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.prerelease, &other.prerelease) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (Some(_), None) => std::cmp::Ordering::Less,
                (Some(a), Some(b)) => cmp_prerelease(a, b),
            })
    }
}

impl PartialOrd for ParsedSemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Returns `true` strictly when `candidate` is newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> Result<bool, UpdaterError> {
    Ok(ParsedSemVer::parse(candidate)? > ParsedSemVer::parse(current)?)
}
