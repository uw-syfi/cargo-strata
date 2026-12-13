//! `dev_only_features`: features only dev-dependencies may enable.
//!
//! A listed feature `c/f` is test support that must never compile into a
//! normal build. Two rules, over the declared dependencies and feature tables
//! of every local crate:
//!
//! * A normal, build or optional dependency on `c` may not enable `f`, in its
//!   `features` list or (when `f` is one of `c`'s default features) by keeping
//!   default features on.
//! * A crate's own feature may forward to `c/f` (`"c/f"` or `"c?/f"`) only when
//!   that feature is listed too; otherwise enabling it from a normal
//!   dependency would turn `c/f` on.

use cargo_metadata::{DependencyKind, Metadata, Package};
use std::collections::{HashMap, HashSet};

/// One finding: the manifest it is in and the message.
pub struct FeatureViolation {
    pub manifest: String,
    pub msg: String,
}

/// The `(crate, feature)` pairs of `entries` (`crate/feature`); an entry
/// without a `/` is reported by [`validate`].
pub fn parse(entries: &[String]) -> HashSet<(String, String)> {
    entries
        .iter()
        .filter_map(|e| e.split_once('/'))
        .map(|(c, f)| (c.to_string(), f.to_string()))
        .collect()
}

/// Config errors: an entry that is not `crate/feature`, or (unless
/// `allow_unknown`) one naming a local crate that does not exist or has no
/// such feature.
pub fn validate(entries: &[String], meta: &Metadata, allow_unknown: bool) -> Vec<String> {
    let by_name: HashMap<&str, &Package> =
        meta.packages.iter().map(|p| (p.name.as_str(), p)).collect();
    let mut out = Vec::new();
    for e in entries {
        let Some((c, f)) = e.split_once('/') else {
            out.push(format!("dev_only_features: `{e}` is not `crate/feature`"));
            continue;
        };
        if allow_unknown {
            continue;
        }
        match by_name.get(c) {
            None => out.push(format!(
                "dev_only_features: `{e}` names no local crate `{c}`"
            )),
            Some(p) if !p.features.contains_key(f) => out.push(format!(
                "dev_only_features: crate `{c}` has no feature `{f}` (`{e}`)"
            )),
            Some(_) => {}
        }
    }
    out
}

/// Is `f` among `pkg`'s default features (directly or through features the
/// defaults enable)?
fn in_defaults(pkg: &Package, f: &str) -> bool {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut todo = vec!["default"];
    while let Some(x) = todo.pop() {
        if !seen.insert(x) {
            continue;
        }
        if x == f && x != "default" {
            return true;
        }
        if let Some(list) = pkg.features.get(x) {
            todo.extend(
                list.iter()
                    .filter(|v| !v.contains('/') && !v.starts_with("dep:"))
                    .map(String::as_str),
            );
        }
    }
    false
}

/// Every violation in `meta`'s local packages.
pub fn check(meta: &Metadata, listed: &HashSet<(String, String)>) -> Vec<FeatureViolation> {
    let mut out = Vec::new();
    if listed.is_empty() {
        return out;
    }
    let by_name: HashMap<&str, &Package> =
        meta.packages.iter().map(|p| (p.name.as_str(), p)).collect();
    let local = |p: &Package| p.source.is_none();
    for p in meta.packages.iter().filter(|p| local(p)) {
        let manifest = p.manifest_path.to_string();
        for d in p
            .dependencies
            .iter()
            .filter(|d| d.kind != DependencyKind::Development)
        {
            let kind = if d.kind == DependencyKind::Build {
                "build"
            } else {
                "normal"
            };
            for f in &d.features {
                if listed.contains(&(d.name.clone(), f.clone())) {
                    out.push(FeatureViolation {
                        manifest: manifest.clone(),
                        msg: format!(
                            "`{}` enables `{}/{f}` from a {kind} dependency; it is dev-only (`dev_only_features`): only [dev-dependencies] may enable it",
                            p.name, d.name
                        ),
                    });
                }
            }
            if d.uses_default_features {
                if let Some(dp) = by_name.get(d.name.as_str()) {
                    for (c, f) in listed.iter().filter(|(c, _)| c == &d.name) {
                        if in_defaults(dp, f) {
                            out.push(FeatureViolation {
                                manifest: manifest.clone(),
                                msg: format!(
                                    "`{}` enables `{c}/{f}` (a default feature) from a {kind} dependency; it is dev-only (`dev_only_features`): set default-features = false",
                                    p.name
                                ),
                            });
                        }
                    }
                }
            }
        }
        // Dependency key (the rename, else the package name) -> package name.
        let keys: HashMap<String, &str> = p
            .dependencies
            .iter()
            .map(|d| {
                (
                    d.rename.clone().unwrap_or_else(|| d.name.clone()),
                    d.name.as_str(),
                )
            })
            .collect();
        let mut feats: Vec<(&String, &Vec<String>)> = p.features.iter().collect();
        feats.sort();
        for (feat, list) in feats {
            if listed.contains(&(p.name.to_string(), feat.clone())) {
                continue;
            }
            for v in list {
                let Some((dep, f)) = v.split_once('/') else {
                    continue;
                };
                let dep = dep.trim_end_matches('?');
                let Some(name) = keys.get(dep) else { continue };
                if listed.contains(&((*name).to_string(), f.to_string())) {
                    out.push(FeatureViolation {
                        manifest: manifest.clone(),
                        msg: format!(
                            "`{}`'s feature `{feat}` forwards to `{name}/{f}`, which is dev-only (`dev_only_features`): list `{}/{feat}` there too, or drop the forward",
                            p.name, p.name
                        ),
                    });
                }
            }
        }
    }
    out
}
