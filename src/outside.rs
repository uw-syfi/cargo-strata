//! `[outside]`: a workspace whose crates build on another one, its home, and
//! ask Verus to believe what they say. Verus says 0 errors of code it never
//! sees, so every crate the workspace stands on must be one that somebody
//! reads. Everything here is asked of cargo's resolved graph, never of a
//! path or of a manifest's text, so a dependency said in another form
//! (`workspace = true`, for one target) is there too.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use cargo_metadata::{DependencyKind, Metadata, Package, PackageId, TargetKind};
use serde::Deserialize;

use crate::config::Outside;
use crate::dirs::DirPattern;

/// One finding: `kind` is `unseen-package`, `unseen-path`,
/// `unseen-build-script`, `unseen-macro`, `unseen-promise` or `unseen-table`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub kind: &'static str,
    pub msg: String,
}

/// The home's crates by class: verus-lint's `crate_classes` rule, whose table
/// is the one place that says it. Directories are relative to the home.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Classes {
    pub trusted: Vec<String>,
    pub proposer: Vec<String>,
    pub shell: Vec<String>,
    pub tiers: Tiers,
}

/// The tiers of [`Classes`] this rule reads.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Tiers {
    /// Facts without an executable function: directories, and package names.
    pub ground: Vec<String>,
    pub assembly: Vec<String>,
}

/// The one rule of kind `crate_classes` in a verus-lint config file.
pub fn classes(name: &str, text: &str) -> Result<Classes, String> {
    let table: toml::Table = toml::from_str(text).map_err(|e| format!("{name}: {e}"))?;
    let rules = table
        .get("ast")
        .and_then(|a| a.get("rules"))
        .and_then(toml::Value::as_table);
    let mut found = rules
        .into_iter()
        .flat_map(|r| r.values())
        .filter(|r| r.get("kind").and_then(toml::Value::as_str) == Some("crate_classes"));
    let (Some(rule), None) = (found.next(), found.next()) else {
        return Err(format!("{name}: not one rule of kind `crate_classes`"));
    };
    rule.clone().try_into().map_err(|e| format!("{name}: {e}"))
}

/// Whether the manifest says `[package.metadata.verus] verify = true`.
pub fn proved(p: &Package) -> bool {
    p.metadata
        .get("verus")
        .and_then(|v| v.get("verify"))
        .and_then(serde_json::Value::as_bool)
        == Some(true)
}

/// The directory of `p`, without links where it can be read.
pub fn dir_of(p: &Package) -> PathBuf {
    let dir = p.manifest_path.as_std_path().parent();
    real(dir.unwrap_or(Path::new("")))
}

fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// `dir` relative to `root`, `/`-separated, or as it is outside of it.
fn below(root: &Path, dir: &Path) -> String {
    dir.strip_prefix(root).unwrap_or(dir).display().to_string()
}

/// What each package of the graph is built from; dev-dependencies are left out.
fn built_from(meta: &Metadata) -> Result<HashMap<&PackageId, Vec<&PackageId>>, String> {
    let graph = meta
        .resolve
        .as_ref()
        .ok_or("cargo metadata gave no resolve graph")?;
    let built = |n: &&cargo_metadata::NodeDep| {
        n.dep_kinds
            .iter()
            .any(|k| k.kind != DependencyKind::Development)
    };
    Ok(graph
        .nodes
        .iter()
        .map(|n| (&n.id, n.deps.iter().filter(built).map(|d| &d.pkg).collect()))
        .collect())
}

/// A blank `reason`, a pair named twice, or a malformed `data` pattern.
pub fn validate(o: &Outside, cfg_name: &str) -> Vec<String> {
    let mut bad = Vec::new();
    let mut seen = HashSet::new();
    for m in &o.may_use {
        let pair = format!("`{}` uses `{}`", m.krate, m.uses);
        if m.reason.trim().is_empty() {
            bad.push(format!("{cfg_name}: [[outside.may_use]] {pair}: no reason"));
        }
        if !seen.insert((&m.krate, &m.uses)) {
            bad.push(format!(
                "{cfg_name}: [[outside.may_use]] {pair}: named twice"
            ));
        }
    }
    for d in &o.data {
        if let Err(e) = DirPattern::new(d) {
            bad.push(format!("{cfg_name}: [outside] data `{d}`: {e}"));
        }
    }
    bad
}

/// Why a proved crate may not use the home's crate in `dir`; None: it may.
fn class_of(dir: &str, verify: bool, o: &Outside, c: &Classes) -> Option<&'static str> {
    let has = |l: &[String]| l.iter().any(|x| x == dir);
    let data = |d: &String| DirPattern::new(d).is_ok_and(|p| p.contains(dir).is_some());
    if has(&c.tiers.ground) || o.data.iter().any(data) {
        None
    } else if has(&c.trusted) {
        Some("trusted")
    } else if has(&c.proposer) {
        Some("proposer")
    } else if has(&c.shell) {
        Some("shell")
    } else if has(&c.tiers.assembly) {
        Some("an assembly of trusted ones")
    } else if verify {
        None
    } else {
        Some("in no class")
    }
}

