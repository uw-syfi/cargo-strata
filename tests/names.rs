//! `names` on a layer or group: the entry's members carry its names, and a
//! crate carrying them belongs to an entry that lists them. Negative controls
//! for each half, the carve-out, both axes, an oracle, and the run end to end
//! with the names in an included file.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use cargo_strata::config::{Config, Layer};
use cargo_strata::dirs::{DirViolation, Pkg, evaluate};
use proptest::prelude::*;

fn pkg(name: &str, dir: &str) -> Pkg {
    Pkg {
        name: name.into(),
        dir: dir.into(),
        manifest: format!("{dir}/Cargo.toml"),
        member: true,
    }
}

fn layer(name: &str, dir: &str, names: &[&str], names_exclude: &[&str]) -> Layer {
    Layer {
        name: name.into(),
        dir: Some(dir.into()),
        names: names.iter().map(|s| s.to_string()).collect(),
        names_exclude: names_exclude.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

/// Plugins live under `plug/` and are named `kern` or `kern-*`, never
/// `*-ffi`; `ffi/` holds the bindings, `app/` anything.
fn layers() -> Vec<Layer> {
    vec![
        layer("plug", "plug", &["kern", "kern-*"], &["*-ffi"]),
        layer("ffi", "ffi", &[], &[]),
        layer("app", "app", &[], &[]),
    ]
}

fn names(cfg: &Config, pkgs: &[Pkg]) -> Vec<DirViolation> {
    evaluate(cfg, pkgs, &[])
        .into_iter()
        .filter(|v| v.kind == "name")
        .collect()
}

fn on_layers(pkgs: &[Pkg]) -> Vec<DirViolation> {
    names(
        &Config {
            layers: layers(),
            ..Config::default()
        },
        pkgs,
    )
}

#[test]
fn a_clean_workspace_passes() {
    let pkgs = [
        pkg("kern", "plug/kern"),
        pkg("kern-a", "plug/a"),
        pkg("kern-a-ffi", "ffi/a"),
        pkg("tool", "app/tool"),
    ];
    assert_eq!(on_layers(&pkgs), []);
}

#[test]
fn refuses_a_member_without_the_entrys_name() {
    let v = on_layers(&[pkg("thing", "plug/thing")]);
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].krate, "thing");
    assert_eq!(v[0].manifest, "plug/thing/Cargo.toml");
    assert_eq!(
        v[0].reason,
        "layer `plug` holds only crates named `kern`, `kern-*` (not `*-ffi`)"
    );
    // A prefix without the dash is not the name.
    assert_eq!(on_layers(&[pkg("kernel", "plug/kernel")]).len(), 1);
}

#[test]
fn refuses_a_named_crate_in_another_entry() {
    let v = on_layers(&[pkg("kern-x", "app/x")]);
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(
        v[0].reason,
        "is named like layer `plug` (`kern`, `kern-*`), but belongs to layer `app`"
    );
}

#[test]
fn refuses_a_named_crate_on_no_entry() {
    let v = on_layers(&[pkg("kern-x", "elsewhere/x")]);
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(
        v[0].reason,
        "is named like layer `plug` (`kern`, `kern-*`), but belongs to no layer"
    );
}

#[test]
fn names_exclude_carves_out_both_ways() {
    // Outside the entry the carved-out name is free; inside it is refused.
    assert_eq!(on_layers(&[pkg("kern-x-ffi", "ffi/x")]), []);
    assert_eq!(on_layers(&[pkg("kern-x-ffi", "plug/x")]).len(), 1);
}

#[test]
fn several_entries_may_share_a_name() {
    let mut ls = layers();
    ls.insert(0, layer("plug-sub", "plug/sub", &["kern-*"], &[]));
    let cfg = Config {
        layers: ls,
        ..Config::default()
    };
    assert_eq!(
        names(
            &cfg,
            &[pkg("kern-s", "plug/sub/s"), pkg("kern-t", "plug/t")]
        ),
        []
    );
    assert_eq!(names(&cfg, &[pkg("other", "plug/sub/o")]).len(), 1);
}

#[test]
fn groups_follow_the_same_rule() {
    let cfg = Config {
        groups: layers(),
        ..Config::default()
    };
    let v = names(&cfg, &[pkg("kern-x", "app/x"), pkg("thing", "plug/t")]);
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(v.iter().all(|v| v.reason.contains("group `")), "{v:?}");
}

#[test]
fn path_packages_that_are_not_members_are_not_judged() {
    let mut p = pkg("kern-x", "app/x");
    p.member = false;
    assert_eq!(on_layers(&[p]), []);
}

