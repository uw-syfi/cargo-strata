//! Configuration checks that need the workspace: names that match nothing,
//! overlapping layers or groups, impossible `may_depend_on`. Every message
//! starts with `file:line:`.

use crate::axis::{holds, holds_unexcluded};
use crate::config::{Config, Layer, glob_match};
use crate::dirs::DirPattern;

/// Where each table and key sits in the config text (serde drops spans).
pub struct Lines<'a> {
    lines: Vec<&'a str>,
    /// (header, header line index, parent `[[crate]]` header line for modules)
    tables: Vec<(String, usize, Option<usize>)>,
}

impl<'a> Lines<'a> {
    pub fn new(text: &'a str) -> Self {
        let lines: Vec<&str> = text.lines().collect();
        let mut tables = Vec::new();
        let mut cur_crate = None;
        for (i, l) in lines.iter().enumerate() {
            let t = l.trim();
            if let Some(h) = t.strip_prefix("[[").and_then(|x| x.split("]]").next()) {
                let h = h.trim();
                if h == "crate" {
                    cur_crate = Some(i);
                }
                let parent = (h == "crate.module").then_some(cur_crate).flatten();
                tables.push((h.to_string(), i, parent));
            }
        }
        Lines { lines, tables }
    }

    fn end(&self, tbl: usize) -> usize {
        let start = self.tables[tbl].1;
        // The next table header of any kind ends this one.
        (start + 1..self.lines.len())
            .find(|&i| self.lines[i].trim_start().starts_with('['))
            .unwrap_or(self.lines.len())
    }

    /// 1-based line of `key = ...` in table `tbl`, else the header line.
    fn key_line(&self, tbl: usize, key: &str) -> usize {
        let (start, end) = (self.tables[tbl].1, self.end(tbl));
        (start + 1..end)
            .find(|&i| {
                let t = self.lines[i].trim_start();
                t.starts_with(key) && t[key.len()..].trim_start().starts_with('=')
            })
            .unwrap_or(start)
            + 1
    }

    /// Table index of the `i`-th `[[header]]` table (0 when absent).
    pub fn nth(&self, header: &str, i: usize) -> usize {
        (0..self.tables.len())
            .filter(|&t| self.tables[t].0 == header)
            .nth(i)
            .unwrap_or(0)
    }

    /// 1-based line of `key = ...` in table `tbl`, else its header line
    /// (1 when the config has no tables).
    pub fn key_line_of(&self, tbl: usize, key: &str) -> usize {
        if self.tables.is_empty() {
            return 1;
        }
        self.key_line(tbl, key)
    }

    /// Line of the quoted `item` in the array `key` of `tbl` (else the key line).
    pub fn item_line(&self, tbl: usize, key: &str, item: &str) -> usize {
        if self.tables.is_empty() {
            return 1;
        }
        let k = self.key_line(tbl, key);
        let end = self.end(tbl);
        let needle = format!("\"{item}\"");
        (k - 1..end)
            .find(|&i| self.lines[i].contains(&needle))
            .map(|i| i + 1)
            .unwrap_or(k)
    }

    /// Table of `header` whose string key `key` equals `val`.
    pub fn find(&self, header: &str, key: &str, val: &str) -> Option<usize> {
        let needle = format!("\"{val}\"");
        (0..self.tables.len()).find(|&t| {
            self.tables[t].0 == header && {
                let l = self.key_line(t, key);
                l > self.tables[t].1 + 1 && self.lines[l - 1].contains(&needle)
            }
        })
    }

    /// Module rule `path` inside the `[[crate]]` whose name is `krate`.
    pub fn find_module(&self, krate: &str, path: &str) -> Option<usize> {
        let needle = format!("\"{path}\"");
        (0..self.tables.len()).find(|&t| {
            self.tables[t].0 == "crate.module"
                && self.tables[t].2.is_some_and(|p| {
                    self.tables.iter().position(|x| x.1 == p).is_some_and(|ci| {
                        let l = self.key_line(ci, "name");
                        self.lines[l - 1].contains(&format!("\"{krate}\""))
                    })
                })
                && self.lines[self.key_line(t, "path") - 1].contains(&needle)
        })
    }
}

