use serde::Deserialize;

#[derive(Debug, Deserialize, Default, Clone)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Check dev-dependency edges too (default false).
    #[serde(default)]
    pub check_dev: bool,
    /// Check build-dependency edges (default true).
    #[serde(default = "yes")]
    pub check_build: bool,
    /// Check optional (feature-gated) dependencies too (default true).
    /// `cargo metadata`'s resolve graph omits optional deps whose feature is
    /// off; this reads the declared dependencies, which include them.
    #[serde(default = "yes")]
    pub check_optional: bool,
    /// Features (`crate/feature`) only dev-dependencies may enable: test
    /// support that must never compile into a normal build. No normal, build
    /// or optional dependency may enable one, directly or through one of its
    /// own features, and a crate's feature may forward to one only when that
    /// feature is listed too.
    #[serde(default)]
    pub dev_only_features: Vec<String>,
    /// Report every `may_depend_on` entry (other than the entry's own name)
    /// that no dependency uses (default false): a layer allowed to depend on
    /// another although none of its crates does.
    #[serde(default)]
    pub report_unused_edges: bool,
    /// Do not reject names in the config that match no workspace crate or
    /// module (default false). For one config shared by checkouts whose
    /// member sets differ.
    #[serde(default)]
    pub allow_unknown_names: bool,
    /// Skip `#[cfg(test)]` modules, fns and uses in module checks (default true).
    #[serde(default = "yes")]
    pub skip_cfg_test: bool,
    /// Resolve names inside a crate (re-exports, globs, renames, `Self`,
    /// type aliases) before applying module rules and the authority and
    /// re-export lints (default true). `false` keeps the path-as-written
    /// behavior.
    #[serde(default = "yes")]
    pub resolve: bool,
    /// Apply the layer axis to dev edges too (default false).
    #[serde(default)]
    pub layer_dev: bool,
    /// Apply the group axis to dev edges too (default true).
    #[serde(default = "yes")]
    pub group_dev: bool,
    /// Directory (relative to the config file's directory) that every
    /// directory and file in this config is relative to. Default: the
    /// workspace root, or with `[[workspace]]` the config file's directory.
    pub root: Option<String>,
    /// Path dependencies that are not workspace members (packages with no
    /// registry or git source) count as workspace crates for the crate rules:
    /// they join layers and groups, and `allow` lists judge them. Only edges
    /// from members are checked (default false).
    #[serde(default)]
    pub path_packages: bool,
    /// The workspaces this config governs. Absent: the one workspace of
    /// `--manifest-path` (or the current directory).
    #[serde(default, rename = "workspace")]
    pub workspaces: Vec<Workspace>,
    /// Every workspace crate (`true`), or every one matching these globs,
    /// must belong to a layer.
    #[serde(default)]
    pub require_layer: Require,
    /// The same for groups.
    #[serde(default)]
    pub require_group: Require,
    /// Files and directories (relative to the config file's directory)
    /// holding more `[[layer]]` entries. A directory contributes every
    /// `*.toml` file in it, sorted by name. Their layers follow this file's
    /// own, in the order listed.
    #[serde(default)]
    pub include: Vec<String>,
    /// Layers, ordered lowest first unless `may_depend_on` is given.
    #[serde(default, rename = "layer")]
    pub layers: Vec<Layer>,
    /// A second, independent axis with the same shape as layers.
    #[serde(default, rename = "group")]
    pub groups: Vec<Layer>,
    #[serde(default, rename = "crate")]
    pub crates: Vec<CrateRule>,
    /// JSON file (relative to the workspace root) mapping crate name to its
    /// allowed number of unsafe sites, for crates with `unsafe = "ratchet"`.
    pub unsafe_ratchet: Option<String>,
    /// Source lints (authority, re-export, unsafe, ...) skip `#[cfg(test)]`
    /// items (default false: they see test code).
    #[serde(default)]
    pub lint_skip_cfg_test: bool,
    /// Files (globs relative to the workspace root) the source lints skip,
    /// for example fixtures that are not valid Rust.
    #[serde(default)]
    pub lint_exclude: Vec<String>,
    /// Types (or functions) that only listed files may construct.
    #[serde(default, rename = "authority")]
    pub authority: Vec<Authority>,
    /// Token patterns and attributes allowed only in listed files.
    #[serde(default, rename = "forbid")]
    pub forbids: Vec<Forbid>,
    /// Crates that some root crate's build must reach (`[reach]`).
    pub reach: Option<Reach>,
    /// What the crates of a workspace that builds on another one may stand
    /// on (`[outside]`).
    pub outside: Option<Outside>,
    /// Where files stand that belong to no crate (`[files]`).
    pub files: Option<Files>,
}

