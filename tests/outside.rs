//! `[outside]` and `cargo strata crates`: a workspace that builds on another
//! one. Each finding has a planted fault here that it must name, and the same
//! workspace without the fault passes.

use cargo_metadata::Metadata;
use cargo_strata::config::Outside;
use cargo_strata::outside::{Classes, check, list};
use cargo_strata::{Outcome, metadata};
use std::path::Path;

const CLASSES: &str = r#"
[ast.rules.other]
kind = "forbid"
[ast.rules.crate-classes]
kind = "crate_classes"
level = "deny"
trusted = ["core/tcb"]
proposer = ["kernels"]
shell = ["session", "fakes"]
[ast.rules.crate-classes.tiers]
ground = ["core/reals", "vstd"]
data = "wire-data-only.toml"
assembly = ["open"]
"#;

const CONFIG: &str = "[outside]\nhome = \"../home\"\nclasses = \"lint/classes.toml\"\ndata = [\"wire/*\"]\n\n\
[[outside.may_use]]\ncrate = \"engine\"\nuses = \"session\"\nreason = \"plain code that no proof speaks of\"\n";

const PROVED: &str = "[package.metadata.verus]\nverify = true\n";

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// The package `name` at `dir`; `more` follows its `[package]` keys.
fn package(root: &Path, dir: &str, name: &str, more: &str) {
    let head = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    write(root, &format!("{dir}/Cargo.toml"), &(head + more));
    write(root, &format!("{dir}/src/lib.rs"), "");
}

fn uses(name: &str, path: &str) -> String {
    format!("[dependencies.{name}]\npath = \"{path}\"\n")
}

/// The home, and beside it the workspace `ext`: `plugin` and `engine` are
/// proved, `model` is not. `plugin` gets `more` at the end of its manifest.
fn workspaces(more: &str) -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let root = t.path();
    write(
        root,
        "home/Cargo.toml",
        "[workspace]\nresolver = \"2\"\nexclude = [\"stray\"]\nmembers = [\"core/*\", \"wire/*\", \"kernels\", \"session\", \"fakes\", \"open\", \"new\"]\n",
    );
    write(root, "home/lint/classes.toml", CLASSES);
    package(root, "home/core/ir", "ir", PROVED);
    package(root, "home/core/tcb", "tcb", PROVED);
    package(root, "home/core/reals", "reals", "");
    package(root, "home/wire/words", "words", "");
    package(root, "home/kernels", "kernels", "");
    package(root, "home/session", "session", "");
    package(root, "home/fakes", "fakes", "");
    package(root, "home/open", "open", PROVED);
    package(root, "home/new", "new", "");
    package(root, "home/stray", "stray", PROVED);
    package(root, "nowhere/helper", "helper", PROVED);
    write(
        root,
        "ext/Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"plugin\", \"engine\", \"parts/model\"]\n",
    );
    write(root, "ext/strata.toml", CONFIG);
    let good = uses("ir", "../../home/core/ir")
        + &uses("reals", "../../home/core/reals")
        + &uses("words", "../../home/wire/words");
    package(root, "ext/plugin", "plugin", &(PROVED.to_string() + &good));
    let m = root.join("ext/plugin/Cargo.toml");
    let text = std::fs::read_to_string(&m).unwrap();
    // A line for `[package]`, or whole tables.
    let text = if more.starts_with('[') {
        text + more
    } else {
        text.replace("[package]\n", &format!("[package]\n{more}"))
    };
    std::fs::write(&m, text).unwrap();
    let on = uses("plugin", "../plugin") + &uses("session", "../../home/session");
    package(root, "ext/engine", "engine", &(PROVED.to_string() + &on));
    package(
        root,
        "ext/parts/model",
        "model",
        &uses("kernels", "../../../home/kernels"),
    );
    t
}

fn run(t: &tempfile::TempDir) -> Result<Outcome, String> {
    cargo_strata::run(Some(&t.path().join("ext/Cargo.toml")), None)
}

/// The findings, each without `error`.
fn found(t: &tempfile::TempDir) -> Vec<String> {
    let o = run(t).unwrap();
    assert_eq!(o.violations, o.lines.len());
    o.lines
        .iter()
        .map(|l| l.strip_prefix("error").unwrap().to_string())
        .collect()
}

#[test]
fn a_workspace_that_stands_on_code_somebody_reads_passes() {
    assert_eq!(found(&workspaces("")), [""; 0]);
}

