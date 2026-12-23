//! `exclude_dirs` and `allow_empty` on a layer or group: an ordered tier
//! axis (core <- std/engine <- std/<kind> <- engines) whose `std/<kind>` tier
//! carves `std/engine` out by directory, and whose upper tiers may wait for
//! their first crate. Negative controls for each tier edge, the carve-out and
//! each config error.

use cargo_strata::Outcome;

/// The tier axis: four ordered groups, lowest first.
const TIERS: &str = r#"
[[group]]
name = "core"
dir = "core"

[[group]]
name = "std/engine"
dir = "std/engine"
allow_empty = true

[[group]]
name = "std/kind"
dir = "std/*"
exclude_dirs = ["std/engine"]

[[group]]
name = "engines"
dir = "engines"
allow_empty = true
"#;

/// A workspace of `crates` (directory, name, path dependencies by directory)
/// checked with `config`.
fn run(config: &str, crates: &[(&str, &str, &[&str])]) -> Result<Outcome, String> {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let w = |rel: &str, text: &str| {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    let members: Vec<String> = crates.iter().map(|(d, _, _)| format!("\"{d}\"")).collect();
    w(
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [{}]\nresolver = \"2\"\n",
            members.join(", ")
        ),
    );
    for (d, name, deps) in crates {
        let up = "../".repeat(d.split('/').count());
        let mut m = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\n"
        );
        for dep in *deps {
            let (_, dn, _) = crates.iter().find(|(x, _, _)| x == dep).unwrap();
            m.push_str(&format!("{dn} = {{ path = \"{up}{dep}\" }}\n"));
        }
        w(&format!("{d}/Cargo.toml"), &m);
        w(&format!("{d}/src/lib.rs"), "");
    }
    w("strata.toml", config);
    cargo_strata::run(Some(&root.join("Cargo.toml")), None)
}

fn lines(config: &str, crates: &[(&str, &str, &[&str])]) -> String {
    match run(config, crates) {
        Err(e) => e,
        Ok(o) => o.lines.join("\n"),
    }
}

const FULL: &[(&str, &str, &[&str])] = &[
    ("core/c", "c", &[]),
    ("std/engine/e", "e", &["core/c"]),
    ("std/kind/k", "k", &["core/c", "std/engine/e"]),
    ("engines/r", "r", &["core/c", "std/engine/e", "std/kind/k"]),
];

#[test]
fn every_downward_edge_passes() {
    let o = run(TIERS, FULL).unwrap();
    assert_eq!(o.violations, 0, "{:?}", o.lines);
    assert_eq!(o.errors, 0, "{:?}", o.lines);
}

#[test]
fn a_block_never_depends_on_a_plugin() {
    let e = lines(
        TIERS,
        &[
            ("core/c", "c", &[]),
            ("std/kind/k", "k", &["core/c"]),
            ("std/engine/e", "e", &["std/kind/k"]),
        ],
    );
    assert!(
        e.contains("`e` -> `k` (normal dependency): group `std/engine` may not depend on higher group `std/kind`"),
        "{e}"
    );
}

/// One crate per tier, no edges.
const BARE: &[(&str, &str, &[&str])] = &[
    ("core/c", "c", &[]),
    ("std/engine/e", "e", &[]),
    ("std/kind/k", "k", &[]),
    ("engines/r", "r", &[]),
];

/// One crate per tier plus one planted edge `from -> to` (directories).
fn planted(from: &str, to: &str) -> String {
    let mut crates: Vec<(&str, &str, Vec<&str>)> = BARE
        .iter()
        .map(|(d, n, deps)| (*d, *n, deps.to_vec()))
        .collect();
    crates
        .iter_mut()
        .find(|(d, _, _)| *d == from)
        .unwrap()
        .2
        .push(to);
    let refs: Vec<(&str, &str, &[&str])> = crates
        .iter()
        .map(|(d, n, deps)| (*d, *n, deps.as_slice()))
        .collect();
    lines(TIERS, &refs)
}

#[test]
fn core_never_depends_on_a_tier_above() {
    for (dir, name) in [
        ("std/engine/e", "e"),
        ("std/kind/k", "k"),
        ("engines/r", "r"),
    ] {
        let e = planted("core/c", dir);
        assert!(
            e.contains(&format!(
                "`c` -> `{name}` (normal dependency): group `core` may not depend on higher group"
            )),
            "{dir}: {e}"
        );
    }
}

#[test]
fn a_plugin_never_depends_on_an_engine_root() {
    let e = planted("std/kind/k", "engines/r");
    assert!(
        e.contains(
            "`k` -> `r` (normal dependency): group `std/kind` may not depend on higher group `engines`"
        ),
        "{e}"
    );
}

#[test]
fn the_carved_out_directory_is_not_the_kind_tier() {
    // std/engine/e lives under `std/*` too: without the carve-out the two
    // entries would overlap.
    let o = run(TIERS, FULL).unwrap();
    assert!(
        !o.lines.iter().any(|l| l.contains("overlapping")),
        "{:?}",
        o.lines
    );
    let e = lines(
        &TIERS.replace("exclude_dirs = [\"std/engine\"]\n", ""),
        FULL,
    );
    assert!(
        e.contains("crate `e` is in groups `std/engine`") && e.contains("overlapping groups"),
        "{e}"
    );
}

