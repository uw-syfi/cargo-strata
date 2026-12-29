//! `[files]`: each file git tracks stands in a crate or in a named place.
//! Each finding has a planted fault here, and the tree without it passes.

use std::path::Path;
use std::process::Command;

const CONFIG: &str = "[files]\nplaces = [\".\", \"docs/*\", \"data/**\"]\n";

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn git(root: &Path, args: &[&str]) {
    let ok = Command::new("git").arg("-C").arg(root).args(args).status();
    assert!(ok.unwrap().success(), "git {args:?}");
}

/// A workspace of one crate, `std/plug`, with a page, data and `more`.
fn tree(config: &str, more: &[&str]) -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let root = t.path();
    write(
        root,
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"std/*\"]\nexclude = [\"std/old\"]\n",
    );
    write(
        root,
        "std/plug/Cargo.toml",
        "[package]\nname = \"plug\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(root, "std/plug/src/lib.rs", "");
    write(root, "std/plug/tests/data/a.txt", "");
    write(root, "docs/guide/a.md", "");
    write(root, "data/runs/one/a.txt", "");
    write(root, "strata.toml", config);
    write(root, ".gitignore", "target\nCargo.lock\n");
    for f in more {
        write(root, f, "");
    }
    git(root, &["init", "-q"]);
    git(root, &["add", "-A"]);
    t
}

fn run(root: &Path) -> Result<(Vec<String>, Vec<String>), String> {
    let out = cargo_strata::run(
        Some(&root.join("Cargo.toml")),
        Some(&root.join("strata.toml")),
    )?;
    assert_eq!(out.lines.len(), out.violations + out.errors);
    Ok((out.lines, out.warnings))
}

#[test]
fn every_file_in_a_crate_or_a_place_passes() {
    let t = tree(CONFIG, &[]);
    assert_eq!(run(t.path()).unwrap(), (vec![], vec![]));
}

#[test]
fn what_a_moved_crate_leaves_is_refused() {
    let t = tree(
        CONFIG,
        &[
            "std/old/src/a.rs",
            "std/old/src/b.rs",
            "docs/a.md",
            "docs/guide/deep/a.md",
            "tool/x.sh",
        ],
    );
    let (lines, _) = run(t.path()).unwrap();
    let starts: Vec<_> = lines
        .iter()
        .map(|l| l.split(": in no").next().unwrap())
        .collect();
    assert_eq!(
        starts,
        [
            "error[place]: docs/a.md",
            "error[place]: docs/guide/deep/a.md",
            "error[place]: std/old/src/a.rs and 1 more here",
            "error[place]: tool/x.sh",
        ]
    );
}

#[test]
fn only_what_git_tracks_and_the_tree_has_is_judged() {
    let t = tree(CONFIG, &["std/old/a.rs"]);
    std::fs::remove_file(t.path().join("std/old/a.rs")).unwrap();
    write(t.path(), "notes/mine.txt", "");
    assert_eq!(run(t.path()).unwrap().0, Vec::<String>::new());
}

#[test]
fn a_place_that_holds_nothing_is_refused() {
    let t = tree(
        "[files]\nplaces = [\".\", \"docs/*\", \"data/**\", \"std/plug\", \"gone\"]\n",
        &[],
    );
    let (lines, _) = run(t.path()).unwrap();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("error[place-entry]: [files] places `std/plug` holds no file"));
    assert!(lines[1].contains("`gone`"));
}

#[test]
fn a_crate_at_the_root_holds_its_own_folder_alone() {
    let t = tree(
        "[files]\nplaces = [\"docs/*\", \"data/**\"]\n",
        &["src/lib.rs"],
    );
    write(
        t.path(),
        "Cargo.toml",
        "[package]\nname = \"top\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[workspace]\nmembers = [\"std/*\"]\n",
    );
    let (lines, _) = run(t.path()).unwrap();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("error[place]: src/lib.rs"));
}

#[test]
fn a_tree_without_git_is_not_judged_and_says_so() {
    let t = tree(CONFIG, &["std/old/a.rs"]);
    std::fs::remove_dir_all(t.path().join(".git")).unwrap();
    let (lines, warnings) = run(t.path()).unwrap();
    assert_eq!(lines, Vec::<String>::new());
    assert!(
        warnings.iter().any(|w| w.contains("[files]")),
        "{warnings:?}"
    );
}

#[test]
fn bad_tables() {
    for (places, says) in [
        ("\"docs\", \"docs\"", "twice"),
        ("\"docs/{x}\"", "a capture binds nothing"),
        ("\"docs/**/x\"", "`**` is not supported"),
        ("\"../x\"", "`..` is not allowed"),
        ("\"./**\"", "the whole root is no place"),
        ("\"/**\"", "the whole root is no place"),
    ] {
        let t = tree(&format!("[files]\nplaces = [{places}]\n"), &[]);
        let e = run(t.path()).unwrap_err();
        assert!(
            e.contains(says) && e.contains("strata.toml"),
            "{places}: {e}"
        );
    }
}
