//! `[reach]`: members under `dirs` must be reachable from a root through
//! normal and build edges, or carry an exemption file; expired, stale and
//! malformed exemptions are errors.

use std::path::Path;

use cargo_strata::Outcome;

/// Workspace: `app` (the root, under `bin/`) and libraries `lib/a`, `lib/b`,
/// `lib/c`. `app_deps` is the body of app's manifest after `[package]`.
fn workspace(app_deps: &str, reach: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"bin/app\", \"lib/a\", \"lib/b\", \"lib/c\"]\nresolver = \"2\"\n",
    );
    let pkg = |n: &str, deps: &str| {
        format!("[package]\nname = \"{n}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n{deps}")
    };
    write(root, "bin/app/Cargo.toml", &pkg("app", app_deps));
    write(root, "bin/app/src/main.rs", "fn main() {}\n");
    write(root, "bin/app/build.rs", "fn main() {}\n");
    write(
        root,
        "lib/a/Cargo.toml",
        &pkg("a", "[dependencies]\nb = { path = \"../b\" }\n"),
    );
    for c in ["b", "c"] {
        write(root, &format!("lib/{c}/Cargo.toml"), &pkg(c, ""));
    }
    for c in ["a", "b", "c"] {
        write(root, &format!("lib/{c}/src/lib.rs"), "");
    }
    write(root, "strata.toml", reach);
    dir
}

const REACH: &str = "[reach]\nroots = [\"app\"]\ndirs = [\"lib\"]\nallow_dir = \"reach.d\"\n";

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn entry(root: &Path, krate: &str, expires: &str) {
    write(
        root,
        &format!("reach.d/{krate}.toml"),
        &format!(
            "crate = \"{krate}\"\nowner = \"lead\"\nexpires = \"{expires}\"\nreason = \"wire or delete\"\n"
        ),
    );
}

fn run(root: &Path) -> Result<Outcome, String> {
    cargo_strata::run(
        Some(&root.join("Cargo.toml")),
        Some(&root.join("strata.toml")),
    )
}

fn found(o: &Outcome) -> Vec<String> {
    o.lines
        .iter()
        .filter(|l| l.starts_with("error[unreachable]") || l.starts_with("error[reach-"))
        .cloned()
        .collect()
}

const A: &str = "[dependencies]\na = { path = \"../../lib/a\" }\n";
const FUTURE: &str = "2999-01-01T00:00-08:00";

#[test]
fn unreachable_crate_is_reported() {
    let w = workspace(A, REACH);
    let o = run(w.path()).unwrap();
    let f = found(&o);
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(
        f[0].starts_with(
            "error[unreachable]: lib/c/Cargo.toml: `c` is reachable from no root (`app`)"
        ),
        "{f:?}"
    );
    assert!(f[0].contains("reach.d/c.toml"), "{f:?}");
    assert_eq!(o.violations, 1);
}

#[test]
fn transitive_and_build_edges_reach() {
    let deps = "[dependencies]\na = { path = \"../../lib/a\" }\n\n[build-dependencies]\nc = { path = \"../../lib/c\" }\n";
    let o = run(workspace(deps, REACH).path()).unwrap();
    assert!(found(&o).is_empty(), "{:?}", o.lines);
}

#[test]
fn dev_edge_does_not_reach() {
    let deps = "[dependencies]\na = { path = \"../../lib/a\" }\n\n[dev-dependencies]\nc = { path = \"../../lib/c\" }\n";
    let f = found(&run(workspace(deps, REACH).path()).unwrap());
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(f[0].contains("`c` is reachable from no root"), "{f:?}");
}

#[test]
fn removing_the_wiring_edge_reports_the_whole_subtree() {
    let f = found(&run(workspace("", REACH).path()).unwrap());
    assert_eq!(f.len(), 3, "{f:?}");
}

#[test]
fn live_exemption_passes() {
    let w = workspace(A, REACH);
    entry(w.path(), "c", FUTURE);
    let o = run(w.path()).unwrap();
    assert!(found(&o).is_empty(), "{:?}", o.lines);
}

#[test]
fn expired_exemption_fails() {
    let w = workspace(A, REACH);
    entry(w.path(), "c", "2020-01-01T00:00-08:00");
    let f = found(&run(w.path()).unwrap());
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(f[0].starts_with("error[reach-expired]: reach.d/c.toml: the exemption of `c` (owner lead) expired at 2020-01-01T00:00-08:00"), "{f:?}");
}

#[test]
fn exemption_of_reachable_crate_is_stale() {
    let w = workspace(A, REACH);
    entry(w.path(), "c", FUTURE);
    entry(w.path(), "b", FUTURE);
    let f = found(&run(w.path()).unwrap());
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(f[0].starts_with("error[reach-stale]: reach.d/b.toml: crate `b` is reachable from `app` now; delete this entry"), "{f:?}");
}

#[test]
fn exemption_of_missing_crate_is_stale() {
    let w = workspace(A, REACH);
    entry(w.path(), "c", FUTURE);
    entry(w.path(), "gone", FUTURE);
    let f = found(&run(w.path()).unwrap());
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(
        f[0].starts_with(
            "error[reach-stale]: reach.d/gone.toml: crate `gone` is not a workspace member"
        ),
        "{f:?}"
    );
}

#[test]
fn malformed_exemptions_are_errors() {
    let w = workspace(A, REACH);
    write(
        w.path(),
        "reach.d/c.toml",
        "crate = \"b\"\nowner = \"x\"\nexpires = \"2999-01-01T00:00Z\"\nreason = \"r\"\n",
    );
    write(
        w.path(),
        "reach.d/d.toml",
        "crate = \"d\"\nowner = \"x\"\nexpires = \"2999-01-01\"\nreason = \"r\"\n",
    );
    write(
        w.path(),
        "reach.d/e.toml",
        "crate = \"e\"\nexpires = \"2999-01-01T00:00Z\"\nreason = \"r\"\n",
    );
    let o = run(w.path()).unwrap();
    let f = found(&o);
    assert!(
        f.iter()
            .any(|l| l.contains("reach.d/c.toml: names crate `b`; the file must be `b.toml`")),
        "{f:?}"
    );
    assert!(
        f.iter()
            .any(|l| l.starts_with("error[reach-entry]: reach.d/d.toml: expires:")),
        "{f:?}"
    );
    assert!(
        f.iter()
            .any(|l| l.starts_with("error[reach-entry]: reach.d/e.toml: not an exemption")),
        "{f:?}"
    );
    // `c` stays unexempt: its file names another crate.
    assert!(
        f.iter()
            .any(|l| l.starts_with("error[unreachable]: lib/c/Cargo.toml")),
        "{f:?}"
    );
    assert_eq!(o.errors, 3);
}

#[test]
fn excluded_crate_is_not_judged() {
    let cfg = format!("{REACH}exclude = [\"c\"]\n");
    let o = run(workspace(A, &cfg).path()).unwrap();
    assert!(found(&o).is_empty(), "{:?}", o.lines);
}

#[test]
fn unknown_root_or_dir_is_a_config_error() {
    let cfg = "[reach]\nroots = [\"nope\"]\ndirs = [\"lib\", \"none\"]\n";
    let e = run(workspace(A, cfg).path()).unwrap_err();
    assert!(
        e.contains("[reach] root `nope` matches no workspace member"),
        "{e}"
    );
    assert!(
        e.contains("[reach] dir `none` holds no workspace member"),
        "{e}"
    );
}
