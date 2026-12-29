//! `[files]`: every file git tracks stands in a crate, or in a directory the
//! config names. What a moved crate leaves behind (a source file with no
//! manifest, a folder of data that nobody reads any more) is in neither.

use crate::config::Files;
use crate::dirs::DirPattern;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One entry of `places`: a directory pattern, and whether it holds the
/// files of the directories below too (`/**`).
struct Place {
    text: String,
    dir: DirPattern,
    below: bool,
}

fn places(files: &Files) -> Result<Vec<Place>, String> {
    files
        .places
        .iter()
        .map(|text| {
            let (dir, below) = match text.strip_suffix("/**") {
                Some(d) => (d, true),
                None => (text.as_str(), false),
            };
            let bad = |e: String| format!("[files] places `{text}`: {e}");
            if dir.is_empty() || below && dir == "." {
                return Err(bad("the whole root is no place".into()));
            }
            let dir = DirPattern::new(dir).map_err(bad)?;
            if dir.captures().next().is_some() {
                return Err(bad("a capture binds nothing here; write `*`".into()));
            }
            Ok(Place {
                text: text.clone(),
                dir,
                below,
            })
        })
        .collect()
}

/// Config errors of the table.
pub fn validate(files: &Files, cfg_name: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out: Vec<String> = files
        .places
        .iter()
        .filter(|p| !seen.insert(*p))
        .map(|p| format!("{cfg_name}: [files] places lists `{p}` twice"))
        .collect();
    out.extend(places(files).err().map(|e| format!("{cfg_name}: {e}")));
    out
}

/// The files git tracks under `root`, relative to it, that the work tree
/// still has; None where git tracks none (an unpacked archive, a copy).
pub fn tracked(root: &Path) -> Option<Vec<String>> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--", "."])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let files: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|f| !f.is_empty() && root.join(f).symlink_metadata().is_ok())
        .map(str::to_string)
        .collect();
    (!files.is_empty()).then_some(files)
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// The findings, (kind, message): a directory with files that have no place,
/// and a place that holds no file. `crates` are the crates' directories.
pub fn check(
    table: &Files,
    crates: &BTreeSet<String>,
    files: &[String],
) -> Result<Vec<(&'static str, String)>, String> {
    let places = places(table)?;
    let mut used = vec![false; places.len()];
    let mut dirs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for f in files {
        dirs.entry(parent(f)).or_default().push(f);
    }
    let mut out = Vec::new();
    for (dir, files) in &dirs {
        // A crate at the root holds no other directory's files: it would hold all.
        let mut up = *dir;
        let mut in_crate = crates.contains(up);
        while !in_crate && !up.is_empty() {
            up = parent(up);
            in_crate = !up.is_empty() && crates.contains(up);
        }
        if in_crate {
            continue;
        }
        let mut held = false;
        for (p, used) in places.iter().zip(&mut used) {
            let here = if p.below {
                p.dir.contains(dir)
            } else {
                p.dir.matches(dir)
            };
            if here.is_some() {
                *used = true;
                held = true;
            }
        }
        if !held {
            let more = match files.len() {
                1 => String::new(),
                n => format!(" and {} more here", n - 1),
            };
            out.push((
                "place",
                format!(
                    "{}{more}: in no crate of the workspace and in no directory of `[files]` places; move it to where it belongs, or name its directory there",
                    files[0]
                ),
            ));
        }
    }
    for (p, _) in places.iter().zip(&used).filter(|(_, used)| !**used) {
        out.push((
            "place-entry",
            format!(
                "[files] places `{}` holds no file outside the crates; drop the entry",
                p.text
            ),
        ));
    }
    Ok(out)
}