#[test]
fn each_planted_fault_is_refused_by_its_name() {
    let home = |name: &str, dir: &str| uses(name, &format!("../../home/{dir}"));
    let promise = |name: &str, why: &str| {
        format!("[unseen-promise]: plugin is proved, and uses {name}, which is {why}")
    };
    for (fault, want) in [
        (
            "build = \"src/lib.rs\"\n".to_string(),
            "[unseen-build-script]: plugin has a build script: it writes code that no rule reads"
                .to_string(),
        ),
        (
            "[lib]\nproc-macro = true\n".to_string(),
            "[unseen-macro]: plugin is a macro crate: it writes code that no rule reads"
                .to_string(),
        ),
        (
            uses("model", "../parts/model"),
            promise("model", "not proved"),
        ),
        (home("tcb", "core/tcb"), promise("tcb", "trusted")),
        (home("kernels", "kernels"), promise("kernels", "proposer")),
        (home("fakes", "fakes"), promise("fakes", "shell")),
        (
            home("open", "open"),
            promise("open", "an assembly of trusted ones"),
        ),
        (home("new", "new"), promise("new", "in no class")),
        // What `engine` may use is not allowed to another.
        (home("session", "session"), promise("session", "shell")),
        // In the form of one target, and as a build-dependency.
        (
            "[target.'cfg(windows)'.dependencies]\ntcb = { path = \"../../home/core/tcb\" }\n"
                .to_string(),
            promise("tcb", "trusted"),
        ),
        (
            "[build-dependencies]\ntcb = { path = \"../../home/core/tcb\" }\n".to_string(),
            promise("tcb", "trusted"),
        ),
    ] {
        assert_eq!(found(&workspaces(&fault)), [want], "{fault}");
    }
}

#[test]
fn a_path_package_of_neither_workspace_is_refused() {
    let t = workspaces(&uses("helper", "../../nowhere/helper"));
    let at = std::fs::canonicalize(t.path().join("nowhere/helper")).unwrap();
    let want = format!(
        "[unseen-path]: helper, in {}, is a member of neither workspace",
        at.display()
    );
    assert_eq!(found(&t), [want]);
    // Below the home's directory, and no member of its workspace.
    let got = found(&workspaces(&uses("stray", "../../home/stray")));
    assert!(
        got.len() == 1 && got[0].starts_with("[unseen-path]: stray, in "),
        "{got:?}"
    );
}

#[test]
fn a_dev_dependency_is_no_use() {
    let dev = "[dev-dependencies]\ntcb = { path = \"../../home/core/tcb\" }\n";
    assert_eq!(found(&workspaces(dev)), [""; 0]);
}

#[test]
fn an_entry_that_allows_nothing_is_refused() {
    let t = workspaces("");
    let row = "[[outside.may_use]]\ncrate = \"plugin\"\nuses = \"kernels\"\nreason = \"x\"\n";
    write(t.path(), "ext/strata.toml", &(CONFIG.to_string() + row));
    let want = "[unseen-table]: plugin uses kernels with nothing to allow: take the entry out";
    assert_eq!(found(&t), [want]);
}

#[test]
fn a_config_that_says_nothing_is_an_error() {
    let session = "uses = \"session\"\nreason = \"plain code that no proof speaks of\"\n";
    let again = format!("[[outside.may_use]]\ncrate = \"engine\"\n{session}");
    for (config, want) in [
        (
            CONFIG.replace("plain code that no proof speaks of", " "),
            "no reason",
        ),
        (CONFIG.to_string() + &again, "named twice"),
        (CONFIG.replace("reason", "why"), "unknown field `why`"),
        (
            CONFIG.replace("\"wire/*\"", "\"wire/{x\""),
            "[outside] data `wire/{x`",
        ),
        (
            CONFIG.replace("lint/classes.toml", "lint/none.toml"),
            "cannot read",
        ),
        (
            CONFIG.replace("lint/classes.toml", "Cargo.toml"),
            "not one rule of kind `crate_classes`",
        ),
        (CONFIG.replace("../home", "../nohome"), "cannot read"),
        (
            format!("[[workspace]]\ndir = \".\"\n\n{CONFIG}"),
            "it does not go with `[[workspace]]`",
        ),
    ] {
        let t = workspaces("");
        write(t.path(), "ext/strata.toml", &config);
        let e = run(&t).expect_err(want);
        assert!(e.contains(want), "{want}: {e}");
    }
}

/// `meta` with a package from a registry that the member `plugin` (or no one
/// when `user` is false) is built from.
fn with_package(meta: &Metadata, name: &str, kind: &str, source: &str, user: bool) -> Metadata {
    let mut m = serde_json::to_value(meta).unwrap();
    let id = format!("{source}#{name}@1.0.0");
    let mut p = m["packages"][0].clone();
    p["name"] = name.into();
    p["version"] = "1.0.0".into();
    p["id"] = id.clone().into();
    p["source"] = source.into();
    p["manifest_path"] = format!("/r/{name}/Cargo.toml").into();
    p["metadata"] = serde_json::json!({"verus": {"verify": true}});
    p["targets"][0]["kind"] = serde_json::json!([kind]);
    m["packages"].as_array_mut().unwrap().push(p);
    for n in m["resolve"]["nodes"].as_array_mut().unwrap() {
        if user && n["id"].as_str().unwrap().contains("ext/plugin") {
            let dep = serde_json::json!({"name": name, "pkg": id, "dep_kinds": [{"kind": null, "target": null}]});
            n["deps"].as_array_mut().unwrap().push(dep);
        }
    }
    serde_json::from_value(m).unwrap()
}

