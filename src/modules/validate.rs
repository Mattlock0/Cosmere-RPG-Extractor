use anyhow::Result;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
pub fn validate(root: &Path, vault: &Path) -> Result<Vec<String>> {
    let mut files = vec![];
    let mut dirs = vec![root.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for entry in fs::read_dir(d)? {
            let e = entry?;
            if e.file_type()?.is_symlink() {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                dirs.push(p)
            } else if p.extension().is_some_and(|v| v == "md") {
                files.push(p)
            }
        }
    }
    let mut errors = vec![];
    let re = regex::Regex::new(r"\[\[([^\]]+)\]\]")?;
    let mut seen = BTreeSet::new();
    let mut resolved = BTreeMap::new();
    let mut headings = BTreeMap::new();
    for file in crate::progress::track("Validating Markdown files", files) {
        let body = fs::read_to_string(&file)?;
        let mut images = BTreeSet::new();
        for c in re.captures_iter(&body) {
            let t = c[1].split('|').next().unwrap().trim_end_matches('\\');
            let (name, h) = t.split_once('#').unwrap_or((t, ""));
            let image = name.ends_with(".png") || name.ends_with(".jpg");
            if image
                && body.contains("type: scene\n")
                && body[..c.get(0).unwrap().start()].ends_with('!')
                && !images.insert(name.to_owned())
            {
                errors.push(format!("{} duplicate image {name}", file.display()))
            }
            if name.split(['/', '\\']).any(|part| part == "..") || Path::new(name).is_absolute() {
                errors.push(format!("{} invalid target {name}", file.display()));
                continue;
            }
            let local = root.parent().unwrap_or(root);
            let mut path = file.clone();
            if !name.is_empty() {
                let dest = if image || name.ends_with(".pdf") {
                    name.into()
                } else {
                    format!("{name}.md")
                };
                let Some(p) = resolved.entry(dest.clone()).or_insert_with(|| {
                    [vault, local, root, Path::new(".")]
                        .iter()
                        .map(|v| v.join(&dest))
                        .find(|p| p.is_file())
                }) else {
                    errors.push(format!("{} unresolved {t}", file.display()));
                    continue;
                };
                path = p.clone();
            }
            if !h.is_empty()
                && !(name.ends_with(".pdf") && h.starts_with("page="))
                && seen.insert((path.clone(), h.to_owned()))
            {
                let titles = match headings.entry(path.clone()) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => entry.insert(
                        fs::read_to_string(&path)?
                            .lines()
                            .filter(|line| line.starts_with('#'))
                            .map(|line| line.trim_start_matches('#').trim().to_owned())
                            .collect::<BTreeSet<_>>(),
                    ),
                };
                if !titles.contains(h) {
                    errors.push(format!("{} missing heading {h}", path.display()))
                }
            }
        }
    }
    Ok(errors)
}
