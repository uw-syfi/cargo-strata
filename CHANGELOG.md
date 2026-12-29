# Changelog

## 0.16.0

### Rules

* `[files]`: every file git tracks under the root stands in a workspace crate or in one of `places`, the directories
  that hold what belongs to no crate (`error[place]`). What a moved crate leaves behind, a source file with no manifest
  or a folder that no tool reads any more, stands in neither. A place that holds no file is `error[place-entry]`.

## 0.15.0

### Rules

* `[outside]`: a workspace whose crates build on another one, its `home`, and ask Verus to believe what they say. Over
  cargo's resolved graph: a package that the home is not built with (`error[unseen-package]`), a path package of neither
  workspace (`unseen-path`), a member's build script (`unseen-build-script`), a member that is a macro crate
  (`unseen-macro`), and a verified member that uses a crate nobody proved, or one of the home's that is trusted, a
  proposer, a shell or an assembly by the home's verus-lint rule `crate_classes` (`unseen-promise`).
  `[[outside.may_use]]` allows one use with its reason; an entry that allows nothing is `unseen-table`.

### Commands

* `cargo strata crates [--verified] [--built-from <crate>]...` lists the members of a workspace, those that Verus
  proves, or every local package that the named members are built from: a line `NAME DIR` each.

## 0.14.0

### Rules

* `report_unused = false` on a `[[layer]]` or `[[group]]`: `report_unused_edges` does not judge the entry's
  `may_depend_on`, which is then a fixed rule (which plugin kinds may use which) rather than an inventory of the edges
  in use. Only `false` may be set, and only beside `may_depend_on` (config errors otherwise).

## 0.13.0

### Rules

* `dir` and `exclude_dirs` on a `[[crate]]` rule: the rule applies only to the crates matching `name` that live in or
  under `dir`, minus `exclude_dirs` (the layer `dir` syntax). Only `deny_reach` may be set beside `dir`, so a reach
  rule can name a place instead of a crate list: a crate added there is judged with no config edit. A `deny_reach`
  finding of such a rule names its `dir`. Config errors: another key beside `dir`, no `deny_reach`, `exclude_dirs`
  without `dir`, a malformed pattern, and a rule that selects no crate.

## 0.12.0

### Rules

