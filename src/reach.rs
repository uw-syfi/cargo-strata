//! `[reach]`: every crate under the listed directories must be reachable from
//! a root crate through normal and build dependencies, or carry a dated
//! exemption file. Expired and stale exemptions are errors, so the list of
//! exemptions only shrinks.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use crate::config::{Config, Reach, glob_match};
use crate::crates::{Edge, Local};
use crate::dirs::is_under;

/// One finding: `kind` is `unreachable`, `reach-expired`, `reach-stale` or
/// `reach-entry` (a malformed exemption file); `at` is the file it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: &'static str,
    pub at: String,
    pub msg: String,
}

/// One exemption file, parsed.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    #[serde(rename = "crate")]
    krate: String,
    owner: String,
    expires: String,
    reason: String,
}

/// The crates reachable from `roots` over `edges` (normal and build; an
/// optional edge only when `optional_counts`), roots included.
pub fn reachable(roots: &[String], edges: &[Edge], optional_counts: bool) -> BTreeSet<String> {
    let mut out: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in edges
        .iter()
        .filter(|e| e.kind != "dev" && (optional_counts || !e.optional))
    {
        out.entry(e.from.as_str()).or_default().push(e.to.as_str());
    }
    let mut seen: BTreeSet<String> = roots.iter().cloned().collect();
    let mut todo: Vec<String> = roots.to_vec();
    while let Some(n) = todo.pop() {
        for &d in out.get(n.as_str()).into_iter().flatten() {
            if seen.insert(d.to_string()) {
                todo.push(d.to_string());
            }
        }
    }
    seen
}