const NAMES: &[&str] = &["kern", "kern-a", "kern-a-ffi", "kernel", "tool", "x-ffi"];
const DIRS: &[&str] = &["p0", "p1", "p2", "other"];
const GLOBS: &[&str] = &["kern", "kern-*", "tool", "*-ffi"];

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, cases: 1000, ..ProptestConfig::default() })]

    /// The rule against a set oracle written from the README: a member is
    /// refused unless it matches its own entry's names, when its entry has
    /// names or any entry's names match it.
    #[test]
    fn matches_oracle(
        at in prop::collection::vec((0usize..NAMES.len(), 0usize..DIRS.len()), 1..6),
        globs in prop::collection::vec(prop::collection::btree_set(0usize..GLOBS.len(), 0..3), 3),
        carve in prop::collection::vec(prop::collection::btree_set(0usize..GLOBS.len(), 0..2), 3),
    ) {
        let pick = |s: &BTreeSet<usize>| s.iter().map(|i| GLOBS[*i]).collect::<Vec<_>>();
        let ls: Vec<Layer> = (0..3)
            .map(|i| {
                let names = pick(&globs[i]);
                let ex = if names.is_empty() { vec![] } else { pick(&carve[i]) };
                layer(&format!("L{i}"), DIRS[i], &names, &ex)
            })
            .collect();
        let pkgs: Vec<Pkg> = at.iter().enumerate()
            .map(|(k, (n, d))| Pkg { manifest: format!("m{k}"), ..pkg(NAMES[*n], &format!("{}/c{k}", DIRS[*d])) })
            .collect();
        let got: BTreeSet<String> = names(&Config { layers: ls, ..Config::default() }, &pkgs)
            .into_iter().map(|v| v.manifest).collect();
        let glob = |g: &str, n: &str| match g.strip_prefix('*') {
            Some(suffix) => n.ends_with(suffix),
            None => match g.strip_suffix('*') { Some(prefix) => n.starts_with(prefix), None => g == n },
        };
        let named = |l: usize, n: &str| {
            pick(&globs[l]).iter().any(|g| glob(g, n))
                && !pick(&carve[l]).iter().any(|g| glob(g, n))
        };
        let want: BTreeSet<String> = at.iter().enumerate()
            .filter(|(_, (n, d))| {
                let n = NAMES[*n];
                let own = (*d < 3).then_some(*d);
                let ok = own.is_some_and(|l| named(l, n));
                !ok && (own.is_some_and(|l| !globs[l].is_empty()) || (0..3).any(|l| named(l, n)))
            })
            .map(|(k, _)| format!("m{k}"))
            .collect();
        prop_assert_eq!(got, want);
    }
}

// End to end: the names sit in an included layer file; a violation exits 1,
// a bad `names` entry exits 2 with its line.

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn workspace(crates: &[(&str, &str)], plug_layer: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let members: Vec<String> = crates.iter().map(|(_, d)| format!("\"{d}\"")).collect();
    write(
        root,
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [{}]\nresolver = \"2\"\n",
            members.join(", ")
        ),
    );
    for (n, d) in crates {
        write(
            root,
            &format!("{d}/Cargo.toml"),
            &format!("[package]\nname = \"{n}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n"),
        );
        write(root, &format!("{d}/src/lib.rs"), "");
    }
    write(
        root,
        "strata.toml",
        "require_layer = true\ninclude = [\"strata.d\"]\n\n[[layer]]\nname = \"app\"\ndir = \"app\"\n",
    );
    write(root, "strata.d/plug.toml", plug_layer);
    dir
}

fn check(root: &Path) -> (Option<i32>, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_cargo-strata"))
        .arg("check")
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .arg("--config")
        .arg(root.join("strata.toml"))
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    (o.status.code(), text)
}

const PLUG: &str = "[[layer]]\nname = \"plug\"\ndir = \"plug\"\nnames = [\"kern\", \"kern-*\"]\n";

#[test]
fn end_to_end_from_an_included_file() {
    let ok = workspace(&[("kern-a", "plug/a"), ("tool", "app/tool")], PLUG);
    assert_eq!(check(ok.path()), (Some(0), "strata: ok\n".into()));

    let bad = workspace(&[("thing", "plug/thing"), ("kern-x", "app/x")], PLUG);
    let (code, text) = check(bad.path());
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("error[name]: plug/thing/Cargo.toml: `thing` layer `plug` holds only crates named `kern`, `kern-*`"),
        "{text}"
    );
    assert!(
        text.contains("error[name]: app/x/Cargo.toml: `kern-x` is named like layer `plug` (`kern`, `kern-*`), but belongs to layer `app`"),
        "{text}"
    );
}

#[test]
fn bad_names_entries_are_configuration_errors() {
    let malformed = workspace(
        &[("kern-a", "plug/a")],
        &format!("{PLUG}names_exclude = [\"[\"]\n"),
    );
    let (code, text) = check(malformed.path());
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("plug.toml:5: layer `plug`: `names_exclude` entry `[` is not a glob"),
        "{text}"
    );

    let orphan = workspace(
        &[("kern-a", "plug/a")],
        "[[layer]]\nname = \"plug\"\ndir = \"plug\"\nnames_exclude = [\"*-ffi\"]\n",
    );
    let (code, text) = check(orphan.path());
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("plug.toml:4: layer `plug`: `names_exclude` without `names`"),
        "{text}"
    );
}
