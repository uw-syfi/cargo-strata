//! `dir` and `exclude_dirs` on a `[[crate]]` rule: a `deny_reach` limited to
//! the crates living under a directory, minus carve-outs (every plugin kind
//! but `policy` may not reach the engine). Negative controls for the reach,
//! the carve-out, a reach through another crate, and each config error.

use cargo_strata::Outcome;

/// Plugins under `std/<kind>` but `std/policy` may not reach `engine`.
const RULE: &str = r#"
[[crate]]
name = "*"
dir = "std/*"
exclude_dirs = ["std/engine", "std/policy"]
deny_reach = ["engine"]
"#;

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

const BASE: &[(&str, &str, &[&str])] = &[
    ("std/engine/engine", "engine", &[]),
    ("std/engine/block", "block", &["std/engine/engine"]),
    ("std/policy/radix", "radix", &["std/engine/engine"]),
    ("std/models/m", "m", &[]),
    ("engines/root", "root", &["std/engine/engine"]),
];

fn with(
    extra: (&'static str, &'static str, &'static [&'static str]),
) -> Vec<(&'static str, &'static str, &'static [&'static str])> {
    let mut v = BASE.to_vec();
    v.push(extra);
    v
}

#[test]
fn policy_blocks_and_roots_may_reach_the_engine() {
    // Positive control: radix (policy, carved out), block (std/engine, carved out) and root (not under std/*).
    let out = lines(RULE, BASE);
    assert!(!out.contains("error"), "{out}");
}

#[test]
fn a_plugin_reaching_the_engine_is_refused() {
    let out = lines(RULE, &with(("std/models/n", "n", &["std/engine/engine"])));
    assert!(
        out.contains(
            "`engine` is reachable through normal dependencies (`deny_reach` for `*` in `std/*`)"
        ),
        "{out}"
    );
    assert_eq!(out.matches("error").count(), 1, "{out}");
}

#[test]
fn a_plugin_reaching_the_engine_through_a_block_is_refused() {
    let out = lines(RULE, &with(("std/frontends/f", "f", &["std/engine/block"])));
    assert!(out.contains("`engine` is reachable"), "{out}");
    assert!(out.contains("frontends/f"), "{out}");
}

#[test]
fn without_dir_the_rule_judges_every_crate() {
    let rule = "[[crate]]\nname = \"*\"\ndeny_reach = [\"engine\"]\n";
    let out = lines(rule, BASE);
    for c in ["block", "radix", "root"] {
        assert!(out.contains(&format!("{c}/Cargo.toml")), "{c}: {out}");
    }
}

#[test]
fn a_dir_rule_sets_deny_reach_and_nothing_else() {
    let rule =
        "[[crate]]\nname = \"*\"\ndir = \"std/*\"\ndeny_reach = [\"engine\"]\ndeny = [\"x\"]\n";
    let out = lines(rule, BASE);
    assert!(
        out.contains("a rule with `dir` sets `deny_reach` and nothing else (found `deny`)"),
        "{out}"
    );
    let rule = "[[crate]]\nname = \"*\"\ndir = \"std/*\"\n";
    let out = lines(rule, BASE);
    assert!(out.contains("(found no `deny_reach`)"), "{out}");
}

#[test]
fn exclude_dirs_needs_dir_and_patterns_must_parse() {
    let rule =
        "[[crate]]\nname = \"*\"\nexclude_dirs = [\"std/policy\"]\ndeny_reach = [\"engine\"]\n";
    assert!(lines(rule, BASE).contains("`exclude_dirs` without `dir`"));
    let rule = "[[crate]]\nname = \"*\"\ndir = \"std/**\"\ndeny_reach = [\"engine\"]\n";
    assert!(lines(rule, BASE).contains("is not a directory pattern"));
}

#[test]
fn a_dir_rule_that_selects_no_crate_is_an_error() {
    let rule = "[[crate]]\nname = \"*\"\ndir = \"nowhere\"\ndeny_reach = [\"engine\"]\n";
    assert!(
        lines(rule, BASE).contains("matches no workspace crate"),
        "{}",
        lines(rule, BASE)
    );
}
