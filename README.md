# cargo-strata

cargo-strata enforces dependency rules in a Cargo workspace: which crates may
depend on which, and which modules inside a crate may reference which. It reads
`cargo metadata` and the source with `syn`, and optionally parses Verus code.

## Getting started

### Install

```sh
cargo install cargo-strata                    # from crates.io
cargo install cargo-strata --features verus   # also parses verus! { } bodies
cargo install --git https://github.com/uw-syfi/cargo-strata   # unreleased
```

### First run

From the workspace root, write a config that describes the workspace as it is
today, then check it:

```sh
cargo strata init --output strata.toml
cargo strata check
```

```
strata: ok
```

Without `--output`, `init` prints the config to stdout. It records, per crate, an exact `allow` list of its workspace dependencies
and, per module, a `depends_on` list of the modules it references. The first
check is therefore clean, and any new edge is reported. Exit code: 0 clean, 1
violations, 2 configuration, metadata or parse errors.

### Tighten a rule

Take a workspace of three crates: `core`, `plugin` and `app`, where `plugin`
and `app` both depend on `core`. Add layers to `strata.toml`:

```toml
[[layer]]
name = "core"
crates = ["core"]
may_depend_on = []

[[layer]]
name = "plugin"
crates = ["plugin"]
may_depend_on = ["core"]

[[layer]]
name = "app"
crates = ["app"]
may_depend_on = ["core"]   # the app loads plugins by name, never links them
```

Now add `plugin = { path = "../plugin" }` under `[dependencies]` in
`app/Cargo.toml`:

```
$ cargo strata check
error[crate]: app/Cargo.toml:8: `app` -> `plugin` (normal dependency): layer `app` may depend on `core` only, not `plugin`
error[crate]: app/Cargo.toml:8: `app` -> `plugin` (normal dependency): not in the `allow` list of `app`
2 violation(s)
```

Each line names the manifest and line of the offending dependency. Remove the
dependency, or change the rule on purpose (the `allow` list and the layer's
`may_depend_on`), and the check passes again.

### Module rules

Rules inside a crate sit under a `[[crate]]` entry. This one says the `memory`
module of `core` must never reference `engine`:

```toml
[[crate]]
name = "core"

[[crate.module]]
path = "memory"
deny = ["engine"]
```

If `core/src/memory.rs` calls `crate::engine::step()`:

```
error[module]: core/src/memory.rs:2: module `memory` references `engine` (via `crate::engine::step`): `memory` denies `engine`
1 violation(s)
```

`depends_on = ["util"]` is the allowlist form: the module may reference only
itself and the listed modules. References are followed through `use` trees,
re-exports, globs and renames.

A module path may hold glob patterns, one module name per segment. To keep
every tool in `tools` from reaching any other, without naming each one:

```toml
[[crate.module]]
path = "tools::*"      # one rule per child of `tools`
deny = ["tools::*"]    # every other child; a tool's own subtree stays its own
```

```
error[module]: core/src/tools/b.rs:3: module `tools::b` references `tools::a` (via `super::a::run`): `tools::b` (rule `tools::*`) denies `tools::*`
```

### Several workspaces

One config can govern several workspaces of a checkout: a library workspace
and one workspace per release of the code built on it, say. List them with
`[[workspace]]`; every directory in the config is then relative to the
config file's directory (or `root`). A `{name}` segment in a directory
captures that directory's name, so each domain or version is its own
instance of a rule:

```toml
path_packages = true            # judge the library's crates in each version too

[[workspace]]
dir = "lib"
path_deps = []                  # closed: no path dependency outside lib/

[[workspace]]
dir = "versions/{domain}/{version}"
path_deps = ["lib/sdk", "lib/domains/{domain}"]

[[group]]
name = "domain"
dir = "lib/domains/{domain}"    # no `crates`: every crate living there
may_depend_on = ["sdk", "domain"]
```

`cargo strata check --config strata.toml` checks every workspace the entries
match. If `versions/a/v1/lib` depends on `b-dom` from `lib/domains/b`:

```
error[crate]: versions/a/v1/lib/Cargo.toml:9: `a-v1-lib` -> `b-dom` (normal dependency): group `version` (domain = a, version = v1) may depend on `domain` only where their captures agree, not on `domain` (domain = b)
error[path-dep]: versions/a/v1/lib/Cargo.toml: `a-v1-lib` has a path dependency on `b-dom` in `lib/domains/b/b-dom`, outside its workspace `versions/a/v1` and the directories its `path_deps` allows
```

### CI

```yaml
- uses: dtolnay/rust-toolchain@stable
- run: cargo install cargo-strata --version 0.7.1 --locked
- run: cargo strata check
```

A violation exits 1 and fails the job.

### Verus workspaces

Install with `--features verus` when your crates keep code inside
`verus! { ... }`. Plain `syn` cannot parse those bodies, so without the
feature module rules, the unsafe counts and the source lints do not see
inside them. Set `verus = true` on a `[[crate]]` entry to parse that crate's
`verus!` bodies; without the feature the flag only produces a warning.

### More

The rest of this file is the reference for every rule and config key.

## Rules