* `external_allow`, `external_deny` and `external_build` now apply on a `[[group]]` as on a `[[layer]]`: an external
  dependency is judged by the entry of each axis the crate belongs to (before, a group's were read and ignored). A
  group's finding names it: ``group `engines` may not depend on external `vstd` ``.

## 0.11.0

### Rules

* `exclude_dirs = [...]` on a `[[layer]]` or `[[group]]`: directory patterns
  the entry does not hold, though its crates match `crates` or live under
  `dir` (a tier `dir = "std/*"` that leaves `std/engine` to its own tier). A
  crate living there belongs to another entry, if any. An entry that holds no
  crate yet is fine; a malformed pattern is a config error naming its line.
* `allow_empty = true` on a `[[layer]]` or `[[group]]`: the entry may hold no
  crate (a tier waiting for its first crate). Its `dir`, `crates` and
  `exclude` are then not reported for matching nothing.

### API

* `config::Layer` gains `exclude_dirs` and `allow_empty`;
  `axis::in_excluded_dir` tells whether a directory is carved out.

## 0.10.0

### Rules

* `[reach]` with `roots`, `dirs`, `exclude` and `allow_dir`: every member
  in or under `dirs` must be reachable from a root crate through normal and
  build dependencies (`error[unreachable]`), or be named by a dated
  exemption file `<allow_dir>/<crate>.toml` (`crate`, `owner`, `expires`,
  `reason`). An expired exemption is `error[reach-expired]`; one whose crate
  is reachable or gone is `error[reach-stale]`; a malformed one is
  `error[reach-entry]`.

### API

* `config::Config` gains `reach: Option<config::Reach>`; the new module
  `reach` holds `reachable`, `parse_time`, `validate` and `check`.

## 0.9.0

### Rules

* `dev_only_features = ["crate/feature", ...]` at the top level: features
  only dev-dependencies may enable (test support that must never compile
  into a normal build). A normal, build or optional dependency that enables
  one, in its `features` list or by keeping default features on when the
  feature is a default, is an error (`error[dev-only-feature]`) naming the
  manifest; so is a crate feature that forwards to one (`"c/f"` or
  `"c?/f"`) unless that feature is listed too. An entry that is not
  `crate/feature`, or names a missing local crate or feature, is a config
  error (unless `allow_unknown_names`, or with several `[[workspace]]`s).

### API

* `config::Config` gains `dev_only_features`; the new module `features`
  holds `parse`, `validate` and `check`.

## 0.8.0

### Rules

* `report_unused_edges = true` at the top level: every `may_depend_on`
  entry (other than the entry's own name) that no dependency uses is an
  error (`error[unused-edge]`) naming the entry's line, in an included file
  too. An allowance no crate needs lets a new cross-layer dependency in
  without review; this keeps each list exactly the edges in use. The edges
  counted are the ones the axis judges (kinds per `check_dev`,
  `check_build`, `check_optional`; dev edges only with `layer_dev` or
  `group_dev`), on both axes. With several `[[workspace]]`s only the full
  run judges it.

### API

* `config::Config` gains `report_unused_edges`. `crates::edges` returns a
  workspace's dependency edges; `crates::used_entry_edges` and
  `crates::unused_entry_edges` compute the entries in use and the rest.

## 0.7.1

### Rules

* `names` and `names_exclude` on a layer or group: crate-name globs naming
  the entry's kind of crate. Every member must match one (after
  `names_exclude`), and a crate that matches an entry's `names` must belong
  to an entry on the same axis whose `names` it matches (`error[name]`). A
  directory of plugins can then require plugin names, and a plugin-named
  crate placed anywhere else is refused, in an included layer file. An entry
  that is not a glob, and `names_exclude` without `names`, are configuration
  errors.

### API

* `config::Layer` gains `names` and `names_exclude`; `axis::named` tests a
  name against them.

## 0.7.0

### Config

* `include = ["strata.d"]` at the top level: files and directories,
  relative to the config file, holding more `[[layer]]` entries. A directory
  contributes every `*.toml` file in it, sorted by name. Layers merge in
  order: the main file's own, then each include. An included file may hold
  only `[[layer]]` entries, a missing path is an error, and a layer name
  defined twice where an included file is involved is refused naming both
  places. Layer diagnostics give the file each layer came from. A config
  without `include` behaves as before.

### API

* `config::Config` gains `include`. New `load::load` reads a config with its
  includes; `validate::validate_loaded` validates it with each layer's file.

## 0.6.0

### Rules

* `must_depend_on` on a layer or group: names of entries on the same axis
  that every member must depend on through at least one normal edge. A
  harness layer can require that each of its crates exercises a given layer
  (tests that must run the verified engine, say); a dev dependency does not
  count. An unknown name is a configuration error with its config line.
* `external_build` on a layer: `external_allow` and `external_deny` also
  judge build dependencies, so a closed layer can close its build scripts.

### API

* `config::Layer` gains `must_depend_on` and `external_build`.

## 0.5.2

### Rules

* `exclude` on a layer or group: crate-name globs the entry does not hold,
  though they match `crates` or live under `dir`, so a later entry can hold
  them. One crate kind in a directory-held entry (a version's generated
  root) can follow its own rule without a `[[crate]]` exemption per name,
  which was reported stale for a matching crate that did not need it. An
  `exclude` glob that matches no crate the entry would hold is a
  configuration error.

### API

* `config::Layer` gains `exclude`; `axis::holds_unexcluded` is membership
  before it applies.

## 0.5.1

### Performance

* `check` reads each workspace with `cargo metadata --no-deps`, and the local
  packages its members reach by path from those packages' own workspaces,
  instead of resolving the registry graph. The rules read declared
  dependencies only, so verdicts are unchanged; a large workspace reads in
  0.4 s instead of 9 s. Only `check_optional = false`, which asks the resolve
  graph which optional dependencies are switched on, and `init` read in full,
  as does a workspace with a path package cargo reads only through its
  dependent (one inside another workspace's directory but not its member).

## 0.5.0

### Rules

* Several workspaces under one config: `[[workspace]]` entries (a
  directory pattern `dir` each) list the workspaces it governs, and
  `cargo strata check` checks every one, or only `--manifest-path`'s. A
  checkout with one workspace per release or per domain needed a copy of the
  config, or a script, per workspace.
* `root`: the directory every path in the config is relative to, relative to
  the config file. Default: the workspace root, or with `[[workspace]]` the
  config file's directory.
* Layers and groups by directory: `crates` is optional; without it the
  members are the crates living under `dir`. Crates with the same name shape
  in different folders (an example and a domain) no longer need a list of
  prefixes, and a new crate in the folder joins without a config edit.
* `{name}` captures in a layer's or group's `dir`: each captured value is an
  instance, and an edge the entry allows by name is allowed only between
  instances that agree on every shared capture. `dir = "domains/{domain}"`
  with `may_depend_on = ["domain"]` keeps each domain to itself; a version
  under `versions/{domain}/{version}` may use only its own domain.
* `path_packages = true`: path dependencies outside the workspace join
  layers and groups and `allow` lists, so a workspace that builds on another
  one's crates is held to the same rules.
* `path_deps` on `[[workspace]]`: every path dependency of a member lives in
  the workspace or under the listed directories (`{name}` from `dir`); `[]`
  closes the workspace. `path_deps_exempt` on `[[crate]]` names exceptions
  and is reported when stale (`error[path-dep]`).

### Breaking

None for existing configs: without the new keys, crates, directories and
messages are as before. A `dir` is now a pattern, so a `dir` holding `*`,
`?`, `[`, `{` or `..` is read as one (or rejected). New configuration errors,
each naming its line: a layer or group with neither `crates` nor `dir`, a
malformed `dir`, a `dir` without `crates` that holds no crate, and the
`[[workspace]]` errors in the README.

### API

* `config::Layer::crates` is `Option<Vec<String>>`; `Config` gains `root`,
  `path_packages` and `workspaces`, `CrateRule` gains `path_deps_exempt`,
  and `Config` is `Clone`.
* `crates::check`, `dirs::check` and `lints::check` take the root.
  `crates::evaluate_local` and `crates::locals` (with `Local`),
  `dirs::DirPattern`, `dirs::path_deps` and `dirs::check_path_deps`, and the
  `axis` module (`holds`, `member_of`, `agree`). `validate::validate` takes
  the crates as (name, directory) pairs.

### Testing

* `tests/prop_dir_axes.rs`: directory patterns and captured axes against
  oracles. `tests/workspaces.rs`: several workspaces end to end.

## 0.4.0

### Rules

* Module rule paths take glob patterns, one module name per segment (`*`,
  `?`, `[..]`), in `path`, `depends_on`, `deny` and `exempt`. A pattern
  `path` gives every module it matches a rule of its own, so
  `path = "tools::*"` with `deny = ["tools::*"]` keeps the children of
  `tools` from referencing each other, and new children are covered without
  editing the config. Before, isolating N sibling modules took N rules, each
  listing every sibling by name.
* The rule that governs a module is the most specific one, compared segment
  by segment from the root: a name beats a pattern, a pattern beats no
  segment. For literal paths this is the longest rule, as before.

### Breaking

None for configs without patterns: literal paths select, match and report
as before. New configuration errors, each naming its line: a malformed
pattern or `**` in a module path, and two module rules with different paths
that match one module equally specifically.

### API

* `modules::ModulePattern` (`check`, `new`, `covers`, `matches_any`,
  `specificity`) and `modules::ambiguous_rules`. `modules::Report` gains
  `ambiguous: Vec<AmbiguousRule>` (code that builds a `Report` literally must
  add the field).

### Testing

* `tests/module_patterns.rs`: end to end on a crate of isolated tools, and
  every pair of pattern rules against an oracle.

## 0.3.1

### Fixes

* Forbid patterns no longer match lifetimes. A lifetime (`'static`, `'a`,
  a label `'outer`) is its own token: the pattern `static` catches `static`
  items (`static X`, `static mut`, `pub static`, inside `thread_local!` and
  other macro bodies, in `verus!`) but not `&'static str`, `T: 'static` or
  `impl Trait + 'static`. A pattern word written with a leading `'`
  (`'static`) matches the lifetime and nothing else.
* Raw identifiers no longer bypass rules. Every name is compared with its
  `r#` prefix removed: forbid patterns (`r#include!("x")` matches
  `include`, `r#Justifies` matches `Justifies`), forbid attributes, module
  rules (`crate::r#sibling::f` and `use crate::{r#sibling}` are the sibling;
  `mod r#type;` is module `type`), crate names in paths for `public_modules`
  and `deny_reexport`, authority type and call names, method names,
  `#[r#cfg(test)]` skipping, `#[r#path]` module mapping and `fn r#main`.
  Names in `strata.toml` (patterns, attributes, module paths) may be written
  either way. Keywords are still matched only unprefixed (`r#unsafe { .. }`
  is not an unsafe block).

### Testing

* `tests/raw_identifiers.rs`: one case per rule kind with raw spellings.
* `tests/lifetimes.rs`: `static` items against `'static` lifetimes, lifetime
  pattern words, end to end.

## 0.3.0

### Rules

* `attributes` on `[[forbid]]`: attribute names (`path`, `no_mangle`,
  `verifier::external_body`) allowed only in the `allow` files, with the same
  `crates`, `dirs`, `require_comment` and exemptions as `patterns`. Matches
  outer and inner attributes anywhere, inside `cfg_attr(..)` at any depth,
  behind `unsafe(..)`, in macro bodies and in `verus!`; names in arguments,
  `cfg_attr` predicates, comments and strings do not match. Replaces banning
  the identifier `path` as a stand-in for `#[path = ..]`.
* `[[forbid.exempt]]` takes `attribute = ".."` as an alternative to
  `pattern = ".."`.

### Breaking

* `patterns` on `[[forbid]]` is optional; a forbid with neither `patterns`
  nor `attributes` is a configuration error naming its line.
* A `[[forbid.exempt]]` must set exactly one of `pattern` and `attribute`,
  and it must name one of its forbid's own `patterns` or `attributes`; before,
  an exemption of an unlisted pattern was reported as stale (exit 1), now it
  is a configuration error naming its line (exit 2). Migration: delete the
  exemption, or add the pattern to the forbid.
* An `attributes` entry that is not a path (`"#[path]"`, `"link = .."`) is a
  configuration error naming its line.

### API

* `facts::attribute_hits` and `facts::lexical_hits` (patterns and attributes
  in one pass). `Forbid` gains `attributes`, `FileInfo` gains `attr_hits`,
  and `ForbidExempt::pattern` becomes `Option<String>` beside a new
  `attribute` (code that builds these structs literally must add the fields).

### Testing

* `tests/prop_attributes.rs`: generated attributes in every position against
  generated truth, and forbid verdicts against an oracle. Mutating the
  `cfg_attr` predicate skip, `unsafe(..)` transparency, raw-identifier
  handling, inner attributes or the exemption bookkeeping fails it.

## 0.2.0

### Rules

* `public_modules` (with `public_modules_for`) on a `[[crate]]`: other
  workspace crates may name this crate's items only through the crate root or
  the listed modules (`error[surface]`). Replaces ad hoc checks that a facade
  module is the deepest path a dependent may write.
* `exempt` on `[[crate.module]]`: modules a module may reference although
  `deny` or `depends_on` rejects them. An entry that suppresses no reference is
  reported as stale, with its config line.
* `require_layer` and `require_group` accept a list of crate-name globs.
* `[crate.main] items`: a binary root may hold only `fn main`, inner
  attributes and the listed top-level items.

### Scanning

* Item-position macro invocations whose body parses as items
  (`cfg_rt! { pub mod runtime; }`, as in tokio) are read as if the items were
  written in place: `mod` declarations, inline modules, `use` items and paths,
  including `verus!` blocks inside them, nested up to 8 deep. tokio's module
  rules in the corpus go from 129 to 524.
* A file the Rust parser rejects (nightly-only syntax) is skipped with a
  warning naming its line and column instead of ending the run with exit 2.
  `cargo strata check --strict` restores the error. Size and nesting limits and
  read errors are still errors.

### API

* `run_with(manifest, config, strict)`; `modules::scan_crate`; `surface`
  module. `ModuleRule` gains `exempt`, `ModViolation` gains `stale`, `Scan`
  gains `macros`, and `CrateRule` gains `public_modules` and
  `public_modules_for` (code that builds these structs literally must add the
  fields).

### Testing

* `tests/prop_surface.rs` (paths in eight spellings, plain and in `verus!`,
  module reached known by construction) and `tests/prop_exempt.rs` (oracle
  from the definition, violations and stale entries). Mutating the matcher or
  the used-entry bookkeeping fails each.
* `tests/prop_modules.rs` wraps random module declarations in nested item
  macros.

## 0.1.0

First release.

### Rules

* Crate rules from `cargo metadata`: layers and groups (ordered, or an exact
  `may_depend_on` matrix), per-crate `allow`, `allow_dev`, `deny`,
  `deny_reach`, external dependency allow and deny lists, placement
  (`dir`), directory reach (`deny_reach_dir`, `deny_source_dir`), and
  grandfathered exemptions that report themselves when stale.
* Module rules (`depends_on`, `deny`) from `use` trees and `crate::`,
  `self::`, `super::` paths, with line numbers.
* Source lints: construction authority for a type, re-export limits, `unsafe`
  ratchet or `forbid`, `fn main` call lists, token patterns confined to files,
  `verus_only` crates, `#[path]` and `include!` reach.
* Name resolution inside a crate (`resolve`, on by default): re-exports,
  globs, renames, type aliases and `Self` are followed before module rules,
  authority and re-export lints.

### Verus

* The optional `verus` feature parses `verus! { ... }` bodies with
  `verus_syn`, so module rules and lints see inside them. Without the feature
  `verus_syn` is not compiled.

### Tooling

* `cargo strata init` writes a config that describes the workspace as it is:
  an exact `allow` and `allow_dev` per crate and a `depends_on` per module.
* Configuration errors name the config line: unknown crate, layer, group,
  module or dependency names, overlapping layers or groups.
  `allow_unknown_names` relaxes this for configs shared by checkouts whose
  members differ.
* Exit codes: 0 clean, 1 violations, 2 configuration, metadata or parse errors.

### Testing

* Property tests with brute-force oracles for crate rules, module extraction
  and rules, source lints, name resolution, and directory rules, with and
  without the `verus` feature.
* Fuzz targets (`scan`, `config`, `facts`, `resolve`) under `fuzz/`.
* A corpus of eight public workspaces (verus, rust-analyzer, tokio, serde,
  ripgrep, cargo, clap, wasmtime) pinned by commit: a generated config must
  check clean, and each injected crate or module edge must be reported at the
  right file and line. Wall time is about 22 microseconds per source line
  (wasmtime, 799k lines: 17.8 s on a 64-core host).
* Differential runs against an existing regex-based checker on a large Verus
  workspace agreed on every injected case.

### Known limits

* Nightly-only syntax that `syn` rejects (`gen` blocks, default field
  values) is a parse error for that file.
* Modules declared inside macro invocations (for example tokio's `cfg_*!`)
  are invisible.
* `cfg` is not evaluated except `#[cfg(test)]`.

See the README for the full list.
