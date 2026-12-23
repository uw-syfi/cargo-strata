//! Crate-level rules over `cargo metadata`.

use crate::axis::{Membership, agree, label, member_of};
use crate::config::{Config, Layer, glob_match};
use cargo_metadata::{DependencyKind, Metadata};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

#[derive(Debug)]
pub struct CrateViolation {
    pub from: String,
    pub to: String,
    pub kind: &'static str,
    pub manifest: String,
    pub line: Option<usize>,
    pub reason: String,
}

/// One dependency edge between a workspace crate and any crate.
/// `kind` is `"normal"`, `"dev"` or `"build"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: &'static str,
    pub manifest: String,
    pub optional: bool,
}

/// A crate of the checkout the rules judge as a workspace crate: a member,
/// or (with `path_packages`) a path dependency that is not one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    pub manifest: String,
    /// Directory relative to the root, `/`-separated; `None` when unknown
    /// or outside the root (then only name globs place it on an axis).
    pub dir: Option<String>,
    pub member: bool,
}

/// Why `from -> to` breaks the axis, if it does. `to` is `None` for a crate
/// outside the axis's crates (only `deny` and `deny_normal` apply).
fn axis_violation(
    axis: &[Layer],
    what: &str,
    from: &Membership,
    to: Option<&Membership>,
    to_name: &str,
    kind: &str,
) -> Option<String> {
    let l = &axis[from.index];
    if let Some(g) = l.deny.iter().find(|g| glob_match(g, to_name)) {
        return Some(format!("{what} `{}` denies `{g}`", l.name));
    }
    if let Some(g) = l
        .deny_normal
        .iter()
        .find(|g| glob_match(g, to_name))
        .filter(|_| kind == "normal")
    {
        return Some(format!(
            "{what} `{}` denies `{g}` as a normal dependency",
            l.name
        ));
    }
    let to = to?;
    let (a, b) = (from.index, to.index);
    let by_name = match &l.may_depend_on {
        Some(list) => (!list.contains(&axis[b].name)).then(|| {
            format!(
                "{what} `{}` may depend on {} only, not `{}`",
                l.name,
                quote_list(list),
                axis[b].name
            )
        }),
        None => (b > a).then(|| {
            format!(
                "{what} `{}` may not depend on higher {what} `{}`",
                l.name, axis[b].name
            )
        }),
    };
    by_name.or_else(|| {
        (!agree(&from.captures, &to.captures)).then(|| {
            format!(
                "{what} {} may depend on `{}` only where their captures agree, not on {}",
                label(axis, from),
                axis[b].name,
                label(axis, to)
            )
        })
    })
}