/// `[files]`: every file git tracks under `root` lives in a workspace crate's
/// directory or in one of `places`.
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Files {
    /// Directory patterns (relative to `root`; `.` is the root itself). One
    /// holds the files directly in the directories it matches; with `/**` at
    /// its end those of every directory below too. One that holds no file is
    /// a finding.
    pub places: Vec<String>,
}

/// `[reach]`: every member living in or under one of `dirs` must be
/// reachable from a `roots` crate through normal and build dependencies
/// (optional ones too while `check_optional` holds; never dev), or be named
/// by an exemption file in `allow_dir`. A library nothing ships is dead code
/// or a second copy of something a root re-implements.
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    /// Crate-name globs of the root crates (the shipped binaries).
    pub roots: Vec<String>,
    /// Directories (relative to `root`, `/`-separated): every member living
    /// in or under one must be reachable.
    pub dirs: Vec<String>,
    /// Crate-name globs carved out of `dirs`.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Directory (relative to the config file's directory) of exemptions:
    /// one `<crate>.toml` file per unreachable crate, with `crate`, `owner`,
    /// `expires` (RFC 3339 with an offset) and `reason`. An expired entry
    /// is an error, and so is a stale one (its crate is reachable, or no
    /// longer a member under `dirs`), so the list only shrinks. A missing
    /// directory holds no exemptions.
    pub allow_dir: Option<String>,
}

/// `[outside]`: this workspace builds on another one, its home. Each crate it
/// stands on must be a member of one of the two, or a package the home is
/// built with; no member has a build script or is a macro crate; and a member
/// with `[package.metadata.verus] verify = true` uses only what is proved.
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Outside {
    /// The home workspace's directory (relative to the config file's
    /// directory, or absolute).
    pub home: String,
    /// The verus-lint config file (relative to `home`) with the one rule of
    /// kind `crate_classes`: which of the home's crates are trusted, a
    /// proposer, a shell, an assembly or ground.
    pub classes: String,
    /// Directory patterns (relative to `home`) of its crates of plain data,
    /// which a verified crate may use though nobody proved them.
    #[serde(default)]
    pub data: Vec<String>,
    /// What a verified crate uses all the same.
    #[serde(default)]
    pub may_use: Vec<MayUse>,
}

/// An `[[outside.may_use]]` entry. One that allows nothing is a finding.
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct MayUse {
    #[serde(rename = "crate")]
    pub krate: String,
    /// A directory of the home's, or the name of any other package.
    pub uses: String,
    pub reason: String,
}

