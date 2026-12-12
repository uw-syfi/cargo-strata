//! Reading the config: the main file and the files its `include` names.
//!
//! An included file holds only `[[layer]]` entries. Layers are merged in
//! order: the main file's own layers first, then each `include` entry in
//! the order written (a directory's `*.toml` files sorted by name). A layer
//! name defined twice anywhere an included file is involved is refused here,
//! naming both places; a name defined twice within the main file alone is
//! left to [`crate::validate`], as before `include` existed.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::config::{Config, Layer};
use crate::validate::Lines;

/// One config file: the name messages print and its text.
#[derive(Debug, Clone)]
pub struct Source {
    pub name: String,
    pub text: String,
}

/// A parsed config and where each of its layers was written.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The merged config: `layers` holds every file's layers, in order.
    pub cfg: Config,
    /// `sources[0]` is the main file, then each included file in order.
    pub sources: Vec<Source>,
    /// For `cfg.layers[i]`: (index into `sources`, position among that
    /// file's layers).
    pub layer_origin: Vec<(usize, usize)>,
}

/// An included file: only `[[layer]]` entries.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayerFile {
    #[serde(default, rename = "layer")]
    layers: Vec<Layer>,
}

/// Read and parse the config at `path` (named `name` in messages) and every
/// file its `include` names.
pub fn load(path: &Path) -> Result<Loaded, String> {
    let name = path.display().to_string();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut cfg: Config = toml::from_str(&text).map_err(|e| format!("{name}: {e}"))?;
    let mut layer_origin: Vec<(usize, usize)> = (0..cfg.layers.len()).map(|k| (0, k)).collect();
    let mut sources = vec![Source { name, text }];
    let dir = path.parent().unwrap_or(Path::new(""));
    for inc in cfg.include.clone() {
        for file in include_files(dir, &inc, &sources[0].name)? {
            let fname = file.display().to_string();
            let text =
                std::fs::read_to_string(&file).map_err(|e| format!("cannot read {fname}: {e}"))?;
            let layers = parse_included(&fname, &text)?;
            let s = sources.len();
            layer_origin.extend((0..layers.len()).map(|k| (s, k)));
            cfg.layers.extend(layers);
            sources.push(Source { name: fname, text });
        }
    }
    let loaded = Loaded {
        cfg,
        sources,
        layer_origin,
    };
    duplicates(&loaded)?;
    Ok(loaded)
}

/// The files one `include` entry names: a directory's `*.toml` files sorted
/// by name, or the file itself.
fn include_files(dir: &Path, inc: &str, cfg_name: &str) -> Result<Vec<PathBuf>, String> {
    let p = dir.join(inc);
    if p.is_dir() {
        let rd = std::fs::read_dir(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
        let mut files = Vec::new();
        for e in rd {
            let e = e.map_err(|e| format!("cannot read {}: {e}", p.display()))?;
            let f = e.path();
            if f.extension().is_some_and(|x| x == "toml") && f.is_file() {
                files.push(f);
            }
        }
        files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        Ok(files)
    } else if p.is_file() {
        Ok(vec![p])
    } else {
        Err(format!(
            "{cfg_name}: include `{inc}`: {} is not a file or directory",
            p.display()
        ))
    }
}

/// The layers of an included file; any top-level key but `layer` is an error.
fn parse_included(fname: &str, text: &str) -> Result<Vec<Layer>, String> {
    let table: toml::Table = toml::from_str(text).map_err(|e| format!("{fname}: {e}"))?;
    if let Some(k) = table.keys().find(|k| *k != "layer") {
        return Err(format!(
            "{fname}: top-level key `{k}` is not allowed in an included file; it may hold only `[[layer]]` entries"
        ));
    }
    let f: LayerFile = toml::from_str(text).map_err(|e| format!("{fname}: {e}"))?;
    Ok(f.layers)
}

/// Refuse a layer name defined twice where an included file is involved.
fn duplicates(l: &Loaded) -> Result<(), String> {
    let lines: Vec<Lines> = l.sources.iter().map(|s| Lines::new(&s.text)).collect();
    let at = |i: usize| {
        let (s, k) = l.layer_origin[i];
        let line = lines[s].key_line_of(lines[s].nth("layer", k), "name");
        format!("{}:{line}", l.sources[s].name)
    };
    let layers = &l.cfg.layers;
    let mut errors = Vec::new();
    for (i, layer) in layers.iter().enumerate() {
        let Some(j) = layers[..i].iter().position(|p| p.name == layer.name) else {
            continue;
        };
        if l.layer_origin[i].0 == 0 && l.layer_origin[j].0 == 0 {
            continue;
        }
        errors.push(format!(
            "{}: layer `{}` is defined twice: also at {}",
            at(i),
            layer.name,
            at(j)
        ));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}