#[test]
fn an_empty_tier_needs_allow_empty() {
    let only_core_and_kind: &[(&str, &str, &[&str])] =
        &[("core/c", "c", &[]), ("std/kind/k", "k", &["core/c"])];
    let o = run(TIERS, only_core_and_kind).unwrap();
    assert_eq!(o.violations + o.errors, 0, "{:?}", o.lines);
    let e = lines(
        &TIERS.replace("dir = \"engines\"\nallow_empty = true", "dir = \"engines\""),
        only_core_and_kind,
    );
    assert!(
        e.contains("group `engines`: `dir = \"engines\"` holds no workspace crate"),
        "{e}"
    );
    // The carve-out of the kind tier names a place that holds no crate yet:
    // never an error.
    assert!(!e.contains("exclude_dirs"), "{e}");
}

#[test]
fn allow_empty_also_admits_crates_and_exclude_globs_that_match_nothing() {
    let cfg = "[[group]]\nname = \"later\"\ncrates = [\"later-*\"]\nexclude = [\"later-x\"]\nallow_empty = true\n";
    let o = run(cfg, &[("core/c", "c", &[])]).unwrap();
    assert_eq!(o.violations + o.errors, 0, "{:?}", o.lines);
    let e = lines(
        &cfg.replace("allow_empty = true\n", ""),
        &[("core/c", "c", &[])],
    );
    assert!(e.contains("`later-*` matches no workspace crate"), "{e}");
    assert!(
        e.contains("`exclude` entry `later-x` matches no crate"),
        "{e}"
    );
}

#[test]
fn a_malformed_carve_out_names_its_line() {
    let e = lines(&TIERS.replace("[\"std/engine\"]", "[\"std/**\"]"), FULL);
    assert!(
        e.contains(
            ":14: group `std/kind`: `exclude_dirs` entry `std/**` is not a directory pattern"
        ),
        "{e}"
    );
}

#[test]
fn a_layer_carves_out_a_directory_too() {
    let cfg = "[[layer]]\nname = \"low\"\ndir = \"core\"\n\n[[layer]]\nname = \"kind\"\ndir = \"std/*\"\nexclude_dirs = [\"std/engine\"]\n\n[[layer]]\nname = \"block\"\ndir = \"std/engine\"\n";
    let e = lines(
        cfg,
        &[
            ("core/c", "c", &[]),
            ("std/kind/k", "k", &["core/c"]),
            ("std/engine/e", "e", &["std/kind/k"]),
        ],
    );
    // Layers are ordered too: block (last) may use kind; kind may not use block.
    assert!(!e.contains("overlapping"), "{e}");
    let e = lines(
        cfg,
        &[
            ("core/c", "c", &[]),
            ("std/engine/e", "e", &["core/c"]),
            ("std/kind/k", "k", &["std/engine/e"]),
        ],
    );
    assert!(
        e.contains(
            "`k` -> `e` (normal dependency): layer `kind` may not depend on higher layer `block`"
        ),
        "{e}"
    );
}

#[test]
fn a_group_denies_an_external_crate() {
    // Coral's engine roots: a composition root has no Verus dependency. A non-member path package counts as an
    // external crate here (no `path_packages`).
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // The external crate lives outside the workspace directory (a path dependency inside it would join the workspace).
    let ext = tempfile::tempdir().unwrap();
    let vstd = ext.path().join("vstd");
    std::fs::create_dir_all(vstd.join("src")).unwrap();
    let w = |rel: &str, text: &str| {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    w(
        "Cargo.toml",
        "[workspace]\nmembers = [\"core/c\", \"engines/r\"]\nresolver = \"2\"\n",
    );
    let pkg = |n: &str, deps: &str| {
        format!(
            "[package]\nname = \"{n}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\n{deps}"
        )
    };
    w(
        "ext/vstd/Cargo.toml",
        &format!("{}\n[workspace]\n", pkg("vstd", "")),
    );
    w("ext/vstd/src/lib.rs", "");
    w(
        "core/c/Cargo.toml",
        &pkg("c", "vstd = { path = \"../../ext/vstd\" }\n"),
    );
    w("core/c/src/lib.rs", "");
    w(
        "engines/r/Cargo.toml",
        &pkg(
            "r",
            "c = { path = \"../../core/c\" }\nvstd = { path = \"../../ext/vstd\" }\n",
        ),
    );
    w("engines/r/src/lib.rs", "");
    w(
        "strata.toml",
        "[[group]]\nname = \"core\"\ndir = \"core\"\n\n[[group]]\nname = \"engines\"\ndir = \"engines/{root}\"\n\
         external_deny = [\"vstd\"]\n",
    );
    let o = cargo_strata::run(Some(&root.join("Cargo.toml")), None).unwrap();
    let got = o.lines.join("\n");
    assert_eq!(o.violations, 1, "{got}");
    assert!(
        got.contains(
            "`r` -> `vstd` (normal dependency): group `engines` may not depend on external `vstd`"
        ),
        "{got}"
    );
}