fn quote_list(l: &[String]) -> String {
    if l.is_empty() {
        return "nothing".into();
    }
    l.iter()
        .map(|s| format!("`{s}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn any_glob(globs: &[String], name: &str) -> bool {
    globs.iter().any(|g| glob_match(g, name))
}

fn manifest_line(manifest: &str, dep: &str) -> Option<usize> {
    let text = std::fs::read_to_string(manifest).ok()?;
    text.lines()
        .position(|l| {
            let t = l.trim_start();
            t.starts_with(dep) && t[dep.len()..].trim_start().starts_with(['=', '.', ']'])
                || t.contains(&format!("[dependencies.{dep}]"))
                || t.contains(&format!("[dev-dependencies.{dep}]"))
                || t.contains(&format!("[build-dependencies.{dep}]"))
        })
        .map(|i| i + 1)
}

/// Pure rule evaluation: workspace crates (name -> manifest path) plus edges
/// in, `(edge, reason)` per violation out, sorted. An edge may yield several
/// reasons. Stale exemptions and missing axis membership use `to == ""`.
/// The crates have no directory, so only name globs place them on an axis;
/// [`evaluate_local`] takes directories and path packages.
pub fn evaluate(
    cfg: &Config,
    workspace: &BTreeMap<String, String>,
    edges: &[Edge],
) -> Vec<(Edge, String)> {
    let locals = workspace
        .iter()
        .map(|(n, m)| {
            let l = Local {
                manifest: m.clone(),
                dir: None,
                member: true,
            };
            (n.clone(), l)
        })
        .collect();
    evaluate_local(cfg, &locals, edges)
}

/// As [`evaluate`], over local crates with their directories. Edges come
/// from members; a non-member local crate is judged as a workspace crate
/// when it is a target.
pub fn evaluate_local(
    cfg: &Config,
    locals: &BTreeMap<String, Local>,
    edges: &[Edge],
) -> Vec<(Edge, String)> {
    let workspace: BTreeMap<&String, &String> = locals
        .iter()
        .filter(|(_, l)| l.member)
        .map(|(n, l)| (n, &l.manifest))
        .collect();
    let member = |axis: &[Layer], name: &str| {
        let dir = locals.get(name).and_then(|l| l.dir.as_deref());
        member_of(axis, name, dir)
    };
    let mut out: Vec<(Edge, String)> = Vec::new();
    // (crate, exemption glob, axis) that suppressed a real violation.
    let mut used: HashSet<(String, String, &'static str)> = HashSet::new();

    for e in edges {
        match e.kind {
            "dev" if !cfg.check_dev => continue,
            "build" if !cfg.check_build => continue,
            _ => {}
        }
        if e.optional && !cfg.check_optional {
            continue;
        }
        let rules: Vec<_> = cfg
            .crates
            .iter()
            .filter(|r| glob_match(&r.name, &e.from))
            .collect();
        let internal = locals.contains_key(&e.to);
        let mut push = |reason: String| out.push((e.clone(), reason));

        for r in &rules {
            if let Some(g) = r.deny.iter().find(|g| glob_match(g, &e.to)) {
                push(format!("denied by `deny = [\"{g}\"]` for `{}`", r.name));
            }
            if e.kind == "normal"
                && let Some(g) = r.deny_normal.iter().find(|g| glob_match(g, &e.to))
            {
                push(format!(
                    "denied by `deny_normal = [\"{g}\"]` for `{}`",
                    r.name
                ));
            }
        }
        if internal {
            for r in &rules {
                let Some(allow) = &r.allow else { continue };
                if !(any_glob(allow, &e.to) || e.kind == "dev" && any_glob(&r.allow_dev, &e.to)) {
                    push(format!("not in the `allow` list of `{}`", r.name));
                }
            }
            for (axis, what, tag, exempt_of, on) in [
                (
                    &cfg.layers,
                    "layer",
                    "layer",
                    0,
                    e.kind != "dev" || cfg.layer_dev,
                ),
                (
                    &cfg.groups,
                    "group",
                    "group",
                    1,
                    e.kind != "dev" || cfg.group_dev,
                ),
            ] {
                if !on {
                    continue;
                }
                let Some(from) = member(axis, &e.from) else {
                    continue;
                };
                let to = member(axis, &e.to);
                let Some(reason) = axis_violation(axis, what, &from, to.as_ref(), &e.to, e.kind)
                else {
                    continue;
                };
                // Every matching exemption is marked used, so which of two
                // overlapping globs is reported stale never depends on order.
                let mut exempt = false;
                for r in &rules {
                    let l = if exempt_of == 0 {
                        &r.layer_exempt
                    } else {
                        &r.group_exempt
                    };
                    for g in l.iter().filter(|g| glob_match(g, &e.to)) {
                        exempt = true;
                        used.insert((e.from.clone(), g.clone(), tag));
                    }
                }
                if !exempt {
                    push(reason);
                }
            }
        } else {
            // An external dependency: each axis's entry judges it (a layer's and a group's rules both apply).
            for (axis, what) in [(&cfg.layers, "layer"), (&cfg.groups, "group")] {
                let Some(ax) = member(axis, &e.from)
                    .map(|m| &axis[m.index])
                    .filter(|ax| e.kind == "normal" || e.kind == "build" && ax.external_build)
                else {
                    continue;
                };
                if let Some(g) = ax.external_deny.iter().find(|g| glob_match(g, &e.to)) {
                    push(format!(
                        "{what} `{}` may not depend on external `{g}`",
                        ax.name
                    ));
                } else if ax
                    .external_allow
                    .as_ref()
                    .is_some_and(|l| !any_glob(l, &e.to))
                {
                    push(format!(
                        "{what} `{}` may depend on external crates {} only",
                        ax.name,
                        quote_list(ax.external_allow.as_deref().unwrap_or(&[]))
                    ));
                }
            }
        }
    }

    // Transitive reachability over normal edges between workspace crates.
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for e in edges
        .iter()
        .filter(|e| e.kind == "normal" && locals.contains_key(&e.to))
        .filter(|e| cfg.check_optional || !e.optional)
    {
        adj.entry(&e.from).or_default().push(&e.to);
    }
    for &name in workspace.keys() {
        for r in cfg
            .crates
            .iter()
            .filter(|r| glob_match(&r.name, name) && !r.deny_reach.is_empty())
            .filter(|r| r.selects_dir(locals.get(name.as_str()).and_then(|l| l.dir.as_deref())))
        {
            let mut seen: HashSet<&str> = HashSet::new();
            let mut stack = vec![name.as_str()];
            while let Some(c) = stack.pop() {
                for &n in adj.get(c).into_iter().flatten() {
                    if seen.insert(n) {
                        stack.push(n);
                    }
                }
            }
            let mut hits: Vec<&&str> = seen.iter().filter(|n| any_glob(&r.deny_reach, n)).collect();
            hits.sort();
            for h in hits {
                let manifest = workspace[name].to_string();
                out.push((
                    Edge {
                        from: name.clone(),
                        to: (*h).to_string(),
                        kind: "normal",
                        manifest,
                        optional: false,
                    },
                    format!(
                        "`{h}` is reachable through normal dependencies (`deny_reach` for `{}`{})",
                        r.name,
                        r.dir
                            .as_ref()
                            .map(|d| format!(" in `{d}`"))
                            .unwrap_or_default()
                    ),
                ));
            }
        }
    }

    // Stale exemptions: only judged for edge kinds being checked.
    for r in &cfg.crates {
        for (tag, list) in [("layer", &r.layer_exempt), ("group", &r.group_exempt)] {
            for g in list {
                for &name in workspace.keys().filter(|n| glob_match(&r.name, n)) {
                    if !used.contains(&(name.clone(), g.clone(), tag)) {
                        out.push((
                            Edge {
                                from: name.clone(),
                                to: g.clone(),
                                kind: "normal",
                                manifest: workspace[name].to_string(),
                                optional: false,
                            },
                            format!("stale `{tag}_exempt`: no existing {tag} violation to this dependency"),
                        ));
                    }
                }
            }
        }
    }

    for (axis, key, required) in [
        (&cfg.layers, "layer", &cfg.require_layer),
        (&cfg.groups, "group", &cfg.require_group),
    ] {
        for (&name, &manifest) in &workspace {
            if required.covers(name) && member(axis, name).is_none() {
                out.push((
                    Edge {
                        from: name.clone(),
                        to: String::new(),
                        kind: "normal",
                        manifest: manifest.clone(),
                        optional: false,
                    },
                    format!("crate belongs to no `{key}`"),
                ));
            }
        }
    }

    // Required dependencies: each member of an entry with `must_depend_on`
    // has a normal edge to a crate of every named entry (optional edges
    // count only when `check_optional` does).
    for (axis, key) in [(&cfg.layers, "layer"), (&cfg.groups, "group")] {
        for (&name, &manifest) in &workspace {
            let Some(from) = member(axis, name) else {
                continue;
            };
            for need in &axis[from.index].must_depend_on {
                let met = edges.iter().any(|e| {
                    e.from == *name
                        && e.kind == "normal"
                        && (cfg.check_optional || !e.optional)
                        && member(axis, &e.to).is_some_and(|m| &axis[m.index].name == need)
                });
                if !met {
                    out.push((
                        Edge {
                            from: name.clone(),
                            to: String::new(),
                            kind: "normal",
                            manifest: manifest.clone(),
                            optional: false,
                        },
                        format!(
                            "{key} `{}` must depend on a crate of {key} `{need}` (normal dependency), and `{name}` has none",
                            axis[from.index].name
                        ),
                    ));
                }
            }
        }
    }

    out.sort_by(|a, b| {
        (&a.0.from, &a.0.to, a.0.kind, &a.1).cmp(&(&b.0.from, &b.0.to, b.0.kind, &b.1))
    });
    out.dedup();
    out
}

/// `(from, to, kind)` for every dependency present in the resolve graph, so an
/// optional dependency switched on by a default feature is not treated as
/// off. Empty when the metadata has no resolve section.
pub fn activated(meta: &Metadata) -> HashSet<(String, String, &'static str)> {
    let mut out = HashSet::new();
    let Some(res) = &meta.resolve else { return out };
    let name: std::collections::HashMap<_, _> = meta
        .packages
        .iter()
        .map(|p| (&p.id, p.name.to_string()))
        .collect();
    for node in &res.nodes {
        let Some(from) = name.get(&node.id) else {
            continue;
        };
        for d in &node.deps {
            let Some(to) = name.get(&d.pkg) else { continue };
            for k in &d.dep_kinds {
                let kind = match k.kind {
                    DependencyKind::Normal => "normal",
                    DependencyKind::Development => "dev",
                    DependencyKind::Build => "build",
                    _ => continue,
                };
                out.insert((from.clone(), to.clone(), kind));
            }
        }
    }
    out
}

/// Line of the dependency `dep` in `manifest`, trying each spelling of its
/// key (the renamed key, `-` and `_` forms) and then `package = "dep"`.
fn dep_line(manifest: &str, dep: &str, rename: Option<&str>) -> Option<usize> {
    let mut keys: Vec<String> = Vec::new();
    for k in rename.into_iter().chain([dep]) {
        for v in [k.to_string(), k.replace('-', "_"), k.replace('_', "-")] {
            if !keys.contains(&v) {
                keys.push(v);
            }
        }
    }
    keys.iter()
        .find_map(|k| manifest_line(manifest, k))
        .or_else(|| {
            let text = std::fs::read_to_string(manifest).ok()?;
            text.lines()
                .position(|l| l.contains(&format!("package = \"{dep}\"")))
                .map(|i| i + 1)
        })
}

/// The crates the rules judge as workspace crates: the members and, with
/// `path_packages`, every other package with no registry or git source.
/// Directories are relative to `root`.
pub fn locals(meta: &Metadata, cfg: &Config, root: &Path) -> BTreeMap<String, Local> {
    let members: HashSet<_> = meta.workspace_members.iter().collect();
    let mut out = BTreeMap::new();
    for p in &meta.packages {
        let member = members.contains(&p.id);
        if !(member || cfg.path_packages && p.source.is_none()) {
            continue;
        }
        let local = Local {
            manifest: p.manifest_path.to_string(),
            dir: p
                .manifest_path
                .parent()
                .and_then(|d| crate::dirs::rel_dir(root, d.as_std_path())),
            member,
        };
        // A member wins over a path package of the same name.
        let slot = out.entry(p.name.to_string()).or_insert(local.clone());
        if member {
            *slot = local;
        }
    }
    out
}

/// `(crate, dependency)` -> the key the crate's manifest renames it to.
pub type Renames = std::collections::HashMap<(String, String), String>;

/// The dependency edges of every member, with the renamed keys (for
/// manifest lines). An optional dependency the resolve graph activates is
/// not marked optional.
pub fn edges(meta: &Metadata) -> (Vec<Edge>, Renames) {
    let active = activated(meta);
    let members: HashSet<_> = meta.workspace_members.iter().collect();
    let mut edges = Vec::new();
    let mut renames = Renames::default();
    for pkg in meta.packages.iter().filter(|p| members.contains(&p.id)) {
        for dep in &pkg.dependencies {
            if let Some(r) = &dep.rename {
                renames.insert((pkg.name.to_string(), dep.name.clone()), r.clone());
            }
            let kind = match dep.kind {
                DependencyKind::Normal => "normal",
                DependencyKind::Development => "dev",
                DependencyKind::Build => "build",
                _ => continue,
            };
            edges.push(Edge {
                from: pkg.name.to_string(),
                to: dep.name.clone(),
                kind,
                manifest: pkg.manifest_path.to_string(),
                optional: dep.optional
                    && !active.contains(&(pkg.name.to_string(), dep.name.clone(), kind)),
            });
        }
    }
    (edges, renames)
}

/// The `may_depend_on` entries some dependency uses: `(axis, from, to)` with
/// `axis` `"layer"` or `"group"` and `from`, `to` entry names, for every
/// edge from a member of `from` to a crate of `to` (`to` listed in `from`'s
/// `may_depend_on`, `to != from`). An edge counts only if the axis judges it:
/// its kind is checked (`check_dev`, `check_build`, `check_optional`) and,
/// for a dev edge, the axis applies to dev edges (`layer_dev`, `group_dev`).
pub fn used_entry_edges(
    cfg: &Config,
    locals: &BTreeMap<String, Local>,
    edges: &[Edge],
) -> HashSet<(&'static str, String, String)> {
    let member = |axis: &[Layer], name: &str| {
        let dir = locals.get(name).and_then(|l| l.dir.as_deref());
        member_of(axis, name, dir)
    };
    let mut out = HashSet::new();
    for e in edges {
        match e.kind {
            "dev" if !cfg.check_dev => continue,
            "build" if !cfg.check_build => continue,
            _ => {}
        }
        if e.optional && !cfg.check_optional || !locals.contains_key(&e.to) {
            continue;
        }
        for (axis, what, on) in [
            (&cfg.layers, "layer", e.kind != "dev" || cfg.layer_dev),
            (&cfg.groups, "group", e.kind != "dev" || cfg.group_dev),
        ] {
            if !on {
                continue;
            }
            let (Some(a), Some(b)) = (member(axis, &e.from), member(axis, &e.to)) else {
                continue;
            };
            let (from, to) = (&axis[a.index], &axis[b.index]);
            if from.name != to.name
                && from
                    .may_depend_on
                    .as_ref()
                    .is_some_and(|l| l.contains(&to.name))
            {
                out.insert((what, from.name.clone(), to.name.clone()));
            }
        }
    }
    out
}

/// The `may_depend_on` entries of `axis` (other than an entry's own name)
/// that `used` does not hold: `(entry index, listed name)`, in config order.
pub fn unused_entry_edges(
    axis: &[Layer],
    what: &str,
    used: &HashSet<(&'static str, String, String)>,
) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, l) in axis
        .iter()
        .enumerate()
        .filter(|(_, l)| l.report_unused != Some(false))
    {
        for dep in l.may_depend_on.iter().flatten() {
            if *dep != l.name
                && !used
                    .iter()
                    .any(|(w, f, t)| *w == what && *f == l.name && t == dep)
            {
                out.push((i, dep.clone()));
            }
        }
    }
    out
}

pub fn check(meta: &Metadata, cfg: &Config, root: &Path) -> Vec<CrateViolation> {
    let locals = locals(meta, cfg, root);
    let (edges, renames) = edges(meta);
    evaluate_local(cfg, &locals, &edges)
        .into_iter()
        .map(|(e, reason)| CrateViolation {
            line: dep_line(
                &e.manifest,
                &e.to,
                renames
                    .get(&(e.from.clone(), e.to.clone()))
                    .map(String::as_str),
            ),
            from: e.from,
            to: e.to,
            kind: e.kind,
            manifest: e.manifest,
            reason,
        })
        .collect()
}