fn is_glob(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

#[allow(clippy::too_many_arguments)]
fn axis(
    out: &mut Vec<String>,
    warn: &mut Vec<String>,
    unknown_ok: bool,
    f: &str,
    lines: &Lines,
    header: &str,
    what: &str,
    layers: &[Layer],
    ws: &[(String, Option<String>)],
) {
    let tbl_of = |l: &Layer| lines.find(header, "name", &l.name).unwrap_or(0);
    let at = |t: usize, key: &str, item: &str| lines.item_line(t, key, item);
    // Duplicate names.
    for (i, l) in layers.iter().enumerate() {
        if layers[..i].iter().any(|p| p.name == l.name) {
            let t = (0..lines.tables.len())
                .filter(|&t| lines.tables[t].0 == header)
                .nth(i)
                .unwrap_or(0);
            out.push(format!(
                "{f}:{}: {what} `{}` is defined twice",
                lines.key_line(t, "name"),
                l.name
            ));
        }
    }
    // Position-based table lookup (names may repeat).
    let tables: Vec<usize> = (0..lines.tables.len())
        .filter(|&t| lines.tables[t].0 == header)
        .collect();
    let tbl = |i: usize| tables.get(i).copied().unwrap_or_else(|| tbl_of(&layers[i]));
    for (i, l) in layers.iter().enumerate() {
        if let Some(d) = &l.dir
            && let Err(e) = DirPattern::new(d)
        {
            out.push(format!(
                "{f}:{}: {what} `{}`: `dir = \"{d}\"` is not a directory pattern: {e}",
                lines.key_line(tbl(i), "dir"),
                l.name
            ));
            continue;
        }
        match (&l.crates, &l.dir) {
            (None, None) => out.push(format!(
                "{f}:{}: {what} `{}`: needs `crates`, `dir` or both",
                lines.key_line(tbl(i), "name"),
                l.name
            )),
            (Some(globs), _) => {
                for g in globs.iter().filter(|_| !unknown_ok) {
                    if !ws.iter().any(|(n, _)| glob_match(g, n)) {
                        out.push(format!(
                            "{f}:{}: {what} `{}`: `{g}` matches no workspace crate",
                            at(tbl(i), "crates", g),
                            l.name
                        ));
                    }
                }
            }
            (None, Some(d)) => {
                if !unknown_ok
                    && !ws
                        .iter()
                        .any(|(n, dir)| holds(l, n, dir.as_deref()).is_some())
                {
                    out.push(format!(
                        "{f}:{}: {what} `{}`: `dir = \"{d}\"` holds no workspace crate",
                        lines.key_line(tbl(i), "dir"),
                        l.name
                    ));
                }
            }
        }
        for g in l.exclude.iter().filter(|_| !unknown_ok) {
            if !ws.iter().any(|(n, dir)| {
                glob_match(g, n) && holds_unexcluded(l, n, dir.as_deref()).is_some()
            }) {
                out.push(format!(
                    "{f}:{}: {what} `{}`: `exclude` entry `{g}` matches no crate the {what} would hold",
                    at(tbl(i), "exclude", g),
                    l.name
                ));
            }
        }
        for (key, list) in [
            ("may_depend_on", l.may_depend_on.as_deref().unwrap_or(&[])),
            ("must_depend_on", l.must_depend_on.as_slice()),
        ] {
            for dep in list {
                if !layers.iter().any(|o| &o.name == dep) {
                    out.push(format!(
                        "{f}:{}: {what} `{}`: {key} names unknown {what} `{dep}`",
                        at(tbl(i), key, dep),
                        l.name
                    ));
                }
            }
        }
    }
    // A crate in two layers/groups: the first would silently win.
    let key_of = |l: &Layer| if l.crates.is_some() { "crates" } else { "dir" };
    for (n, dir) in ws {
        let hits: Vec<usize> = (0..layers.len())
            .filter(|&i| holds(&layers[i], n, dir.as_deref()).is_some())
            .collect();
        if hits.len() > 1 {
            let (a, b) = (hits[0], hits[1]);
            let line = match layers[b].crates.iter().flatten().find(|g| glob_match(g, n)) {
                Some(g) => at(tbl(b), "crates", g),
                None => lines.key_line(tbl(b), "dir"),
            };
            let msg = format!(
                "{f}:{line}: crate `{n}` is in {what}s `{}` (line {}) and `{}`: overlapping {what}s; \
                 each crate may be in one",
                layers[a].name,
                lines.key_line(tbl(a), key_of(&layers[a])),
                layers[b].name
            );
            if !out.contains(&msg) {
                out.push(msg);
            }
        }
    }
    // Cycle through may_depend_on (self edges are fine).
    let idx = |name: &str| layers.iter().position(|l| l.name == name);
    let edges: Vec<Vec<usize>> = layers
        .iter()
        .enumerate()
        .map(|(i, l)| {
            l.may_depend_on
                .iter()
                .flatten()
                .filter_map(|d| idx(d))
                .filter(|&j| j != i)
                .collect()
        })
        .collect();
    let mut state = vec![0u8; layers.len()];
    let mut stack: Vec<usize> = Vec::new();
    fn dfs(
        u: usize,
        edges: &[Vec<usize>],
        state: &mut [u8],
        stack: &mut Vec<usize>,
    ) -> Option<Vec<usize>> {
        state[u] = 1;
        stack.push(u);
        for &v in &edges[u] {
            if state[v] == 1 {
                let p = stack.iter().position(|&x| x == v).unwrap();
                return Some(stack[p..].to_vec());
            }
            if state[v] == 0
                && let Some(c) = dfs(v, edges, state, stack)
            {
                return Some(c);
            }
        }
        stack.pop();
        state[u] = 2;
        None
    }
    for u in 0..layers.len() {
        if state[u] == 0
            && let Some(cycle) = dfs(u, &edges, &mut state, &mut stack)
        {
            let names: Vec<&str> = cycle.iter().map(|&i| layers[i].name.as_str()).collect();
            let next = layers[cycle[(1) % cycle.len()]].name.as_str();
            // A permission matrix may allow both directions (crates still
            // cannot cycle: cargo rejects that), so this is a warning.
            warn.push(format!(
                "{f}:{}: {what}s permit each other in a cycle: {} -> {} (allowed, but check it is intended)",
                at(tbl(cycle[0]), "may_depend_on", next),
                names.join(" -> "),
                names[0]
            ));
            break;
        }
    }
}

/// All configuration errors for `cfg` (parsed from `text`) against the
/// workspace crates `ws` (name, directory relative to the root). `f` is the
/// config file name for messages.
pub fn validate(
    cfg: &Config,
    text: &str,
    ws: &[(String, Option<String>)],
    f: &str,
) -> (Vec<String>, Vec<String>) {
    let lines = Lines::new(text);
    let mut out = Vec::new();
    let mut warn = Vec::new();
    let ok = cfg.allow_unknown_names;
    axis(
        &mut out,
        &mut warn,
        ok,
        f,
        &lines,
        "layer",
        "layer",
        &cfg.layers,
        ws,
    );
    axis(
        &mut out,
        &mut warn,
        ok,
        f,
        &lines,
        "group",
        "group",
        &cfg.groups,
        ws,
    );
    let crate_tables: Vec<usize> = (0..lines.tables.len())
        .filter(|&t| lines.tables[t].0 == "crate")
        .collect();
    for (i, r) in cfg.crates.iter().enumerate() {
        let t = crate_tables.get(i).copied().unwrap_or(0);
        if !ok && !ws.iter().any(|(n, _)| glob_match(&r.name, n)) {
            out.push(format!(
                "{f}:{}: `[[crate]] name = \"{}\"` matches no workspace crate",
                lines.key_line(t, "name"),
                r.name
            ));
        }
        for (key, list) in [
            ("allow", r.allow.as_deref().unwrap_or(&[])),
            ("allow_dev", &r.allow_dev[..]),
        ] {
            for d in list {
                if !ok && !is_glob(d) && !ws.iter().any(|(n, _)| n == d) {
                    out.push(format!(
                        "{f}:{}: crate `{}`: `{key}` names `{d}`, which is not a workspace crate",
                        lines.item_line(t, key, d),
                        r.name
                    ));
                }
            }
        }
    }
    module_patterns(&mut out, f, &lines, cfg);
    forbids(&mut out, f, &lines, cfg);
    (out, warn)
}

/// `[[crate.module]]`: every module path (`path`, `depends_on`, `deny`,
/// `exempt`) is a valid module pattern.
fn module_patterns(out: &mut Vec<String>, f: &str, lines: &Lines, cfg: &Config) {
    let headers: Vec<usize> = (0..lines.tables.len())
        .filter(|&t| lines.tables[t].0 == "crate.module")
        .collect();
    for (m, &t) in cfg.crates.iter().flat_map(|r| &r.modules).zip(&headers) {
        let entries = std::iter::once(("path", &m.path))
            .chain(m.depends_on.iter().flatten().map(|d| ("depends_on", d)))
            .chain(m.deny.iter().map(|d| ("deny", d)))
            .chain(m.exempt.iter().map(|d| ("exempt", d)));
        for (key, p) in entries {
            if let Err(e) = crate::modules::ModulePattern::check(p) {
                out.push(format!(
                    "{f}:{}: module rule `{}`: `{key}` entry `{p}` is not a module pattern: {e}",
                    lines.item_line(t, key, p),
                    m.path
                ));
            }
        }
    }
}

/// A Rust path of identifiers, `a` or `a::b` (an attribute name).
fn is_attr_name(s: &str) -> bool {
    s.split("::").all(|seg| {
        let mut c = seg.chars();
        c.next().is_some_and(|c| c.is_alphabetic() || c == '_')
            && c.all(|c| c.is_alphanumeric() || c == '_')
    })
}

/// `[[forbid]]`: something to forbid, well-formed attribute names, and
/// exemptions that name one of the forbid's own patterns or attributes.
fn forbids(out: &mut Vec<String>, f: &str, lines: &Lines, cfg: &Config) {
    let headers: Vec<usize> = (0..lines.tables.len())
        .filter(|&t| lines.tables[t].0 == "forbid")
        .collect();
    for (i, fb) in cfg.forbids.iter().enumerate() {
        let Some(&t) = headers.get(i) else { break };
        if fb.patterns.is_empty() && fb.attributes.is_empty() {
            out.push(format!(
                "{f}:{}: forbid `{}`: needs `patterns` or `attributes`",
                lines.tables[t].1 + 1,
                fb.name
            ));
        }
        for a in &fb.attributes {
            if !is_attr_name(a) {
                out.push(format!(
                    "{f}:{}: forbid `{}`: `attributes` entry `{a}` is not an attribute name; write the path alone, as in `path` or `verifier::external_body`",
                    lines.item_line(t, "attributes", a),
                    fb.name
                ));
            }
        }
        // `[[forbid.exempt]]` tables up to the next `[[forbid]]`, in order.
        let next = headers.get(i + 1).copied().unwrap_or(lines.tables.len());
        let exempts: Vec<usize> = (t + 1..next)
            .filter(|&e| lines.tables[e].0 == "forbid.exempt")
            .collect();
        for (k, e) in fb.exempt.iter().enumerate() {
            let at = exempts
                .get(k)
                .map_or(lines.tables[t].1 + 1, |&x| lines.tables[x].1 + 1);
            let problem = match (&e.pattern, &e.attribute) {
                (Some(_), Some(_)) | (None, None) => {
                    Some("set exactly one of `pattern` and `attribute`".to_string())
                }
                (Some(p), None) if !fb.patterns.contains(p) => {
                    Some(format!("pattern `{p}` is not in its `patterns`"))
                }
                (None, Some(a)) if !fb.attributes.contains(a) => {
                    Some(format!("attribute `{a}` is not in its `attributes`"))
                }
                _ => None,
            };
            if let Some(p) = problem {
                out.push(format!(
                    "{f}:{at}: forbid `{}`: exemption for `{}`: {p}",
                    fb.name, e.file
                ));
            }
        }
    }
}