/// Seconds since the Unix epoch of an RFC 3339 time with an explicit offset
/// (`2026-12-18T18:00-08:00`, seconds optional, `Z` for UTC).
pub fn parse_time(s: &str) -> Result<i64, String> {
    let bad =
        || format!("`{s}` is not an RFC 3339 time with an offset (like 2026-12-18T18:00-08:00)");
    let (date, rest) = s.split_once('T').ok_or_else(bad)?;
    let (clock, off) = match rest.strip_suffix('Z') {
        Some(c) => (c, 0i64),
        None => {
            let i = rest.rfind(['+', '-']).ok_or_else(bad)?;
            let (c, o) = rest.split_at(i);
            let sign = if o.starts_with('-') { -1 } else { 1 };
            let (oh, om) = o[1..].split_once(':').ok_or_else(bad)?;
            let (oh, om) = (
                num(oh, 2, 0, 23).ok_or_else(bad)?,
                num(om, 2, 0, 59).ok_or_else(bad)?,
            );
            (c, sign * (oh * 3600 + om * 60))
        }
    };
    let d: Vec<&str> = date.split('-').collect();
    let t: Vec<&str> = clock.split(':').collect();
    if d.len() != 3 || !(2..=3).contains(&t.len()) {
        return Err(bad());
    }
    let y = num(d[0], 4, 1970, 9999).ok_or_else(bad)?;
    let mo = num(d[1], 2, 1, 12).ok_or_else(bad)?;
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let feb = if leap { 29 } else { 28 };
    let mdays = [31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let da = num(d[2], 2, 1, mdays[(mo - 1) as usize]).ok_or_else(bad)?;
    let h = num(t[0], 2, 0, 23).ok_or_else(bad)?;
    let mi = num(t[1], 2, 0, 59).ok_or_else(bad)?;
    let se = match t.get(2) {
        Some(x) => num(x, 2, 0, 59).ok_or_else(bad)?,
        None => 0,
    };
    Ok(days_from_civil(y, mo, da) * 86400 + h * 3600 + mi * 60 + se - off)
}

/// `s` as exactly `width` decimal digits, within `lo..=hi`.
fn num(s: &str, width: usize, lo: i64, hi: i64) -> Option<i64> {
    if s.len() != width || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: i64 = s.parse().ok()?;
    (lo..=hi).contains(&v).then_some(v)
}

/// Days from 1970-01-01 to the given civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The seconds since the Unix epoch now.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Config errors in `[reach]` that need the workspace: a root or directory
/// that matches no member (unless `allow_unknown_names`).
pub fn validate(
    r: &Reach,
    locals: &BTreeMap<String, Local>,
    allow_unknown: bool,
    cfg_name: &str,
) -> Vec<String> {
    let mut bad = Vec::new();
    if r.roots.is_empty() {
        bad.push(format!("{cfg_name}: [reach] roots is empty"));
    }
    if allow_unknown {
        return bad;
    }
    let members = || locals.iter().filter(|(_, l)| l.member);
    for g in &r.roots {
        if !members().any(|(n, _)| glob_match(g, n)) {
            bad.push(format!(
                "{cfg_name}: [reach] root `{g}` matches no workspace member"
            ));
        }
    }
    for d in &r.dirs {
        if !members().any(|(_, l)| l.dir.as_deref().is_some_and(|x| is_under(x, d))) {
            bad.push(format!(
                "{cfg_name}: [reach] dir `{d}` holds no workspace member"
            ));
        }
    }
    bad
}

/// Every `[reach]` finding, given the members (`locals`), every dependency
/// edge, the exemption directory (resolved) and the time now.
pub fn check(
    cfg: &Config,
    r: &Reach,
    locals: &BTreeMap<String, Local>,
    edges: &[Edge],
    allow_dir: Option<&Path>,
    now: i64,
) -> Vec<Finding> {
    let roots: Vec<String> = locals
        .iter()
        .filter(|(n, l)| l.member && r.roots.iter().any(|g| glob_match(g, n)))
        .map(|(n, _)| n.clone())
        .collect();
    let seen = reachable(&roots, edges, cfg.check_optional);
    // Members under `dirs` (not excluded, not roots): the crates judged.
    let judged: BTreeMap<&str, &Local> = locals
        .iter()
        .filter(|(n, l)| {
            l.member
                && l.dir
                    .as_deref()
                    .is_some_and(|d| r.dirs.iter().any(|b| is_under(d, b)))
                && !r.exclude.iter().any(|g| glob_match(g, n))
                && !roots.contains(n)
        })
        .map(|(n, l)| (n.as_str(), l))
        .collect();
    let roots_shown = roots
        .iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut out = Vec::new();
    let mut allowed: BTreeSet<String> = BTreeSet::new();
    let allow_shown = r.allow_dir.clone();
    if let Some(dir) = allow_dir {
        let mut files: Vec<_> = match std::fs::read_dir(dir) {
            Ok(rd) => rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "toml"))
                .collect(),
            // No directory: no exemptions (git drops it with its last file).
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                out.push(Finding {
                    kind: "reach-entry",
                    at: dir.display().to_string(),
                    msg: format!("cannot read the exemption directory: {e}"),
                });
                Vec::new()
            }
        };
        files.sort();
        for f in files {
            let at = f.display().to_string();
            let mut entry_err = |msg: String| {
                out.push(Finding {
                    kind: "reach-entry",
                    at: at.clone(),
                    msg,
                })
            };
            let text = match std::fs::read_to_string(&f) {
                Ok(t) => t,
                Err(e) => {
                    entry_err(format!("cannot read: {e}"));
                    continue;
                }
            };
            let e: Entry = match toml::from_str(&text) {
                Ok(e) => e,
                Err(e) => {
                    entry_err(format!(
                        "not an exemption (crate, owner, expires, reason): {e}"
                    ));
                    continue;
                }
            };
            let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if stem != e.krate {
                entry_err(format!(
                    "names crate `{}`; the file must be `{}.toml`",
                    e.krate, e.krate
                ));
                continue;
            }
            for (k, v) in [("owner", &e.owner), ("reason", &e.reason)] {
                if v.trim().is_empty() {
                    entry_err(format!("`{k}` is empty"));
                }
            }
            let expires = match parse_time(&e.expires) {
                Ok(t) => t,
                Err(m) => {
                    entry_err(format!("expires: {m}"));
                    continue;
                }
            };
            if !judged.contains_key(e.krate.as_str()) {
                out.push(Finding {
                    kind: "reach-stale",
                    at: at.clone(),
                    msg: format!(
                        "crate `{}` is not a workspace member under [reach] dirs (deleted, moved or excluded); delete this entry",
                        e.krate
                    ),
                });
                continue;
            }
            if seen.contains(&e.krate) {
                out.push(Finding {
                    kind: "reach-stale",
                    at: at.clone(),
                    msg: format!(
                        "crate `{}` is reachable from {roots_shown} now; delete this entry",
                        e.krate
                    ),
                });
                continue;
            }
            if expires <= now {
                out.push(Finding {
                    kind: "reach-expired",
                    at: at.clone(),
                    msg: format!(
                        "the exemption of `{}` (owner {}) expired at {}; make a root depend on it, delete the crate, or renew this entry with a new reason",
                        e.krate, e.owner, e.expires
                    ),
                });
            }
            allowed.insert(e.krate);
        }
    }
    for (n, l) in &judged {
        if seen.contains(*n) || allowed.contains(*n) {
            continue;
        }
        let fix = match &allow_shown {
            Some(d) => format!(", or add an exemption {d}/{n}.toml"),
            None => String::new(),
        };
        out.push(Finding {
            kind: "unreachable",
            at: l.manifest.clone(),
            msg: format!(
                "`{n}` is reachable from no root ({roots_shown}) through normal or build dependencies; make a root's build depend on it or delete it{fix}"
            ),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(parse_time("1970-01-01T00:00Z"), Ok(0));
        assert_eq!(parse_time("2026-12-18T18:00-08:00"), Ok(1_797_645_600));
        assert_eq!(
            parse_time("2026-12-19T02:00:00+00:00"),
            parse_time("2026-12-18T18:00-08:00")
        );
        assert_eq!(parse_time("2024-02-29T00:00Z"), Ok(1_709_164_800));
        for bad in [
            "2026-12-18",
            "2026-12-18T18:00",
            "2026-02-30T00:00Z",
            "2026-12-18T24:00Z",
            "26-12-18T18:00Z",
            "2026-12-18T18:00-8:00",
        ] {
            assert!(parse_time(bad).is_err(), "{bad}");
        }
    }
}