/// Every finding over the workspace `meta`, whose home is `home`; both are
/// full reads.
pub fn check(
    meta: &Metadata,
    home: &Metadata,
    o: &Outside,
    c: &Classes,
) -> Result<Vec<Finding>, String> {
    let home_root = real(home.workspace_root.as_std_path());
    let source = |p: &Package| p.source.as_ref().map(|s| s.repr.clone());
    let known: HashSet<_> = home
        .packages
        .iter()
        .filter(|p| p.source.is_some())
        .map(|p| (p.name.to_string(), p.version.clone(), source(p)))
        .collect();
    let home_dirs: HashSet<PathBuf> = home
        .packages
        .iter()
        .filter(|p| home.workspace_members.contains(&p.id))
        .map(dir_of)
        .collect();
    let ours: HashSet<&PackageId> = meta.workspace_members.iter().collect();
    let by_id: HashMap<&PackageId, &Package> = meta.packages.iter().map(|p| (&p.id, p)).collect();
    let built = built_from(meta)?;
    let mut allowed: BTreeMap<(String, String), bool> = o
        .may_use
        .iter()
        .map(|m| ((m.krate.clone(), m.uses.clone()), false))
        .collect();
    let mut out = BTreeSet::new();
    let mut add = |kind, msg| out.insert(Finding { kind, msg });
    for p in &meta.packages {
        let name = p.name.as_str();
        if !ours.contains(&p.id) {
            if p.source.is_none() {
                let dir = dir_of(p);
                if !home_dirs.contains(&dir) {
                    add(
                        "unseen-path",
                        format!(
                            "{name}, in {}, is a member of neither workspace",
                            dir.display()
                        ),
                    );
                }
            } else if !known.contains(&(name.to_string(), p.version.clone(), source(p))) {
                add(
                    "unseen-package",
                    format!(
                        "{name} {} of {}: the home workspace is not built with it",
                        p.version,
                        source(p).unwrap_or_default()
                    ),
                );
            }
            continue;
        }
        let writes = |k: TargetKind| p.targets.iter().any(|t| t.kind.contains(&k));
        if writes(TargetKind::CustomBuild) {
            add(
                "unseen-build-script",
                format!("{name} has a build script: it writes code that no rule reads"),
            );
        }
        if writes(TargetKind::ProcMacro) {
            add(
                "unseen-macro",
                format!("{name} is a macro crate: it writes code that no rule reads"),
            );
        }
        if !proved(p) {
            continue;
        }
        for id in built.get(&p.id).into_iter().flatten() {
            let d = by_id
                .get(id)
                .ok_or_else(|| format!("cargo metadata names {id} and does not list it"))?;
            let dir = dir_of(d);
            let at = if home_dirs.contains(&dir) {
                below(&home_root, &dir)
            } else {
                d.name.to_string()
            };
            let why = if ours.contains(&d.id) {
                (!proved(d)).then_some("not proved")
            } else if d.source.is_none() {
                class_of(&at, proved(d), o, c)
            } else {
                (!c.tiers.ground.iter().any(|g| g == d.name.as_str()))
                    .then_some("a package that nobody proved")
            };
            let Some(why) = why else { continue };
            match allowed.get_mut(&(name.to_string(), at)) {
                Some(used) => *used = true,
                None => {
                    add(
                        "unseen-promise",
                        format!("{name} is proved, and uses {}, which is {why}", d.name),
                    );
                }
            }
        }
    }
    for ((a, b), used) in &allowed {
        if !used {
            add(
                "unseen-table",
                format!("{a} uses {b} with nothing to allow: take the entry out"),
            );
        }
    }
    Ok(out.into_iter().collect())
}

/// `cargo strata crates`: a line `NAME DIR` for each member, sorted, with
/// `DIR` relative to the workspace. `verified`: only those with
/// `verify = true`. With `of`: every local package that the members `of` are
/// built from, themselves among them; a `DIR` outside the workspace is whole.
pub fn list(meta: &Metadata, verified: bool, of: &[String]) -> Result<Vec<String>, String> {
    let root = real(meta.workspace_root.as_std_path());
    let members: Vec<&Package> = meta
        .packages
        .iter()
        .filter(|p| meta.workspace_members.contains(&p.id))
        .collect();
    let mut picked: Vec<&Package> = Vec::new();
    if of.is_empty() {
        picked = members;
    } else {
        let built = built_from(meta)?;
        let mut todo = Vec::new();
        for name in of {
            let p = members.iter().find(|p| p.name.as_str() == name);
            todo.push(
                &p.ok_or_else(|| format!("`{name}` is no member of the workspace"))?
                    .id,
            );
        }
        let mut seen = HashSet::new();
        while let Some(id) = todo.pop() {
            let Some(p) = meta.packages.iter().find(|p| p.id == *id) else {
                return Err(format!("cargo metadata names {id} and does not list it"));
            };
            if p.source.is_none() && seen.insert(id) {
                picked.push(p);
                todo.extend(built.get(id).into_iter().flatten());
            }
        }
    }
    let mut lines: Vec<String> = picked
        .into_iter()
        .filter(|p| !verified || proved(p))
        .map(|p| format!("{} {}", p.name, below(&root, &dir_of(p))))
        .collect();
    lines.sort();
    Ok(lines)
}