/// A `[[workspace]]` entry: the workspaces whose root directory matches
/// `dir`, each checked with this config.
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    /// Directory pattern (relative to `root`) of the workspace roots; a
    /// `{name}` segment captures that directory's name for `path_deps`.
    pub dir: String,
    /// If present, every path dependency of a member lives in the
    /// workspace's own directory or under one of these directory patterns
    /// (`{name}` takes the value `dir` captured). `[]`: a closed workspace.
    pub path_deps: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Forbid {
    /// Label used in messages.
    pub name: String,
    /// Token patterns: space-separated words matched against consecutive
    /// tokens at one nesting level. A word is an identifier, a `a::b` path,
    /// `name(` (a call: the identifier followed by a parenthesized group, not
    /// preceded by `.` or `:`), `name()` (call with no arguments) or `'name`
    /// (a lifetime or label). Identifier and call words never match the name
    /// of a lifetime: `static` does not match `&'static str`.
    #[serde(default)]
    pub patterns: Vec<String>,
    /// Attribute names (paths such as `path` or `verifier::external_body`):
    /// any application `#[x ..]` or `#![x ..]`, also inside
    /// `cfg_attr(pred, ..)` and behind `unsafe(..)`. At least one of
    /// `patterns` and `attributes` must be non-empty.
    #[serde(default)]
    pub attributes: Vec<String>,
    /// Files (globs relative to the workspace root) where the patterns and
    /// attributes are allowed.
    #[serde(default)]
    pub allow: Vec<String>,
    /// Crates (name globs) checked; default all.
    #[serde(default = "star")]
    pub crates: Vec<String>,
    /// Directories of each crate to scan (default `src`).
    #[serde(default = "src_dir")]
    pub dirs: Vec<String>,
    /// In the allowed files, every hit needs a line comment containing this
    /// tag on its line or in the comment/attribute block directly above it.
    pub require_comment: Option<String>,
    /// Hits in a file outside `allow` that are tolerated (a grandfathered
    /// use). An entry that matches no hit is reported as stale.
    #[serde(default)]
    pub exempt: Vec<ForbidExempt>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct ForbidExempt {
    pub file: String,
    /// One of the forbid's `patterns`; set exactly one of `pattern` and
    /// `attribute`.
    pub pattern: Option<String>,
    /// One of the forbid's `attributes`.
    pub attribute: Option<String>,
}

impl ForbidExempt {
    /// Is this the exemption of hit `what` (a pattern, or an attribute when
    /// `attr`) in `file`?
    pub fn covers(&self, file: &str, what: &str, attr: bool) -> bool {
        let want = if attr { &self.attribute } else { &self.pattern };
        self.file == file && want.as_deref() == Some(what)
    }
}

fn src_dir() -> Vec<String> {
    vec!["src".into()]
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Authority {
    /// Label used in messages.
    pub name: String,
    /// The type whose construction is restricted.
    #[serde(rename = "type")]
    pub ty: Option<String>,
    /// Restrict `Type { .. }` struct literals (default true when `type` is set).
    #[serde(default = "yes")]
    pub literal: bool,
    /// Associated functions of the type whose call counts as construction
    /// (`Type::new(..)`).
    #[serde(default)]
    pub assoc: Vec<String>,
    /// Free functions (matched by last path segment, not methods) whose call
    /// counts as construction.
    #[serde(default)]
    pub calls: Vec<String>,
    /// Files (globs relative to the workspace root) allowed to construct it.
    #[serde(default)]
    pub allow: Vec<String>,
    /// Crates (name globs) whose files are checked; default all.
    #[serde(default = "star")]
    pub crates: Vec<String>,
    /// Directories of each crate to scan (default the whole crate dir).
    #[serde(default = "dot")]
    pub dirs: Vec<String>,
    /// A construct on a line containing this text, or inside a fn whose
    /// text contains it, is exempt (a negative control).
    pub exempt_marker: Option<String>,
}

fn star() -> Vec<String> {
    vec!["*".into()]
}
fn dot() -> Vec<String> {
    vec![".".into()]
}

/// Which workspace crates must belong to a layer (or group): none, all
/// (`true`), or those matching a list of crate-name globs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "RequireRepr")]
pub enum Require {
    #[default]
    None,
    All,
    Crates(Vec<String>),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RequireRepr {
    Flag(bool),
    Crates(Vec<String>),
}

impl From<RequireRepr> for Require {
    fn from(r: RequireRepr) -> Self {
        match r {
            RequireRepr::Flag(false) => Require::None,
            RequireRepr::Flag(true) => Require::All,
            RequireRepr::Crates(g) => Require::Crates(g),
        }
    }
}

impl From<bool> for Require {
    fn from(b: bool) -> Self {
        RequireRepr::Flag(b).into()
    }
}

impl Require {
    /// Whether crate `name` must belong to the axis.
    pub fn covers(&self, name: &str) -> bool {
        match self {
            Require::None => false,
            Require::All => true,
            Require::Crates(g) => g.iter().any(|p| glob_match(p, name)),
        }
    }
}

/// `fn main` may call only what is listed here.
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct MainRule {
    /// Path calls (`a::b::f`, segments joined by `::`) and bare calls (`Some`)
    /// main may make besides the entries.
    #[serde(default)]
    pub calls: Vec<String>,
    /// Method names main may call.
    #[serde(default)]
    pub methods: Vec<String>,
    /// Entry points: main must call at least one of them in total, and each
    /// at most once.
    #[serde(default)]
    pub entries: Vec<String>,
    /// If present, the binary's root file may hold only `fn main`, inner
    /// attributes and top-level items whose `kind name` (`mod neg`,
    /// `use`, `fn helper`) matches one of these globs.
    #[serde(default)]
    pub items: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum UnsafePolicy {
    /// Count unsafe sites in `src/`; the count must equal the ratchet entry.
    Ratchet,
    /// Every lib/bin target root must carry `#![forbid(unsafe_code)]`.
    Forbid,
}

fn yes() -> bool {
    true
}

/// A layer (in `[[layer]]`) or a group (in `[[group]]`): a named set of
/// crates. Without `may_depend_on`, layers are ordered, lowest first, and a
/// crate may depend on its own and lower layers. With `may_depend_on`, that
/// list is exact (own layer is not implicit) and ordering is not consulted.
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub name: String,
    /// Crate-name globs belonging to this layer. Absent: the crates that
    /// live under `dir`.
    pub crates: Option<Vec<String>>,
    pub may_depend_on: Option<Vec<String>>,
    /// Names of entries on the same axis: every member must have a normal
    /// dependency on at least one crate of each (a test harness layer that
    /// must exercise the engine, say). Counted on normal edges only; a
    /// dev-dependency does not make the member use it.
    #[serde(default)]
    pub must_depend_on: Vec<String>,
    /// Members may not depend on crates matching these globs, on any edge
    /// kind the axis applies to. `layer_exempt`/`group_exempt` suppress it.
    #[serde(default)]
    pub deny: Vec<String>,
    /// Like `deny`, for normal edges only.
    #[serde(default)]
    pub deny_normal: Vec<String>,
    /// If present, normal dependencies on crates outside the workspace must
    /// match one of these globs (`[]` forbids all external normal deps).
    pub external_allow: Option<Vec<String>>,
    /// Normal dependencies on crates outside the workspace matching these
    /// globs are violations.
    #[serde(default)]
    pub external_deny: Vec<String>,
    /// Apply `external_allow` and `external_deny` to build dependencies
    /// too (a build script's crates run at build time, so a closed layer
    /// may want them closed as well).
    #[serde(default)]
    pub external_build: bool,
    /// Directory pattern (relative to `root`, `/`-separated) every member
    /// crate must live in or under; without `crates`, the members are the
    /// crates living there. A `{name}` segment splits the entry into one
    /// instance per captured name: an edge the entry allows by name is
    /// allowed only between instances that agree on every capture name both
    /// entries have.
    pub dir: Option<String>,
    /// Crate-name globs this entry does not hold, though they match `crates`
    /// or live under `dir`, so a later entry can hold them instead.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Crate-name globs naming this entry's kind of crate: every member must
    /// match one, and a crate that matches one (on this axis) must belong to
    /// an entry whose `names` it matches. Empty: no naming rule.
    #[serde(default)]
    pub names: Vec<String>,
    /// Crate-name globs carved out of `names`.
    #[serde(default)]
    pub names_exclude: Vec<String>,
    /// Directory patterns (the `dir` syntax) this entry does not hold, though
    /// its crates match `crates` or live under `dir`: a crate living in or
    /// under one belongs to another entry, if any. A carve-out names a place,
    /// which may hold no crate yet, so an entry matching nothing is fine.
    #[serde(default)]
    pub exclude_dirs: Vec<String>,
    /// The entry may hold no crate: a tier that waits for its first crate.
    /// Without it (and without `allow_unknown_names`), a `dir` holding no
    /// workspace crate, a `crates` glob matching none and an `exclude` glob
    /// matching none are configuration errors.
    #[serde(default)]
    pub allow_empty: bool,
    /// `false`: `report_unused_edges` does not judge this entry's
    /// `may_depend_on`, which is a fixed rule (say, which plugin kinds may use
    /// which) rather than an inventory of the edges in use. Only `false` is
    /// accepted; leave it out otherwise.
    #[serde(default)]
    pub report_unused: Option<bool>,
}

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct CrateRule {
    /// Crate-name glob this rule applies to.
    pub name: String,
    /// Directory pattern (the `dir` syntax of layers): the rule applies only
    /// to crates matching `name` that live in or under it, minus
    /// `exclude_dirs`. Only `deny_reach` may be set beside it.
    #[serde(default)]
    pub dir: Option<String>,
    /// Directory patterns carved out of `dir`.
    #[serde(default)]
    pub exclude_dirs: Vec<String>,
    /// If present, the exact set (globs) of workspace crates this crate may
    /// depend on through normal and build edges. Unlisted workspace
    /// dependencies are violations.
    pub allow: Option<Vec<String>>,
    /// Extra workspace crates allowed through dev edges only.
    #[serde(default)]
    pub allow_dev: Vec<String>,
    /// Dependencies matching these globs are always violations (any crate,
    /// workspace or not, any edge kind).
    #[serde(default)]
    pub deny: Vec<String>,
    /// Like `deny`, for normal edges only.
    #[serde(default)]
    pub deny_normal: Vec<String>,
    /// No crate matching these globs may be reachable through normal edges
    /// among workspace crates.
    #[serde(default)]
    pub deny_reach: Vec<String>,
    /// Dependencies exempt from the layer axis (a grandfathered edge). An
    /// exemption that suppresses no violation is itself reported as stale.
    #[serde(default)]
    pub layer_exempt: Vec<String>,
    /// Same, for the group axis.
    #[serde(default)]
    pub group_exempt: Vec<String>,
    /// Path dependencies (crate-name globs) exempt from the `path_deps` rule
    /// of this crate's workspace. An exemption that suppresses nothing is
    /// reported as stale.
    #[serde(default)]
    pub path_deps_exempt: Vec<String>,
    /// Parse `verus! { }` bodies for module rules (needs the `verus` feature).
    #[serde(default)]
    pub verus: bool,
    /// Directory globs (relative to the workspace root) that must not hold
    /// any package reachable through dependencies of this crate.
    #[serde(default)]
    pub deny_reach_dir: Vec<String>,
    /// Directory globs (relative to the workspace root) that source files of
    /// this crate may not pull in through `#[path]` or `include!`.
    #[serde(default)]
    pub deny_source_dir: Vec<String>,
    /// Crates (as written in source, `-` and `_` equal) whose items this
    /// crate may not `pub use`, except the names in `allow_reexport`.
    #[serde(default)]
    pub deny_reexport: Vec<String>,
    /// Leaf names allowed through `deny_reexport`; `"*"` lifts the rule.
    #[serde(default)]
    pub allow_reexport: Vec<String>,
    /// Unsafe-code policy for this crate.
    #[serde(rename = "unsafe")]
    pub unsafe_policy: Option<UnsafePolicy>,
    /// Restrictions on the body of `fn main` in this crate's binaries.
    pub main: Option<MainRule>,
    /// Every item in `src/` must be a `use`, `mod`, `extern crate` or sit
    /// inside `verus! { }`.
    #[serde(default)]
    pub verus_only: bool,
    /// Modules of this crate (paths from the crate root) through which other
    /// workspace crates may name its items. A path from a dependent crate
    /// whose module is neither the crate root nor listed here is a violation
    /// (`error[surface]`). Absent: no rule.
    pub public_modules: Option<Vec<String>>,
    /// Crate-name globs of the dependent crates `public_modules` applies to.
    /// Absent: every workspace crate that depends on this one.
    pub public_modules_for: Option<Vec<String>>,
    #[serde(default, rename = "module")]
    pub modules: Vec<ModuleRule>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ModuleRule {
    /// Module path relative to the crate root, e.g. `memory` or `a::b`.
    pub path: String,
    /// If present, the module may reference only itself and these modules
    /// (prefix match on module paths). Absent: no allowlist.
    pub depends_on: Option<Vec<String>>,
    /// Modules this module must never reference.
    #[serde(default)]
    pub deny: Vec<String>,
    /// Modules this module may reference although `deny` or `depends_on`
    /// would reject them (a grandfathered edge). An entry that suppresses no
    /// violation is reported as stale.
    #[serde(default)]
    pub exempt: Vec<String>,
}

pub fn glob_match(pat: &str, name: &str) -> bool {
    glob::Pattern::new(pat)
        .map(|p| p.matches(name))
        .unwrap_or(false)
}

impl CrateRule {
    /// Whether a crate living in `dir` (root-relative; `None` outside the
    /// root) is selected by `dir` and `exclude_dirs`. Without `dir`, every
    /// crate is; with it, a crate outside the root never is. A malformed
    /// pattern selects nothing (validation reports it).
    pub fn selects_dir(&self, dir: Option<&str>) -> bool {
        let Some(pat) = &self.dir else { return true };
        let Some(dir) = dir else { return false };
        let within = |p: &str| {
            crate::dirs::DirPattern::new(p)
                .ok()
                .is_some_and(|p| p.contains(dir).is_some())
        };
        within(pat) && !self.exclude_dirs.iter().any(|p| within(p))
    }

    /// The keys set beside `dir` other than `name` and `deny_reach`.
    pub fn keys_beside_dir(&self) -> Vec<&'static str> {
        let set = [
            ("allow", self.allow.is_some()),
            ("allow_dev", !self.allow_dev.is_empty()),
            ("deny", !self.deny.is_empty()),
            ("deny_normal", !self.deny_normal.is_empty()),
            ("layer_exempt", !self.layer_exempt.is_empty()),
            ("group_exempt", !self.group_exempt.is_empty()),
            ("path_deps_exempt", !self.path_deps_exempt.is_empty()),
            ("verus", self.verus),
            ("deny_reach_dir", !self.deny_reach_dir.is_empty()),
            ("deny_source_dir", !self.deny_source_dir.is_empty()),
            ("deny_reexport", !self.deny_reexport.is_empty()),
            ("allow_reexport", !self.allow_reexport.is_empty()),
            ("unsafe", self.unsafe_policy.is_some()),
            ("main", self.main.is_some()),
            ("verus_only", self.verus_only),
            ("public_modules", self.public_modules.is_some()),
            ("public_modules_for", self.public_modules_for.is_some()),
            ("modules", !self.modules.is_empty()),
        ];
        set.iter().filter(|(_, on)| *on).map(|(k, _)| *k).collect()
    }
}