#[test]
fn a_package_is_one_that_the_home_is_built_with() {
    let t = workspaces("");
    let read = |d: &str| metadata::full(Some(&t.path().join(d).join("Cargo.toml"))).unwrap();
    let (ext, home) = (read("ext"), read("home"));
    let o: Outside = toml::from_str::<cargo_strata::config::Config>(CONFIG)
        .unwrap()
        .outside
        .unwrap();
    let classes: Classes = cargo_strata::outside::classes("c", CLASSES).unwrap();
    let asks = |e: &Metadata, o: &Outside| -> Vec<String> {
        let home = with_package(&home, "vstd", "lib", "git+v", false);
        let home = with_package(&home, "serde", "lib", "registry+r", false);
        check(e, &home, o, &classes)
            .unwrap()
            .into_iter()
            .map(|f| format!("{}: {}", f.kind, f.msg))
            .collect()
    };
    assert_eq!(
        asks(&with_package(&ext, "vstd", "lib", "git+v", true), &o),
        [""; 0]
    );
    for kind in ["custom-build", "proc-macro", "lib"] {
        let got = asks(&with_package(&ext, "evil", kind, "registry+r", false), &o);
        assert_eq!(
            got,
            ["unseen-package: evil 1.0.0 of registry+r: the home workspace is not built with it"]
        );
    }
    assert_eq!(
        asks(&with_package(&ext, "serde", "lib", "registry+r", false), &o),
        [""; 0]
    );
    // The name and the version of one of the home's, from another place.
    let got = asks(&with_package(&ext, "serde", "lib", "git+x", false), &o);
    assert_eq!(
        got,
        ["unseen-package: serde 1.0.0 of git+x: the home workspace is not built with it"]
    );
    // A package's own word that it is proved counts for nothing.
    let serde = with_package(&ext, "serde", "lib", "registry+r", true);
    let want =
        "unseen-promise: plugin is proved, and uses serde, which is a package that nobody proved";
    assert_eq!(asks(&serde, &o), [want]);
    let mut allowed = o.clone();
    allowed.may_use.push(cargo_strata::config::MayUse {
        krate: "plugin".into(),
        uses: "serde".into(),
        reason: "why".into(),
    });
    assert_eq!(asks(&serde, &allowed), [""; 0]);
}

#[test]
fn a_read_without_a_graph_is_an_error() {
    let t = workspaces("");
    let read = |d: &str| metadata::members(Some(&t.path().join(d).join("Cargo.toml"))).unwrap();
    let e = check(
        &read("ext"),
        &read("home"),
        &Outside::default(),
        &Classes::default(),
    );
    assert_eq!(e.unwrap_err(), "cargo metadata gave no resolve graph");
}

#[test]
fn the_crates_of_a_workspace_are_listed() {
    let t = workspaces("[dev-dependencies]\ntcb = { path = \"../../home/core/tcb\" }\n");
    let meta = metadata::full(Some(&t.path().join("ext/Cargo.toml"))).unwrap();
    let home = std::fs::canonicalize(t.path().join("home")).unwrap();
    let at = |name: &str, dir: &str| format!("{name} {}/{dir}", home.display());
    assert_eq!(
        list(&meta, false, &[]).unwrap(),
        ["engine engine", "model parts/model", "plugin plugin"]
    );
    assert_eq!(
        list(&meta, true, &[]).unwrap(),
        ["engine engine", "plugin plugin"]
    );
    let ir = [at("ir", "core/ir"), at("reals", "core/reals")];
    let mut want = vec![
        ir[0].clone(),
        "plugin plugin".into(),
        ir[1].clone(),
        at("words", "wire/words"),
    ];
    assert_eq!(list(&meta, false, &["plugin".into()]).unwrap(), want);
    want.insert(0, "engine engine".into());
    want.insert(4, at("session", "session"));
    assert_eq!(list(&meta, false, &["engine".into()]).unwrap(), want);
    let e = list(&meta, false, &["ir".into()]).unwrap_err();
    assert_eq!(e, "`ir` is no member of the workspace");
}

#[test]
fn the_command_lists_and_refuses_unknown_words() {
    let t = workspaces("");
    let ask = |args: &[&str]| {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_cargo-strata"));
        let r = c
            .args(["strata", "crates"])
            .args(args)
            .current_dir(t.path().join("ext"));
        let r = r.output().unwrap();
        (r.status.code(), String::from_utf8(r.stdout).unwrap())
    };
    assert_eq!(
        ask(&["--verified"]),
        (Some(0), "engine engine\nplugin plugin\n".into())
    );
    assert_eq!(ask(&["--verfied"]).0, Some(2));
    assert_eq!(ask(&["--built-from", "nobody"]).0, Some(2));
}
