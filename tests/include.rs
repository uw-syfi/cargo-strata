//! `include`: layers split across files behave as one file, and every way an
//! included file can go wrong is refused with the file named.

use std::path::{Path, PathBuf};
use std::process::Command;

use cargo_strata::Outcome;

/// Workspace with crates `a`, `b`, `c`; `a` depends on `c`. Returns its root.
fn workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"a\", \"b\", \"c\"]\nresolver = \"2\"\n",
    );
    let pkg = |n: &str, deps: &str| {
        format!(
            "[package]\nname = \"{n}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\n{deps}"
        )
    };
    write(root, "a/Cargo.toml", &pkg("a", "c = { path = \"../c\" }\n"));
    write(root, "b/Cargo.toml", &pkg("b", ""));
    write(root, "c/Cargo.toml", &pkg("c", ""));
    for c in ["a", "b", "c"] {
        write(root, &format!("{c}/src/lib.rs"), "");
    }
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn run(root: &Path) -> Result<Outcome, String> {
    cargo_strata::run(
        Some(&root.join("Cargo.toml")),
        Some(&root.join("strata.toml")),
    )
}

/// Exit code and stderr of the binary on `root`.
fn exit(root: &Path) -> (Option<i32>, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_cargo-strata"))
        .arg("check")
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .arg("--config")
        .arg(root.join("strata.toml"))
        .output()
        .unwrap();
    (
        o.status.code(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

const LOW: &str = "[[layer]]\nname = \"low\"\ncrates = [\"a\"]\n";
const MID: &str = "[[layer]]\nname = \"mid\"\ncrates = [\"b\"]\n";
const HIGH: &str = "[[layer]]\nname = \"high\"\ncrates = [\"c\"]\n";

/// The single-file result, and the same layers split as main + directory +
/// single file.
fn single_and_split() -> (Outcome, Outcome) {
    let one = workspace();
    write(one.path(), "strata.toml", &format!("{LOW}\n{MID}\n{HIGH}"));
    let single = run(one.path()).unwrap();
    let two = workspace();
    write(
        two.path(),
        "strata.toml",
        &format!("include = [\"strata.d\", \"last.toml\"]\n\n{LOW}"),
    );
    write(two.path(), "strata.d/1-mid.toml", MID);
    write(two.path(), "strata.d/notes.txt", "not toml, ignored");
    write(two.path(), "last.toml", HIGH);
    (single, run(two.path()).unwrap())
}

#[test]
fn split_config_equals_single_file() {
    let (single, split) = single_and_split();
    // The fixture has a violation (a, low, uses c, high), so equality is not
    // two empty results.
    assert_eq!(single.violations, 1, "{:?}", single.lines);
    assert_eq!(single.lines, split.lines);
    assert_eq!(single.violations, split.violations);
    assert_eq!(single.warnings, split.warnings);

    // Negative control: the split order matters. With `high` included
    // before `low`, a's edge to c points down and is allowed.
    let w = workspace();
    write(w.path(), "strata.toml", "include = [\"strata.d\"]\n");
    write(w.path(), "strata.d/1-high.toml", HIGH);
    write(w.path(), "strata.d/2-low.toml", LOW);
    let reordered = run(w.path()).unwrap();
    assert_eq!(reordered.violations, 0, "{:?}", reordered.lines);
    assert_ne!(reordered.lines, single.lines);
}

#[test]
fn layer_diagnostics_name_the_included_file() {
    let w = workspace();
    write(
        w.path(),
        "strata.toml",
        &format!("include = [\"strata.d\"]\n\n{LOW}"),
    );
    write(
        w.path(),
        "strata.d/x.toml",
        "# comment\n[[layer]]\nname = \"x\"\ncrates = [\"b\", \"nope\"]\n",
    );
    let e = run(w.path()).unwrap_err();
    let f = w.path().join("strata.d/x.toml").display().to_string();
    assert!(
        e.contains(&format!(
            "{f}:4: layer `x`: `nope` matches no workspace crate"
        )),
        "{e}"
    );
    // A layer in the main file still reports the main file.
    let w2 = workspace();
    write(
        w2.path(),
        "strata.toml",
        "include = [\"strata.d\"]\n\n[[layer]]\nname = \"low\"\ncrates = [\"nope\"]\n",
    );
    write(w2.path(), "strata.d/x.toml", MID);
    let e = run(w2.path()).unwrap_err();
    let f = w2.path().join("strata.toml").display().to_string();
    assert!(
        e.contains(&format!(
            "{f}:5: layer `low`: `nope` matches no workspace crate"
        )),
        "{e}"
    );
}

#[test]
fn overlap_across_files_names_both_files() {
    let w = workspace();
    write(
        w.path(),
        "strata.toml",
        &format!("include = [\"more.toml\"]\n\n{LOW}"),
    );
    write(
        w.path(),
        "more.toml",
        "[[layer]]\nname = \"other\"\ncrates = [\"a\"]\n",
    );
    let e = run(w.path()).unwrap_err();
    let (main, more) = (w.path().join("strata.toml"), w.path().join("more.toml"));
    assert!(
        e.contains(&format!(
            "{}:3: crate `a` is in layers `low` ({}:5) and `other`: overlapping layers",
            more.display(),
            main.display()
        )),
        "{e}"
    );
}

fn file(w: &Path, rel: &str) -> PathBuf {
    w.join(rel)
}

#[test]
fn duplicate_layer_across_files_is_refused() {
    let w = workspace();
    write(w.path(), "strata.toml", "include = [\"strata.d\"]\n");
    write(w.path(), "strata.d/a.toml", &format!("{LOW}\n{MID}"));
    write(
        w.path(),
        "strata.d/b.toml",
        "[[layer]]\nname = \"mid\"\ncrates = [\"c\"]\n",
    );
    let e = run(w.path()).unwrap_err();
    assert_eq!(
        e,
        format!(
            "{}:2: layer `mid` is defined twice: also at {}:6",
            file(w.path(), "strata.d/b.toml").display(),
            file(w.path(), "strata.d/a.toml").display()
        )
    );
    let (code, stderr) = exit(w.path());
    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("layer `mid` is defined twice"), "{stderr}");

    // Main file against an included file is refused the same way.
    write(
        w.path(),
        "strata.toml",
        &format!("include = [\"strata.d/b.toml\"]\n\n{MID}"),
    );
    let e = run(w.path()).unwrap_err();
    assert!(e.contains("layer `mid` is defined twice: also at"), "{e}");
    assert!(e.contains("strata.toml:4"), "{e}");

    // Negative control: a distinct name is accepted.
    write(w.path(), "strata.toml", "include = [\"strata.d\"]\n");
    write(w.path(), "strata.d/b.toml", HIGH);
    run(w.path()).unwrap();
    assert_eq!(exit(w.path()).0, Some(1));
}

#[test]
fn duplicate_layer_within_one_included_file_is_refused() {
    let w = workspace();
    write(w.path(), "strata.toml", "include = [\"x.toml\"]\n");
    write(w.path(), "x.toml", &format!("{LOW}\n{LOW}"));
    let x = file(w.path(), "x.toml").display().to_string();
    let e = run(w.path()).unwrap_err();
    assert_eq!(
        e,
        format!("{x}:6: layer `low` is defined twice: also at {x}:2")
    );
    assert_eq!(exit(w.path()).0, Some(2));
    // Negative control.
    write(w.path(), "x.toml", &format!("{LOW}\n{MID}"));
    run(w.path()).unwrap();
}

#[test]
fn unknown_top_level_key_in_included_file_is_refused() {
    let w = workspace();
    write(w.path(), "strata.toml", "include = [\"x.toml\"]\n");
    write(w.path(), "x.toml", &format!("check_dev = true\n\n{LOW}"));
    let x = file(w.path(), "x.toml").display().to_string();
    let e = run(w.path()).unwrap_err();
    assert_eq!(
        e,
        format!(
            "{x}: top-level key `check_dev` is not allowed in an included file; it may hold only `[[layer]]` entries"
        )
    );
    assert_eq!(exit(w.path()).0, Some(2));
    // Other tables (groups, crates, a nested include) are refused too.
    for bad in [
        "[[group]]\nname = \"g\"\ncrates = [\"a\"]\n",
        "include = []\n",
    ] {
        write(w.path(), "x.toml", &format!("{bad}\n{LOW}"));
        let e = run(w.path()).unwrap_err();
        assert!(e.starts_with(&format!("{x}: top-level key")), "{e}");
    }
    // An unknown key inside a layer names the file too.
    write(w.path(), "x.toml", &format!("{LOW}typo = 1\n"));
    let e = run(w.path()).unwrap_err();
    assert!(
        e.starts_with(&format!("{x}: ")) && e.contains("typo"),
        "{e}"
    );
    // Negative control.
    write(w.path(), "x.toml", LOW);
    run(w.path()).unwrap();
}

#[test]
fn missing_include_path_is_refused() {
    let w = workspace();
    write(
        w.path(),
        "strata.toml",
        &format!("include = [\"strata.d\"]\n\n{LOW}"),
    );
    let e = run(w.path()).unwrap_err();
    let main = file(w.path(), "strata.toml").display().to_string();
    let d = file(w.path(), "strata.d").display().to_string();
    assert_eq!(
        e,
        format!("{main}: include `strata.d`: {d} is not a file or directory")
    );
    assert_eq!(exit(w.path()).0, Some(2));
    // Negative control: an empty directory is a valid include.
    std::fs::create_dir(w.path().join("strata.d")).unwrap();
    run(w.path()).unwrap();
}

#[test]
fn include_is_relative_to_the_config_file() {
    let w = workspace();
    write(
        w.path(),
        "conf/strata.toml",
        &format!("include = [\"d\"]\n\n{LOW}"),
    );
    write(w.path(), "conf/d/x.toml", HIGH);
    let o = cargo_strata::run(
        Some(&w.path().join("Cargo.toml")),
        Some(&w.path().join("conf/strata.toml")),
    )
    .unwrap();
    assert_eq!(o.violations, 1, "{:?}", o.lines);
}
