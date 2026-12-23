//! `report_unused_edges`: a `may_depend_on` entry no dependency uses is an
//! error naming its config line; the dependency kinds counted follow
//! `check_dev`, `check_build`, `check_optional` and `layer_dev`.

use std::path::Path;

use cargo_strata::Outcome;

/// Workspace with crates `a` (layer `top`), `b` (layer `mid`) and `c`
/// (layer `base`), where `a` depends on `b` with `kind`
/// (`dependencies`, `dev-dependencies` or `build-dependencies`). The layers
/// are in `strata.d/layers.toml`.
fn workspace(kind: &str, config: &str, layers: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"a\", \"b\", \"c\"]\nresolver = \"2\"\n",
    );
    let pkg = |n: &str, deps: &str| {
        format!("[package]\nname = \"{n}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n{deps}")
    };
    write(
        root,
        "a/Cargo.toml",
        &pkg("a", &format!("[{kind}]\nb = {{ path = \"../b\" }}\n")),
    );
    write(root, "b/Cargo.toml", &pkg("b", ""));
    write(root, "c/Cargo.toml", &pkg("c", ""));
    for c in ["a", "b", "c"] {
        write(root, &format!("{c}/src/lib.rs"), "");
    }
    write(root, "a/build.rs", "fn main() {}\n");
    write(
        root,
        "strata.toml",
        &format!("include = [\"strata.d\"]\n{config}\n"),
    );
    write(root, "strata.d/layers.toml", layers);
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn run(root: &Path) -> Outcome {
    cargo_strata::run(
        Some(&root.join("Cargo.toml")),
        Some(&root.join("strata.toml")),
    )
    .unwrap()
}

fn unused(o: &Outcome) -> Vec<String> {
    o.lines
        .iter()
        .filter(|l| l.starts_with("error[unused-edge]"))
        .cloned()
        .collect()
}

/// `top` may use `mid` and `base`; `a -> b` uses only `mid`.
const LAYERS: &str = r#"[[layer]]
name = "base"
crates = ["c"]
may_depend_on = ["base"]

[[layer]]
name = "mid"
crates = ["b"]
may_depend_on = ["mid"]

[[layer]]
name = "top"
crates = ["a"]
may_depend_on = [
    "top",
    "mid",
    "base",
]
"#;

const ON: &str = "report_unused_edges = true\ncheck_dev = true\nlayer_dev = true";

#[test]
fn unused_entry_is_reported_at_its_line() {
    let d = workspace("dependencies", ON, LAYERS);
    let o = run(d.path());
    let e = unused(&o);
    assert_eq!(e.len(), 1, "{}", o.lines.join("\n"));
    assert!(
        e[0].starts_with("error[unused-edge]: ")
            && e[0].ends_with("/strata.d/layers.toml:17: layer `top` may depend on `base`, but no crate of `top` depends on a crate of `base`; delete the entry"),
        "{}",
        e[0]
    );
    assert_eq!(o.violations, 1, "{}", o.lines.join("\n"));
}

#[test]
fn used_entries_and_self_entries_pass() {
    let used = LAYERS.replace("    \"base\",\n", "");
    let o = run(workspace("dependencies", ON, &used).path());
    assert_eq!(o.violations, 0, "{}", o.lines.join("\n"));
}

#[test]
fn off_by_default() {
    let o = run(workspace("dependencies", "check_dev = true", LAYERS).path());
    assert_eq!(o.violations, 0, "{}", o.lines.join("\n"));
}

#[test]
fn dev_edge_counts_when_the_layer_axis_judges_it() {
    let used = LAYERS.replace("    \"base\",\n", "");
    let o = run(workspace("dev-dependencies", ON, &used).path());
    assert_eq!(o.violations, 0, "{}", o.lines.join("\n"));
    // Not checked, or checked but outside the layer axis: no use.
    for cfg in [
        "report_unused_edges = true\ncheck_dev = false",
        "report_unused_edges = true\ncheck_dev = true\nlayer_dev = false",
    ] {
        let o = run(workspace("dev-dependencies", cfg, &used).path());
        let e = unused(&o);
        assert_eq!(e.len(), 1, "{cfg}: {}", o.lines.join("\n"));
        assert!(e[0].contains("layer `top` may depend on `mid`"), "{}", e[0]);
    }
}

#[test]
fn build_edge_counts_only_when_checked() {
    let used = LAYERS.replace("    \"base\",\n", "");
    let o = run(workspace("build-dependencies", ON, &used).path());
    assert_eq!(o.violations, 0, "{}", o.lines.join("\n"));
    let off = format!("{ON}\ncheck_build = false");
    let e = unused(&run(workspace("build-dependencies", &off, &used).path()));
    assert_eq!(e.len(), 1);
    assert!(e[0].contains("layer `top` may depend on `mid`"), "{}", e[0]);
}

#[test]
fn groups_are_judged_too() {
    let groups = r#"report_unused_edges = true

[[group]]
name = "app"
crates = ["a"]
may_depend_on = ["lib", "app"]

[[group]]
name = "lib"
crates = ["b", "c"]
may_depend_on = ["app"]
"#;
    let o = run(workspace("dependencies", groups, "").path());
    let e = unused(&o);
    assert_eq!(e.len(), 1, "{}", o.lines.join("\n"));
    assert!(
        e[0].contains("/strata.toml:12: group `lib` may depend on `app`"),
        "{}",
        e[0]
    );
}

#[test]
fn a_single_workspace_entry_is_judged_with_manifest_path() {
    // `[[workspace]]` matching one directory, checked with `--manifest-path`:
    // that run sees every edge, so it judges unused entries.
    let d = workspace(
        "dependencies",
        &format!("{ON}\n\n[[workspace]]\ndir = \".\""),
        LAYERS,
    );
    let e = unused(&run(d.path()));
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(
        e[0].contains("layer `top` may depend on `base`"),
        "{}",
        e[0]
    );
}

#[test]
fn an_entry_with_report_unused_false_is_not_judged() {
    // `top`'s list is a fixed rule: its unused `base` entry is not reported; `mid`, still judged, would be.
    let fixed = LAYERS.replace(
        "name = \"top\"\n",
        "name = \"top\"\nreport_unused = false\n",
    );
    let o = run(workspace("dependencies", ON, &fixed).path());
    assert_eq!(o.violations, 0, "{}", o.lines.join("\n"));
    let both = fixed.replace(
        "may_depend_on = [\"mid\"]",
        "may_depend_on = [\"mid\", \"base\"]",
    );
    let o = run(workspace("dependencies", ON, &both).path());
    let e = unused(&o);
    assert_eq!(e.len(), 1, "{}", o.lines.join("\n"));
    assert!(
        e[0].contains("layer `mid` may depend on `base`"),
        "{}",
        e[0]
    );
}

#[test]
fn report_unused_takes_only_false() {
    let on = LAYERS.replace("name = \"top\"\n", "name = \"top\"\nreport_unused = true\n");
    let r = cargo_strata::run(
        Some(&workspace("dependencies", ON, &on).path().join("Cargo.toml")),
        None,
    );
    let text = match r {
        Err(e) => e,
        Ok(o) => o.lines.join("\n"),
    };
    assert!(
        text.contains("`report_unused = true` is the default"),
        "{text}"
    );
}