Three kinds of rule, all from one `strata.toml` at the workspace root (or one
config over several workspaces, see [`[[workspace]]`](#workspace)):

1. **Crate rules**: which workspace crates may depend on which (layers,
   groups, allow and deny lists), read from `cargo metadata`. Directory rules
   sit beside them: where crates live, which directories their dependencies
   may reach, and where a workspace's path dependencies may point.
2. **Module rules**: which modules inside a crate may reference which, read
   from `use` trees and `crate::`/`self::`/`super::` paths in the source,
   with names resolved through re-exports, globs and renames.
3. **Source lints**: who may construct a type, what a crate may re-export,
   unsafe budgets, `fn main` call lists, token patterns and attributes
   confined to files, `#[path]`/`include!` reach. Same parser, same `verus!`
   handling.

```sh
cargo strata check [--manifest-path Cargo.toml] [--config strata.toml] [--strict]
cargo strata crates [--manifest-path Cargo.toml] [--verified] [--built-from <crate>]...
cargo strata init [--manifest-path ..] [--output strata.toml] [--verus]
```

Other output lines:

```
error[module]: src/memory.rs:4: module `memory` references `engine` (via `crate::engine::step`): `memory` does not list it in depends_on
error[authority]: app/src/lib.rs:10: `Permit { .. }`: only `gate/src/lib.rs` may construct Permit
```

A file the Rust parser rejects (nightly-only syntax such as `gen` blocks or
default field values) is skipped with a warning naming its line and column,
and the run continues; the rules see nothing of that file. `--strict` makes it
`error[parse]` (exit 2). Read errors and the size and nesting limits below are
always errors.

A raw identifier names what the plain one does: every rule compares names
with the `r#` prefix removed, in the source (`r#include!`, `crate::r#memory`,
`#[r#path]`, `use r#core::x`) and in `strata.toml` (a pattern, attribute or
module may be written either way). Keywords stay keywords only unprefixed:
`r#unsafe { }` is not an unsafe block.

Without the `verus` feature, `verus_syn` is not a dependency: nothing extra is
compiled, and nothing extra runs.

## Config reference

All tables reject unknown keys.

### Top level

| Key | Default | Meaning |
| --- | --- | --- |
| `check_dev` | false | Check dev-dependency edges |
| `check_build` | true | Check build-dependency edges |
| `check_optional` | true | Check optional (feature-gated) dependencies. `cargo metadata`'s resolve graph omits optional deps whose feature is off; strata reads declared dependencies |
| `dev_only_features` | [] | Features (`crate/feature`) only dev-dependencies may enable. A normal, build or optional dependency enabling one (in `features`, or by default features when it is a default) is `error[dev-only-feature]`; so is a crate feature forwarding to one (`c/f`, `c?/f`) unless that feature is listed too. Unknown entries are config errors |
| `report_unused_edges` | false | Report every `may_depend_on` entry (other than the entry's own name) that no dependency uses: no crate of the layer or group depends on a crate of the named one (`error[unused-edge]` with the entry's config line). The edges counted are the ones the axis judges: kinds per `check_dev`/`check_build`/`check_optional`, dev edges only with `layer_dev`/`group_dev`. With several `[[workspace]]`s the full run judges it (an entry may be used in any workspace); a run on one of them does not |
| `layer_dev` | false | Apply the layer axis to dev edges |
| `group_dev` | true | Apply the group axis to dev edges (when `check_dev`) |
| `require_layer`, `require_group` | false | `true`: every workspace crate must belong to a layer / group. A list of crate-name globs: every workspace crate matching one of them must (for a workspace that also holds crates the config does not govern) |
| `resolve` | true | Resolve names inside each crate (re-exports, globs, renames, type aliases, `Self`) before module rules and the authority and re-export lints; see [Name resolution](#name-resolution). `false` keeps the path-as-written behavior |
| `allow_unknown_names` | false | Without it, a name that matches nothing is a configuration error with its config line: a `[[crate]]` name, a layer/group `crates` glob, a literal in `allow`/`allow_dev`, a module rule `path`, and `depends_on`/`deny` entries. Also errors: a crate in two layers (or two groups), an unknown layer in `may_depend_on`, a duplicate layer name. Set it for one config shared by checkouts whose members differ |
| `skip_cfg_test` | true | Ignore `#[cfg(test)]` modules, fns and uses in module checks |
| `lint_skip_cfg_test` | false | Source lints skip `#[cfg(test)]` items (by default they see test code) |
| `unsafe_ratchet` | none | JSON file (workspace-relative) `{crate: allowed unsafe sites}` for `unsafe = "ratchet"` |
| `root` | workspace root | Directory, relative to the config file's directory, that every directory and file in the config is relative to (and that messages print paths from). With `[[workspace]]`, the default is the config file's directory |
| `include` | `[]` | Files and directories, relative to the config file's directory, holding more `[[layer]]` entries; see [Splitting layers across files](#splitting-layers-across-files) |
| `path_packages` | false | Path dependencies that are not workspace members (no registry or git source) count as workspace crates for the crate rules: they join layers and groups (by name or directory), `allow` lists judge them, and `external_allow`/`external_deny` no longer see them. Only edges from members are checked; a path package's own edges are its workspace's business. Unknown-name checks count them |

### `[[layer]]` and `[[group]]`

Two independent axes with the same shape. A group is a second partition (for
example framework/plugin/deploy) checked the same way as layers.

| Key | Meaning |
| --- | --- |
| `name`, `crates` | Layer name; crate-name globs (`*`, `?`, `[..]`). Without `crates`, the members are the crates living under `dir` (one of the two is required) |
| `may_depend_on` | Exact list of layer names this layer may depend on (own layer is not implicit). When absent, layers are ordered lowest first and a crate may depend on its own and lower layers |
| `must_depend_on` | Names of entries on the same axis: every member must have a normal dependency on at least one crate of each (`error[crate]` naming the member). A dev dependency does not count; an optional one counts only with `check_optional`. For a harness layer that must exercise a given layer, say tests that must run the engine |
| `deny`, `deny_normal` | Members may not depend on crates matching these globs (`deny_normal`: normal edges only) |
| `external_allow` | Normal deps on non-workspace crates must match one of these globs (`[]` forbids all) |
| `external_deny` | Normal deps on non-workspace crates matching these are violations |
| `external_build` | Apply `external_allow` and `external_deny` to build dependencies too (default false: normal only). All three apply on a group as on a layer |
| `dir` | Directory pattern (root-relative) every member crate of this layer/group must live in or under (`error[placement]`); without `crates`, membership itself. See below |
| `exclude` | Crate-name globs this layer/group does not hold, though they match `crates` or live under `dir`; a later entry may hold them. Each must match a crate the entry would otherwise hold |
| `names`, `names_exclude` | Crate-name globs naming the entry's kind of crate, minus those matching `names_exclude`. Every member must match, and a crate that matches belongs to an entry on the same axis whose `names` it matches (`error[name]`). See below |
| `exclude_dirs` | Directory patterns (the `dir` syntax) this layer/group does not hold, though its crates match `crates` or live under `dir`: a crate living in or under one belongs to another entry, if any. A carve-out names a place, so one that holds no crate yet is fine |
| `allow_empty` | `true`: the entry may hold no crate (a tier waiting for its first crate). Without it (and without `allow_unknown_names`), a `dir` holding no crate, a `crates` glob matching none and an `exclude` glob matching none are configuration errors |
| `report_unused` | `false`: `report_unused_edges` does not judge this entry's `may_depend_on`, because the list is a fixed rule (which plugin kinds may use which) rather than an inventory of the edges in use: an entry naming a kind no crate uses yet stays. Only `false` may be set; `false` without `may_depend_on` is a config error |

Only edges between two crates that both belong to the axis are compared.
Ordered layers cannot express a matrix (a mediator may use a proposer, a
driver may not use a mediator); use `may_depend_on` for that.

`dir` is a directory pattern: `/`-separated segments, each a name, a glob that
matches one directory name (`*`, `?`, `[..]`), or a capture `{name}` that
matches any one name and binds it (`**` and `..` are configuration errors, as
is a capture used twice). A crate lives under the pattern if some ancestor of
its directory, or the directory itself, matches. A crate's directory is its
manifest's, relative to the root; a crate outside the root lives under no
pattern, so only `crates` globs can place it on an axis.

Captures split an entry into instances, one per captured value: with
`dir = "domains/{domain}"`, `domains/a/x` is in instance `domain = a`. An
edge the entry allows by name (`may_depend_on`, or the order of layers) is
allowed only if the two crates' instances agree on every capture name both
entries have. So `may_depend_on = ["domain"]` on that entry lets a domain use
itself, not another domain, and an entry with
`dir = "versions/{domain}/{version}"` listing `domain` may use only the
domain it is named for. Entries without captures agree with everything. An
entry that has both `crates` and a captured `dir` takes each member's
instance from where it lives.

With `allow_unknown_names` off, a `dir` without `crates` that holds no crate
is a configuration error, and two entries that hold one crate (by name or by
directory) overlap.

`exclude` carves crates out of an entry by name, so one crate kind in a
folder can follow its own rule: with `dir = "versions/{domain}/{version}"`
and `exclude = ["*-root"]` on `version`, a `root` entry with
`crates = ["*-root"]` and the same `dir` holds each version's root crate,
and may use what the rest of the version may not. A new domain's root joins
`root` with no config edit. With `allow_unknown_names` off, an `exclude`
glob that matches no crate the entry would hold is a configuration error.

`exclude_dirs` carves a directory out of an entry, for a tier axis whose
tiers nest by directory. With ordered groups `core` (`dir = "core"`),
`block` (`dir = "std/engine"`), `plugin` (`dir = "std/*"`,
`exclude_dirs = ["std/engine"]`) and `root` (`dir = "engines"`), a crate in
`std/engine/` is a block, not a plugin, so a block may not depend on a
plugin, and a plugin added under any other `std/<kind>/` joins `plugin` with
no config edit. `allow_empty = true` on `block` and `root` keeps the rule in
force before their first crate lands.

`names` ties a crate's name to where it sits, both ways. With

```toml
[[layer]]
name = "plugins"
dir = "plugins"
names = ["acme-kernel", "acme-kernel-*"]
names_exclude = ["*-ffi"]
```

a crate under `plugins/` named `acme-tool` is refused (the layer holds only
crates with its names), and so is `acme-kernel-x` in a `tests` layer or in no
layer at all (named like `plugins`, held elsewhere). `acme-kernel-ffi` may sit
anywhere but `plugins/`. Several entries may list the same names (a sub-layer
carved out with `exclude`); a matching crate may belong to any of them.
Membership is unchanged: `names` only judges, it never places a crate. A
`names` or `names_exclude` entry that is not a glob, and `names_exclude`
without `names`, are configuration errors. A name glob need not match any
crate, since a kind may have none yet.

```
error[name]: plugins/tool/Cargo.toml: `acme-tool` layer `plugins` holds only crates named `acme-kernel`, `acme-kernel-*` (not `*-ffi`)
error[name]: tests/hw/Cargo.toml: `acme-kernel-hw` is named like layer `plugins` (`acme-kernel`, `acme-kernel-*`), but belongs to layer `tests`
```

### `[reach]`

Every member living in or under one of `dirs` must be reachable from a
`roots` crate (the shipped binaries) through normal and build dependencies,
or carry an exemption. A library no shipped build reaches is dead code, or a
second copy of something a root re-implements.

```toml
[reach]
roots = ["my-server"]          # crate-name globs
dirs = ["libs", "plugins"]     # directories relative to `root`
exclude = []                   # crate-name globs carved out of `dirs`
allow_dir = "strata.reach.d"   # relative to the config file
```

| Key | Meaning |
| --- | --- |
| `roots` | Crate-name globs of the root crates. Each must match a member |
| `dirs` | Members living in or under these directories are judged (roots excepted). Each must hold a member |
| `exclude` | Crate-name globs not judged |
| `allow_dir` | One exemption file per unreachable crate, named `<crate>.toml`: `crate`, `owner`, `expires` (RFC 3339 with an offset, like `2026-12-18T18:00-08:00`) and `reason` |

Edges counted: normal and build (optional ones too while `check_optional`
holds), never dev. Findings:

* `error[unreachable]`: a judged crate no root reaches and no exemption names.
* `error[reach-expired]`: an exemption whose `expires` is now or past.
* `error[reach-stale]`: an exemption whose crate is reachable now, or is no
  longer a judged member (deleted, moved or excluded): delete the file. So
  the exemption list only shrinks.
* `error[reach-entry]` (exit 2): a file that does not parse, lacks a field,
  has an empty `owner` or `reason`, a bad time, or a name other than
  `<crate>.toml`.

With several `[[workspace]]`s the full run judges reachability over all of
them; a run on one of them does not.

### `[outside]`

A workspace outside the repository, such as a plugin's, builds on another one,
its home. Verus says 0 errors of a crate that uses code it never saw, so this
rule asks who read each crate that the workspace stands on. It reads cargo's
resolved graph of both workspaces.

```toml
[outside]
home = "../server"                            # relative to the config file
classes = "verus-lint.d/crate-classes.toml"   # relative to `home`
data = ["wire/*"]                             # crates of plain data in `home`

[[outside.may_use]]
crate = "my-engine"
uses = "serve/session"
reason = "plain code that no proof speaks of"
```

| Key | Meaning |
| --- | --- |
| `home` | The directory of the workspace this one builds on |
| `classes` | The verus-lint config file of the home's one `crate_classes` rule: its `trusted`, `proposer` and `shell` crates, and the tiers `ground` and `assembly` |
| `data` | Directory patterns of home crates that a verified crate may use though nobody proved them |
| `[[outside.may_use]]` | One use that is allowed all the same: the verified `crate`, what it `uses` (a directory of the home's, or any other package's name) and the `reason` |

A member is verified when its manifest says `[package.metadata.verus]
verify = true`. Dev-dependencies are not judged as uses. Findings:

* `error[unseen-package]`: a package that the home is not built with, by name,
  version and source.
* `error[unseen-path]`: a path package that is a member of neither workspace.
* `error[unseen-build-script]`, `error[unseen-macro]`: a member that writes
  code no rule reads.
* `error[unseen-promise]`: a verified member uses a member that is not
  verified, a home crate that is trusted, a proposer, a shell, an assembly or
  in no class, or a package that is not `ground`.
* `error[unseen-table]`: a `may_use` entry that allows nothing.

`cargo strata crates` lists a workspace's crates, a line `NAME DIR` each:
`--verified` only those that Verus proves, `--built-from <crate>` (repeatable)
every local package that the named members are built from.

### `[files]`

The layers say where a crate may live. `[files]` says it of everything else:
each file git tracks under the root lives in a workspace crate's directory, or
in one of `places`. So a folder cannot come back beside its new home, as a
merge of an old branch brings it back, without its place being named.

```toml
[files]
places = [
  ".",                 # the root's own files
  "docs/*",            # the files of docs/guide, not those of docs or of docs/guide/deep
  "tests/fixtures/**", # and of every directory below
]
```

| Key | Meaning |
| --- | --- |
| `places` | Directory patterns (the `dir` syntax, without captures). One holds the files directly in the directories it matches; `/**` at its end takes the directories below too. A file in no crate and no place is `error[place]`, one line a directory; a place that holds no file is `error[place-entry]` |

A crate at the root holds the files of the root directory alone. A run that
checks one of several `[[workspace]]`s does not judge the files, and a tree
where git tracks nothing (an unpacked archive) gets a warning.

### Splitting layers across files

A config with many layers can keep one file per layer, so that adding a
crate's layer does not edit a shared list:

```toml
# strata.toml
require_layer = true
include = ["strata.d"]
```

```toml
# strata.d/10-core.toml
[[layer]]
name = "core"
crates = ["core-*"]
```

Each `include` entry is a path relative to the config file's directory: a
directory (every `*.toml` file in it, sorted by file name) or a single file.
A missing path is an error. An included file may hold only `[[layer]]`
entries; any other top-level key is an error that names the file. Layers are
merged in order: the main file's own layers first, then each entry of
`include` in the order written. Since unordered layers are lowest first,
number the files (`10-core.toml`, `20-engine.toml`) or give every layer
`may_depend_on`. A layer name defined twice, in two files or twice in one
included file, is an error (exit code 2) naming both places. Messages about a
layer give the file and line it was written on.

### `[[crate]]`

`name` is a crate-name glob. Several `[[crate]]` entries may match one crate;
their rules combine.

| Key | Meaning |
| --- | --- |
| `allow` | Exact allowlist (globs) of workspace crates reachable through normal and build edges. Unlisted workspace deps are violations. Absent: no list |
| `allow_dev` | Additional workspace crates allowed through dev edges |
| `deny`, `deny_normal` | Dependencies (any crate, workspace or not) that are always violations |
| `deny_reach` | Crates (globs) that must not be reachable through normal edges between workspace crates |
| `dir`, `exclude_dirs` | Limit the rule to the crates matching `name` that live in or under the directory pattern `dir` (the layer `dir` syntax), minus those under an `exclude_dirs` pattern. A rule with `dir` sets `deny_reach` and nothing else: `name = "*"`, `dir = "std/*"`, `exclude_dirs = ["std/policy"]`, `deny_reach = ["engine"]` keeps every plugin but the policies from reaching the engine, a new plugin crate included |
| `layer_exempt`, `group_exempt` | Grandfathered dependencies exempt from that axis. An exemption that suppresses nothing is reported as stale |
| `verus` | Parse `verus!` bodies for this crate's module rules and source lints. Honored only when built with `--features verus`; otherwise one warning is printed |
| `path_deps_exempt` | Path dependencies (crate-name globs) of this crate exempt from its workspace's `path_deps`. An exemption that suppresses nothing is reported as stale (`error[path-dep]`) |
| `deny_reach_dir` | Directory globs (workspace-relative; a glob covers everything below the directory it matches). No package living there may be reachable from this crate through dependencies (kinds per `check_dev`/`check_build`/`check_optional`), including path dependencies outside the workspace. The report names the chain (`error[reach]`) |
| `deny_source_dir` | Directory globs this crate's sources may not pull in with `#[path = ".."]` or `include!`/`include_str!`/`include_bytes!` (literal or `concat!(env!("CARGO_MANIFEST_DIR"), ..)` arguments; paths are normalized lexically; dynamic arguments are ignored) (`error[source-reach]`) |
| `deny_reexport`, `allow_reexport` | A `pub use` (any `pub` visibility) whose path starts with a crate in `deny_reexport` (`-` and `_` equal) may only name leaves listed in `allow_reexport`; a glob always fails; `allow_reexport = ["*"]` lifts the rule (`error[reexport]`). The leaf is the original name, so `X as Y` is checked as `X`. With `resolve`, a path that reaches a denied crate through a local alias (`use denied as d; pub use d::X`), a module that re-exports it, or a workspace dependency that re-exports it is checked the same way |
| `unsafe` | `"ratchet"`: count `unsafe` blocks, fns, impls, traits and extern blocks in `src/`; it must equal the `unsafe_ratchet` entry (more: justify and raise; fewer: lower it; no entry and stale entries are errors). `"forbid"`: every lib and bin root carries `#![forbid(unsafe_code)]` (`error[unsafe]`) |
| `verus_only` | Every item in `src/` must be a `use`, `mod`, `extern crate` or inside `verus! { }` (`error[verus-only]`) |
| `[crate.main]` | `calls`, `methods`, `entries`: `fn main` in this crate's binaries may call only these paths (segments joined by `::`, bare names allowed), these methods, and the entries; at least one entry call in total, each at most once (`error[main]`). `items` (globs over `kind name`, such as `mod neg`, `fn helper`, `use`, `impl`): when present, each binary root may hold only `fn main`, inner attributes and top-level items matching one of them |
| `public_modules`, `public_modules_for` | Public surface: a path from another workspace crate into this one may reach only the crate root or these modules (exact, not their submodules); anything else is `error[surface]`. `public_modules_for` (crate-name globs) limits it to those dependents, default every dependent. See [Public surface](#public-surface) |
| `[[crate.module]]` | Module rules, below |

### `[[crate.module]]`

| Key | Meaning |
| --- | --- |
| `path` | Module path from the crate root, `a::b` (a leading `crate::` is allowed). May be a pattern (below): the rule then applies to each module it matches |
| `depends_on` | If present, the module (and its submodules, unless a more specific rule exists) may reference only itself and these modules (prefix match) |
| `deny` | Modules it must never reference |
| `exempt` | Modules it may reference although `deny` or `depends_on` rejects them (a grandfathered edge). An entry that suppresses no reference is reported as stale (`error[module]` with the config line); an unknown name is a configuration error |

Patterns: each `::` segment of a `path`, `depends_on`, `deny` or `exempt`
entry is a module name or a glob (`*`, `?`, `[..]`) that matches one module
name, so `*` is every top-level module (never the crate root), `tools::*`
every child of `tools`, and `*::*` every module two levels down. There is no
recursive form; `**` is a configuration error, as is a malformed glob. A
pattern that matches no module is an unknown name, as for a literal. A
pattern `path` gives each module it matches a rule of its own, with that
module's own subtree, so `path = "tools::*"` with `deny = ["tools::*"]`
isolates the children of `tools` from each other, and `path = "*"` with
`deny = ["*"]` the top-level modules. In messages the rule reads
`` `tools::b` (rule `tools::*`) ``.

Resolution: a reference's target is the longest prefix of its path that names
a known module. The source is the most specific configured rule whose path
matches the file's module path or a prefix of it, compared segment by
segment from the root: a name beats a pattern, and a pattern beats no
segment. For literal paths that is the longest rule; with patterns, `wiring`
governs `wiring::template` over `*::*`, and `tools::*` governs `tools::a`
over `tools`. Two rules with different paths that match a module equally
specifically (`t*::*` and `*e*::*` on `template::a`) are a configuration
error. References into the source rule's own subtree are always allowed. References to items at the crate root are ignored. A rule that
names no module produces a warning. With `resolve`, a reference is also
attributed to the module that defines what it names (below); `deny` applies to
both the module as written and the defining module, `depends_on` to the module
as written only, so reaching an allowed facade module that re-exports a
disallowed module's items is allowed.

Example (see `tests/fixtures`):

```toml
[[layer]]
name = "base"
crates = ["low"]
[[layer]]
name = "top"
crates = ["high"]

[[crate]]
name = "app"
verus = true

[[crate.module]]
path = "memory"
depends_on = ["util"]
deny = ["engine"]
```

### `[[workspace]]`

With one or more `[[workspace]]` entries, the config governs every workspace
whose root directory matches an entry's `dir`, and each is checked with all
of the config's rules, as if `cargo strata check --manifest-path` ran on it.
The root defaults to the config file's directory. With `--manifest-path`,
only that workspace is checked; it must match an entry, and names that match
nothing there are not reported (they may match in another workspace; the
full run judges them).

| Key | Meaning |
| --- | --- |
| `dir` | Directory pattern (root-relative, as for a layer's `dir`) of workspace roots: each matching directory that holds a `Cargo.toml` is checked. It must be a workspace root. A `{name}` segment binds that name for `path_deps` |
| `path_deps` | If present, every path dependency of a member (any kind, whatever `check_dev` says: the manifests must name nothing outside) lives in the workspace's own directory or under one of these directory patterns, with each `{name}` replaced by the value `dir` captured (`error[path-dep]`). `[]` closes the workspace. A crate's `path_deps_exempt` names the exceptions |

Configuration errors, each with its line: a malformed pattern, a `path_deps`
capture its `dir` does not bind, an entry that matches no workspace (unless
`allow_unknown_names`), and a workspace two entries match.

Each workspace's rules see its own `cargo metadata`, so a crate rule's glob
applies in every workspace whose members it matches. Unknown-name checks run
over the crates of all of them.

### Public surface

`public_modules` on a crate limits how its dependents name its items. For each
path in a dependent's source that starts with this crate's name (`use` leaves,
globs, expression, type and pattern paths, `verus!` bodies), the module is the
longest prefix of the rest of the path that names a module of this crate. The
path is allowed if that module is the crate root or is listed exactly; items
after the module are not checked.

```toml
[[crate]]
name = "core"
public_modules = ["memory", "memory::api"]   # `core::memory::api::Slot`, not `core::memory::slab::Slot`
public_modules_for = ["app-*"]               # only these dependents
```

```
error[surface]: app/src/lib.rs:7: `app` names `memory::slab` of `core` (via `core::memory::slab::Slot`), which is not in its public_modules
```

Limits: names are matched as the package name with `-` as `_` (a `[lib] name`
or a dependency rename is not followed); the namespace-blind module test means
`use core::memory::slab;` is a module path even when `slab` is also an item;
paths inside macros other than `verus!` and item macros whose body parses as
items are seen only when they start with `crate`, `self` or `super`; only the crates' `mod` trees are scanned, not
tests or examples. An unknown name in `public_modules` is a configuration
error.

### `[[authority]]`

Only listed files may construct a type (or call a function). Scans every `.rs`
file under each matching crate's directory (`dirs`, default `["."]`). The type
and function are matched by name; with `resolve`, a path also matches when it
resolves to that name through an `as` rename, a `type` alias or `Self`.

| Key | Meaning |
| --- | --- |
| `name` | Label in messages |
| `type`, `literal` | A struct literal `Type { .. }` (path-qualified allowed; last segment is compared). `literal` defaults to true |
| `assoc` | Associated functions: `Type::new(..)` counts as construction |
| `calls` | Free functions: any call whose path ends in this name counts (methods and `fn` definitions do not) |
| `allow` | File globs (workspace-relative) that may construct it |
| `crates` | Crate-name globs checked (default all) |
| `exempt_marker` | A construct on a line containing this text, or inside the innermost fn whose text contains it, is exempt (a negative control) |

Struct patterns, type definitions, comments and strings are not constructs.
Macro arguments (`vec![T { a: 1 }]`) are token-scanned and count.

### `[[forbid]]`

Token patterns and attributes allowed only in listed files. A lexical scan (it
also sees inside `verus!` without the feature).

| Key | Meaning |
| --- | --- |
| `name` | Label in messages |
| `patterns` | Space-separated words over consecutive tokens at one nesting level: an identifier or keyword, a path `a::b`, `name(` (a call, not preceded by `.` or `:`), `name()` (empty call), or a lifetime `'name` |
| `attributes` | Attribute names (paths: `path`, `no_mangle`, `verifier::external_body`). See below. A forbid needs `patterns`, `attributes` or both |
| `allow` | File globs where the patterns and attributes may appear |
| `crates`, `dirs` | Crates (default all) and directories of each (default `["src"]`) |
| `require_comment` | In allowed files, each hit needs a line comment containing this tag on its line or in the comment/attribute block directly above |
| `[[forbid.exempt]]` | `file` and either `pattern` or `attribute` (one of this forbid's own) of a tolerated hit outside `allow`; one that matches nothing is reported as stale |

An attribute matches wherever it is applied: outer `#[x ..]` and inner
`#![x ..]`, on any item, field, statement or expression, inside
`cfg_attr(pred, .., x, ..)` at any depth, behind `unsafe(x ..)`, in macro
bodies (including `macro_rules!` templates) and in `verus!`. The name is the
attribute's path: arguments are not part of it (`#[verifier(external_body)]`
is `verifier`), and names in arguments or in a `cfg_attr` predicate do not
match. `cfg_attr` itself is a name. Doc comments are `doc` attributes. A hit
is reported at the line of its `#`. A pattern word or attribute segment
matches its raw spelling too (`include` matches `r#include!`, `path` matches
`#[r#path]`). Comments, strings and identifiers outside
an attribute never match; a pattern `path` matches the identifier anywhere,
the attribute `path` only `#[path ..]`.
A lifetime is its own token: the pattern `static` matches `static` items
(`static X`, `static mut`, in macro bodies such as `thread_local!`) but not
`&'static str`, `T: 'static` or `impl Trait + 'static`; the pattern
`'static` matches only the lifetime. Labels (`'outer:`) are lifetimes too.

```toml
[[forbid]]
name = "linkage"
attributes = ["path", "no_mangle", "export_name", "link", "link_section"]
allow = ["ffi/src/exports.rs"]
require_comment = "LINKAGE:"

[[forbid.exempt]]
file = "app/src/legacy.rs"
attribute = "path"
```

```
error[forbid]: app/src/lib.rs:42: attribute `#[no_mangle]` outside the files `linkage` allows
error[forbid]: ffi/src/exports.rs:12: attribute `#[no_mangle]` has no `// LINKAGE:` comment (`linkage`)
```

## What module rules see

* `use` items: groups, renames, globs, `self` in groups.
* Any path starting with `crate`, `self` or `super` in types, expressions,
  patterns and signatures.
* In a `use`, a first segment that is a child module of the current module
  (`use memory::x;`).
* With `resolve`: any multi-segment path outside `use` whose first segment is
  a child module or arrives through a glob (`memory::f()`); a first segment
  bound by an explicit `use` is not reported again, the `use` already is.
* Token streams of other macro invocations (`vec![crate::a::B]`): scanned for
  `crate`/`self`/`super` chains, not parsed.
* With `verus`: `verus! { }` bodies parsed with `verus_syn`, so `use` items,
  fn bodies, `requires`/`ensures`/`recommends`, spec and proof fns, `assert ...
  by { }` are covered.

Files are mapped to modules from `mod x;` declarations (`x.rs`, `x/mod.rs`,
`#[path]`) starting at each lib, proc-macro and bin target root. Files not
reachable by `mod` declarations are not checked by module rules (source lints
scan them, each as a crate of its own).

## Name resolution

With `resolve = true` (the default) strata builds a table per crate from the
same parse as the rules (`verus!` bodies included with the feature): for each
module, the items it defines (structs, enums, unions, traits, fns, consts,
statics, `type` aliases to a plain path), its `use` bindings with renames,
groups, `self`, `as`, `extern crate ... as`, and its glob imports. A path is
resolved from the module it is written in:

* `crate::`, `self::`, `super::` are followed to the named module, then each
  segment is looked up: child module, definition, explicit import, then the
  module's glob imports (recursively). An import is followed to what it
  names, so `pub use crate::x::Y as Z` chains, glob chains and glob cycles
  end at the module that defines the item. A `type` alias is followed to its
  target. `Self` in an `impl` is replaced by the impl's self type.
* The result is a module, an item with its defining module, or a path that
  leaves the crate (`std`, extern crates, unknown names), reported as
  written after local aliases are substituted.
* Each query has a budget of 2,048 steps; a name defined only in terms of
  itself does not resolve, and a query that runs out of budget or hits a
  circular import reports nothing rather than a wrong module.
* Lints use it as follows: authority matches a struct literal, associated call
  or function call whose path resolves to the listed name, in addition to the
  spelled name; `deny_reexport` follows local aliases, modules that re-export
  (named items and globs) and, for workspace dependencies, the dependency's own
  table (up to 8 crates deep).
* Resolution only adds findings. Every violation `resolve = false` reports is
  still reported, and a resolved-only finding says so (`the name resolves to
  ...`, or `written ...` for lints).

Limits of resolution (all syntactic):

* No visibility, namespaces, traits, method calls, generics or macros. Every
  binding in a module is importable; a name with several bindings uses the
  first that resolves inside the crate. `pub` matters only when listing what
  a glob re-exports.
* Single identifiers brought in by a glob (`use crate::api::*; Thing::new()`)
  are attributed at the glob: the glob reports the modules that define what
  the target module publicly re-exports, not each later use of a name.
* Items declared inside fn bodies are not in the table; a `use` inside a fn is
  treated as a binding of the enclosing module. Items generated by a macro's
  expansion are invisible (items written in an item macro's body are seen);
  `cfg` is not evaluated beyond `#[cfg(test)]`.
* `depends_on` judges the path as written (see above). The `fn main` rule
  matches calls as written.
* Cross-crate: only `deny_reexport` follows a path into a workspace
  dependency, and only dependencies that source lints scanned (crates with a
  lint rule); a path into a crate outside the workspace is never resolved.
  Module rules and authority stay inside one crate (a re-export from another
  crate is the other crate's module rule, or an authority name written as is).
* A file outside the `mod` tree (tests, examples) resolves against its own
  imports only; `crate::` in it means the file itself.

## Limits

* With `resolve = false`: path-based, not name-resolved. A reference through
  a re-export, a type alias or a glob import of a module that itself
  re-exports is attributed to the path as written, and source lints do not see
  `use gate::Permit as P; P { .. }`, a type alias, `Self { .. }` inside
  `impl Permit` or a call through a renamed import.
* `use a::b` is read as a local module only if `a` is a child module of the
  current module; extern crates and prelude names are ignored.
* An item-position macro invocation other than `verus!`
  (`cfg_rt! { pub mod runtime; }`) is parsed as a list of items when its body
  is one, and read as if the items were written there: `mod` declarations,
  inline modules, `use` items and paths, nested up to 8 deep. Any other macro
  body is token-scanned: no `use` tree structure, so `crate::a::{b, c}`
  attributes to `crate::a`. Modules a macro generates by expanding its
  definition are invisible. Without the feature, `verus!` bodies are skipped
  entirely.
* `cfg` is not evaluated except `#[cfg(test)]` skipping. `mod x;` whose file
  is missing is a warning.
* Crate rules read declared dependencies (`cargo metadata` `packages`), so
  feature-gated and target-specific deps are included; edges are by package
  name, ignoring renames.
* A file that fails to parse is skipped, so no rule sees it (`--strict` turns
  that into an error).
* Source files larger than 2 MiB, nested deeper than 256 brackets or generic
  arguments, or with more than 20,000 tokens between separators (`;` `,` `{`
  `}`) are reported as parse errors instead of risking a stack overflow in
  the parser.
* Without the `verus` feature, `verus!` bodies are skipped by the AST lints
  (unsafe counts and constructs there are invisible); `[[forbid]]` still sees
  them.
* `check_optional = false` drops an optional dependency only when cargo's
  resolve graph does not enable it, so a default feature that switches it on
  keeps the edge.

## Runtime on external workspaces

`tests/corpus.toml` pins eight workspaces (commit hashes only);
`tests/corpus/run.py` clones them (shallow), writes a config with
`cargo strata init`, requires a clean run, then removes one existing crate edge
and two module edges from the config and requires each to be reported with the
right file and line (`tests/corpus/inject.py`). Pinned runs, 64-core host,
`cargo strata check` wall time with the generated config (`resolve` on, verus
entry built with `--features verus`):

| Workspace | `.rs` files | LOC | Crates | Module rules | Wall |
| --- | --- | --- | --- | --- | --- |
| verus (`source/`) | 972 | 640k | 19 | 285 | 6.1 s |
| rust-analyzer | 1,485 | 587k | 44 | 817 | 7.7 s |
| tokio | 808 | 185k | 10 | 524 | 2.1 s |
| serde | 208 | 43k | 5 | 32 | 0.3 s |
| ripgrep | 110 | 56k | 11 | 75 | 0.7 s |
| cargo | 1,372 | 345k | 27 | 324 | 3.5 s |
| clap | 337 | 85k | 8 | 118 | 1.1 s |
| wasmtime | 2,088 | 799k | 98 | 1,267 | 17.8 s |

About 22 microseconds per line. Known gaps seen there: verus's forked rustc
crates use nightly-only syntax (`gen` blocks, default field values) that `syn`
rejects, so two files are skipped with a parse warning (an error with `--strict`);
tokio declares many modules inside `cfg_*!` macros; these are read as written
(129 module rules before that was supported, 524 now).

## Development

```sh
cargo test                  # fixtures under tests/fixtures
cargo test --features verus
cargo clippy --all-targets [--features verus]
```

Rule evaluation is pure: `crates::evaluate(config, workspace, edges)`
(`evaluate_local` with directories and path packages), `dirs::path_deps(...)` and
`modules::evaluate(...)`, `dirs::evaluate(...)` and `lints::evaluate(...)` take data in and return violations, for direct
testing without `cargo metadata` or the file system.

## Testing

* `tests/prop_crates.rs`: crate rules against a brute-force oracle written from
  this document (equality, edge-removal and edge-addition monotonicity, order
  independence, ordered-layer transitivity), plus an end-to-end variant over
  real `cargo metadata` workspaces. `STRATA_CASES=n` sets the case count.
* `tests/prop_modules.rs`: generated module trees with known references
  (use groups, renames, globs, `self`/`super` chains, inline and file
  modules, `verus!` bodies, `cfg(test)`); extraction must match exactly, module
  rules must match an oracle. Run with and without `--features verus`.
* `tests/prop_main_items.rs`: generated binary roots (items with
  attributes and doc comments around `fn main`) against an oracle for
  `[crate.main] items`.
* `tests/prop_lints.rs`: generated files (fn bodies, impls, inline and
  `cfg(test)` modules, macro arguments, `verus!` blocks) with line-exact
  ground truth; fact extraction must match it, and authority, re-export and
  unsafe-ratchet verdicts must match an oracle. `tests/prop_dirs.rs`: reach
  and placement against a closure oracle; token patterns against generated
  occurrences. Run with and without `--features verus`.
* `tests/prop_attributes.rs`: generated files with attributes in every
  position (inner, outer, fields, statements, macro bodies, `verus!`,
  `macro_rules!` templates, nested and multi-line `cfg_attr`, `unsafe(..)`,
  raw identifiers, doc comments) beside comments, strings, arguments and
  predicates that must not match; hits must equal the generated truth, and
  forbid verdicts (`allow`, `require_comment`, exemptions, `crates`, `dirs`)
  an oracle.
* `tests/prop_resolve.rs`: generated crates with `pub use` chains (renames,
  groups, `crate::`/`self::`/`super::` forms) and glob imports including
  cycles. A forward-closure oracle gives each exported name's defining
  module; `Table::resolve` must agree for every spelling, `glob_sources` must
  equal the oracle, module rules with `resolve = false` must equal an
  as-written oracle and with `resolve = true` the as-written plus
  defining-module oracle (deny exact; `depends_on` unchanged; the
  `resolve = false` violations are a subset).
  `tests/prop_resolve_lints.rs`: authority through renames, aliases and
  `Self`, and `deny_reexport` through local aliases and relay modules, against
  ground truth by construction. `tests/resolve_cases.rs`: the cases the
  path-based version missed, end to end with `resolve` on and off, including a
  re-export through a workspace dependency.
* `tests/module_patterns.rs`: patterns in module rules on a crate of
  isolated tools (top-level and grouped, a wiring module that composes
  them): `self`/`super`/`crate::` and bare paths, use groups, crate-root
  re-exports, raw identifiers, nested modules, lifetimes; specificity,
  ambiguity and malformed patterns; and every pair of rules over ten
  patterns against an oracle written from this document.
* `tests/names.rs`: `names` on layers and groups: a negative control for
  each half of the rule and the carve-out, shared names, an oracle written
  from this document, and the run end to end with the names in an included
  file, plus each configuration error with its line.
* `tests/prop_dir_axes.rs`: directory patterns against a segment-wise
  oracle (`contains`, `matches`, `substitute`), and layers and groups held by
  captured directories (members and path packages, explicit and ordered) against
  an oracle written from this document. `tests/workspaces.rs`: several
  workspaces under one config end to end: domain and version isolation,
  examples, closed workspaces and exemptions, `--manifest-path`, `root`, and
  each configuration error with its line.
* `tests/corpus_regressions.rs`: bugs found on the external workspaces,
  minimized (raw-identifier modules, use-tree line numbers, renamed
  dependencies). `tests/bad_config.rs`: each configuration error names its
  config line.
* `tests/deep_nesting.rs`: pathological nesting must be an error, not a crash.
* `fuzz/`: `cargo +nightly fuzz run scan`, `config`, `facts` and `resolve`.
