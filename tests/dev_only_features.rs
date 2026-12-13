//! `dev_only_features`: a listed feature may be enabled only from
//! [dev-dependencies]. Negative controls: a normal dependency, a build
//! dependency, a default feature kept on, and an unlisted feature forwarding to
//! the listed one are each refused; a dev-dependency and a listed forward pass.

use std::path::Path;

use cargo_strata::Outcome;

/// Workspace with `b` (feature `ts`, optionally a default) and `a` whose
/// manifest tail is `a_tail`; `strata.toml` lists `listed`.
fn workspace(a_tail: &str, b_default: bool, listed: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"2\"\n",
    );
    let pkg = |n: &str, rest: &str| {
        format!("[package]\nname = \"{n}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n{rest}")
    };
    let b_feats = if b_default {
        "[features]\ndefault = [\"ts\"]\nts = []\n"
    } else {
        "[features]\nts = []\n"
    };
    write(root, "b/Cargo.toml", &pkg("b", b_feats));
    write(root, "a/Cargo.toml", &pkg("a", a_tail));
    for c in ["a", "b"] {
        write(root, &format!("{c}/src/lib.rs"), "");
    }
    write(root, "a/build.rs", "fn main() {}\n");
    write(
        root,
        "strata.toml",
        &format!("dev_only_features = [{listed}]\n"),
    );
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

fn findings(o: &Outcome) -> Vec<String> {
    o.lines
        .iter()
        .filter(|l| l.starts_with("error[dev-only-feature]"))
        .cloned()
        .collect()
}

const LISTED: &str = "\"b/ts\"";

#[test]
fn dev_dependency_may_enable_it() {
    let d = workspace(
        "[dev-dependencies]\nb = { path = \"../b\", features = [\"ts\"] }\n",
        false,
        LISTED,
    );
    let o = run(d.path()).unwrap();
    assert!(findings(&o).is_empty(), "{:?}", o.lines);
}

#[test]
fn normal_dependency_is_refused() {
    let d = workspace(
        "[dependencies]\nb = { path = \"../b\", features = [\"ts\"] }\n",
        false,
        LISTED,
    );
    let f = findings(&run(d.path()).unwrap());
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(
        f[0].contains("a/Cargo.toml")
            && f[0].contains("`b/ts`")
            && f[0].contains("normal dependency"),
        "{f:?}"
    );
}

#[test]
fn build_dependency_is_refused() {
    let d = workspace(
        "[build-dependencies]\nb = { path = \"../b\", features = [\"ts\"] }\n",
        false,
        LISTED,
    );
    let f = findings(&run(d.path()).unwrap());
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(f[0].contains("build dependency"), "{f:?}");
}

#[test]
fn renamed_and_optional_dependencies_are_refused() {
    let d = workspace(
        "[dependencies]\nbee = { package = \"b\", path = \"../b\", optional = true, features = [\"ts\"] }\n",
        false,
        LISTED,
    );
    assert_eq!(findings(&run(d.path()).unwrap()).len(), 1);
}

#[test]
fn default_feature_kept_on_is_refused() {
    let d = workspace("[dependencies]\nb = { path = \"../b\" }\n", true, LISTED);
    let f = findings(&run(d.path()).unwrap());
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(f[0].contains("default feature"), "{f:?}");
    let off = workspace(
        "[dependencies]\nb = { path = \"../b\", default-features = false }\n",
        true,
        LISTED,
    );
    assert!(findings(&run(off.path()).unwrap()).is_empty());
}

#[test]
fn forward_from_an_unlisted_feature_is_refused_and_a_listed_one_passes() {
    let tail = "[dependencies]\nb = { path = \"../b\", optional = true }\n\n[features]\nfwd = [\"b/ts\"]\nweak = [\"b?/ts\"]\n";
    let d = workspace(tail, false, LISTED);
    let f = findings(&run(d.path()).unwrap());
    assert_eq!(f.len(), 2, "{f:?}");
    assert!(
        f.iter().any(|l| l.contains("feature `fwd`"))
            && f.iter().any(|l| l.contains("feature `weak`")),
        "{f:?}"
    );
    let d = workspace(
        "[dependencies]\nb = { path = \"../b\" }\n\n[features]\nfwd = [\"b/ts\"]\n",
        false,
        "\"b/ts\", \"a/fwd\"",
    );
    assert!(findings(&run(d.path()).unwrap()).is_empty());
}

#[test]
fn bad_entries_are_config_errors() {
    let d = workspace("", false, "\"b-ts\"");
    assert!(run(d.path()).unwrap_err().contains("not `crate/feature`"));
    let d = workspace("", false, "\"b/nope\"");
    assert!(run(d.path()).unwrap_err().contains("no feature `nope`"));
    let d = workspace("", false, "\"zz/ts\"");
    assert!(run(d.path()).unwrap_err().contains("no local crate `zz`"));
}
