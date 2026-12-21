use super::{art::Asset, config::Settings, layout::*};
use anyhow::{Result, ensure};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
type Index = BTreeMap<String, String>;
fn key(t: &str) -> String {
    t.to_lowercase().replace('’', "'")
}
fn gather(p: &Path, base: &Path, index: &mut Index) -> Result<()> {
    if !p.is_dir() {
        return Ok(());
    }
    for e in fs::read_dir(p)? {
        let e = e?;
        let path = e.path();
        if e.file_type()?.is_symlink() {
            continue;
        }
        if path.is_dir() {
            gather(&path, base, index)?
        } else if path.extension().is_some_and(|x| x == "md") {
            let k = key(&path.file_stem().unwrap().to_string_lossy());
            let v = path
                .strip_prefix(base)?
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/");
            index.entry(k).and_modify(|v| v.clear()).or_insert(v);
        }
    }
    Ok(())
}
fn link(path: &str, label: &str) -> String {
    format!("[[{path}|{label}]]")
}
fn write(out: &Path, path: &str, body: &str) -> Result<()> {
    let file = out.join(format!("{path}.md"));
    fs::create_dir_all(file.parent().unwrap())?;
    crate::progress::write(file, compact_headings(body))?;
    Ok(())
}
fn compact_headings(body: &str) -> String {
    let mut result = String::with_capacity(body.len());
    let mut previous_heading = false;
    let mut blanks = 0;
    for line in body.lines() {
        if line.trim().is_empty() {
            blanks += 1;
            continue;
        }
        let heading = line.starts_with('#') && line.trim_start_matches('#').starts_with(' ');
        if !heading && !previous_heading && blanks > 0 {
            result.push('\n');
        }
        blanks = 0;
        result.push_str(line);
        result.push('\n');
        previous_heading = heading;
    }
    result
}

fn note_aliases(n: &Note, s: &Settings) -> Vec<String> {
    let filename = n.path.rsplit('/').next().unwrap();
    let mut candidates = vec![n.name.as_str()];
    if n.kind == "character" {
        if let Some((short, _)) = n.name.split_once(" the ") {
            candidates.push(short);
        }
        if let Some(short) = s.aliases.get(&n.name) {
            candidates.push(short);
        }
    }
    let mut seen = BTreeSet::from([key(filename)]);
    candidates
        .into_iter()
        .map(str::trim)
        .filter(|v| !v.is_empty() && seen.insert(key(v)))
        .map(str::to_owned)
        .collect()
}
fn meta(n: &Note, title: &str, s: &Settings) -> String {
    let module = if s.collection && title == s.title {
        String::new()
    } else {
        format!("module: {title:?}\n")
    };
    let mut a = format!(
        "---\ntype: {}\nsystem: Cosmere RPG\n{module}sourcebook: {:?}\npage_start: {}\npage_end: {}\ntags: [cosmere, {}, {}]\n",
        n.kind,
        s.title,
        n.start.saturating_sub(s.offset),
        n.end.saturating_sub(s.offset),
        safe(title).to_lowercase().replace(' ', "-"),
        n.kind
    );
    let aliases = note_aliases(n, s);
    if !aliases.is_empty() {
        a += &format!("aliases: {aliases:?}\n");
    }
    if n.item.is_some() {
        a += "statblock: inline\n";
    }
    if let Some(era) = s.heading_eras.get(&n.name) {
        a += &format!("era: {era}\n");
    }
    if n.ch > 0 && n.kind != "appendix" && n.kind != "item" {
        a += &format!("chapter: {}\n", n.ch)
    }
    if n.num > 0 {
        a += &format!("scene: {}\n", n.num)
    }
    a += "---\n";
    if n.path.rsplit('/').next().is_none_or(|file| {
        let title = file
            .split_once(" - ")
            .filter(|(number, _)| number.parse::<u32>().is_ok())
            .map_or(file, |(_, title)| title);
        key(title) != key(&n.name)
    }) {
        a += &format!("# {}\n\n", n.name);
    }
    a
}

#[test]
fn aliases_exclude_the_filename_and_repeated_short_names() {
    let mut settings = Settings::default();
    let mut note = Note::new(
        "Ylt the Truthwatcher",
        "character",
        "Demo/Characters/Ylt the Truthwatcher".into(),
        0,
        0,
        1,
    );
    settings.aliases.insert(note.name.clone(), "Ylt".into());
    assert_eq!(note_aliases(&note, &settings), ["Ylt"]);
    note.name = "Ylt".into();
    note.path = "Demo/Characters/Ylt".into();
    assert!(!meta(&note, "Demo", &settings).contains("aliases:"));
}

#[test]
fn headings_touch_content_but_paragraphs_remain_separate() {
    assert_eq!(
        compact_headings("# Title\n\nFirst\n\nSecond\n\n## Next\n\nThird\n"),
        "# Title\nFirst\n\nSecond\n## Next\nThird\n"
    );
}
pub fn render(
    out: &Path,
    notes: &mut [Note],
    art: &[Asset],
    s: &Settings,
    sel: &[bool],
    warn: &mut Vec<String>,
) -> Result<()> {
    let vault = s
        .obsidian
        .vault_root
        .as_deref()
        .unwrap_or(&crate::sources::Sources::defaults().vault_root)
        .canonicalize()?;
    let source_path = s.obsidian.pdf_dir().join(format!("{}.pdf", s.title));
    let source_pdf = vault
        .join(&source_path)
        .is_file()
        .then(|| source_path.to_string_lossy().replace('\\', "/"));
    let dir = out.canonicalize()?;
    let prefix = dir
        .strip_prefix(&vault)?
        .to_string_lossy()
        .replace('\\', "/");
    let prefix = if prefix.is_empty() {
        prefix
    } else {
        prefix + "/"
    };
    let mut stats = Index::new();
    let mut ext = Index::new();
    let mut items = Index::new();
    for (k, p) in &s.references {
        if p.exists() {
            let p = p.canonicalize()?;
            gather(
                &p,
                &vault,
                match k.as_str() {
                    "adversaries" => &mut stats,
                    "items" => &mut items,
                    _ => &mut ext,
                },
            )?
        }
    }
    for m in [&mut stats, &mut ext, &mut items] {
        m.retain(|k, v| {
            if v.is_empty() {
                warn.push(format!("Ambiguous external name {k}"))
            }
            !v.is_empty()
        })
    }
    ext.extend(items.clone());
    let root = module_dir(&notes[0].name, s);
    let galleries: Vec<_> = ["Maps", "Handouts", "Illustrations"]
        .into_iter()
        .filter(|kind| art.iter().any(|asset| asset.kind == *kind))
        .collect();
    let mut targets = ext;
    let mut terms = Index::new();
    if let Ok(books) = fs::read_dir(vault.join(s.obsidian.pdf_dir())) {
        for entry in books.flatten() {
            let file = entry.path();
            if file
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
            {
                terms.insert(
                    key(&file.file_stem().unwrap().to_string_lossy()),
                    s.obsidian
                        .pdf_dir()
                        .join(entry.file_name())
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    terms.insert(key(&notes[0].name), prefix.clone() + &notes[0].path);
    if s.collection {
        terms.insert(key(&s.title), format!("{prefix}{0}/{0}", safe(&s.title)));
    }
    let mut local = BTreeMap::<String, Vec<(usize, String)>>::new();
    let mut paths = BTreeSet::new();
    let mut scenes = vec![];
    let mut shared = BTreeSet::new();
    for (i, n) in notes.iter_mut().enumerate() {
        ensure!(paths.insert(key(&n.path)), "Duplicate note path {}", n.path);
        if n.kind == "scene" {
            scenes.push(i)
        }
        let mut dest = prefix.clone() + &n.path;
        if n.kind == "item"
            && let Some(path) = items.get(&key(&n.name))
        {
            dest = path.clone();
            shared.insert(i);
        }
        if matches!(n.kind, "character" | "item") {
            targets.insert(key(&n.name), dest.clone());
            if n.kind == "item" {
                items.insert(key(&n.name), dest.clone());
            }
        }
        local
            .entry(key(&n.name))
            .or_default()
            .push((i, dest.clone()));
        if n.kind == "chapter" {
            local
                .entry(format!("chapter {}", n.ch))
                .or_default()
                .push((i, dest.clone()))
        }
        for h in &n.heads {
            local
                .entry(key(h))
                .or_default()
                .push((i, format!("{dest}#{h}")))
        }
        for (original, heading, _) in &n.heading_aliases {
            local
                .entry(key(original))
                .or_default()
                .push((i, format!("{dest}#{heading}")));
        }
    }
    let mut actors = stats.clone();
    if let Some(book) = terms
        .get("stormlight handbook")
        .filter(|_| s.setting.is_empty() || s.setting == "Stormlight")
    {
        actors
            .entry("horse".into())
            .or_insert_with(|| format!("{book}#page=374"));
    }
    for (name, path) in &stats {
        actors
            .entry(format!("{name}s"))
            .or_insert_with(|| path.clone());
    }
    for (a, b) in &s.aliases {
        if let Some(v) = targets
            .get(&key(a))
            .filter(|v| v.contains("/Characters/"))
            .cloned()
        {
            targets.insert(key(b), v);
        }
    }
    for (a, b) in &s.aliases {
        let (a, b) = (key(a), key(b));
        if let Some(path) = stats.get(&b) {
            actors.insert(a.clone(), path.clone());
        }
        if let Some(path) = targets.get(&b).cloned() {
            targets.insert(a.clone(), path);
        }
        if let Some(path) = targets.get(&a).cloned() {
            targets.insert(b, path);
        }
    }
    for (i, n) in notes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.kind == "character")
    {
        let short = key(n.name.split(" the ").next().unwrap());
        targets.insert(short.clone(), prefix.clone() + &notes[i].path);
        if let Some(path) = stats.get(&short) {
            actors.insert(key(&n.name), path.clone());
        }
    }
    let mut keys: Vec<_> = targets
        .keys()
        .chain(s.rules.keys())
        .chain(s.conflicts.keys())
        .chain(local.keys())
        .chain(terms.keys())
        .chain(actors.keys())
        .filter(|k| k.len() > 2)
        .map(|k| {
            let escaped = regex::escape(k).replace("'", "['’]");
            if k.ends_with(['!', '?', ')']) {
                escaped
            } else {
                format!(r"{escaped}\b")
            }
        })
        .collect();
    keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
    keys.dedup();
    let re = Regex::new(&format!(
        r"(?i)\b(?:map\s+\d+(?:\.\d+)?\b|{})",
        keys.join("|")
    ))?;
    let navlink = |i: usize| link(&(prefix.clone() + &notes[i].path), &notes[i].name);
    let mut backlinks = BTreeMap::<String, BTreeSet<String>>::new();
    let chapter_ref = Regex::new(r"(?i)^.{0,28}?chapter (\d+)\b")?;
    let special_item = Regex::new(r"\*\*\*([^*\n]+)\*\*\*")?;
    // Scan independent bodies concurrently, then resolve references and
    // accumulate backlinks and diagnostics in the original note order.
    let bodies: Vec<_> = notes
        .iter()
        .map(|n| {
            n.body
                .replace(
                    "**Skybreaker**, **Fourth Ideal**",
                    "**Skybreaker, Fourth Ideal**",
                )
                .replace("*** ***", " ")
                .replace("** **", " ")
                .replace("* *", " ")
        })
        .collect();
    let scan = |body: &String| {
        body.lines()
            .map(|line| re.find_iter(line).map(|m| m.range()).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    };
    #[cfg(feature = "rayon")]
    let matches = {
        use rayon::prelude::*;
        bodies.par_iter().map(scan).collect::<Vec<_>>()
    };
    #[cfg(not(feature = "rayon"))]
    let matches: Vec<_> = bodies.iter().map(scan).collect();
    let mut rendered = vec![String::new(); notes.len()];
    for (i, n) in crate::progress::track("Rendering Module notes", notes.iter().enumerate()) {
        let mut adversaries = BTreeMap::new();
        let mut chars = BTreeMap::new();
        let mut text = String::new();
        let mut fenced = false;
        let mut pronunciation = false;
        let mut sections = Vec::<(usize, &str)>::new();
        for (line, hits) in bodies[i].lines().zip(&matches[i]) {
            if line.starts_with("```") {
                fenced = !fenced;
            }
            if !fenced {
                let title = line.trim_start_matches('#');
                let level = line.len() - title.len();
                if level > 0
                    && let Some(title) = title.strip_prefix(' ')
                {
                    sections.retain(|(depth, _)| *depth < level);
                    sections.push((level, title));
                }
            }
            if fenced
                || line.starts_with("```")
                || line.starts_with('#')
                || line.starts_with("> [!")
                || line.starts_with("- Event: ")
                || line.starts_with("![[")
            {
                text += line;
                text.push('\n');
                continue;
            }
            let table = line.starts_with('|');
            if !table || line.starts_with("| Name |") {
                pronunciation = line.starts_with("| Name | Pronunciation |");
            }
            let line_start = text.len();
            let mut last = 0;
            for m in hits {
                if pronunciation && line[..m.start].matches('|').count() == 2 {
                    continue;
                }
                // A bracketed alternative in read-aloud text is a placeholder, not a reference.
                if line[..m.start].rfind("*[").is_some_and(|start| {
                    !line[start..m.start].contains("]*") && line[m.end..].contains("]*")
                }) {
                    continue;
                }
                let label = &line[m.clone()];
                let k = key(label);
                if k.starts_with("chapter ") {
                    let tail = line[m.end..].trim_start();
                    if let Some(book) = tail
                        .strip_prefix("of ")
                        .or_else(|| tail.strip_prefix("in "))
                    {
                        let book = key(book.trim_start_matches("the ").trim_start_matches('*'));
                        if terms
                            .keys()
                            .any(|title| title != &key(&s.title) && book.starts_with(title))
                        {
                            continue;
                        }
                    }
                }
                let emphasis = line[..m.start]
                    .chars()
                    .rev()
                    .take_while(|c| *c == '*')
                    .count();
                let path = if let Some(c) = MAP.captures(label) {
                    let v = art
                        .iter()
                        .filter(|a| a.id == c[1])
                        .min_by_key(|a| a.who.len())
                        .map(|a| prefix.clone() + &a.path);
                    if v.is_none() && sel[i] {
                        warn.push(format!("{} missing {label}", n.name))
                    }
                    v
                } else {
                    let quoted = line[..m.start].ends_with(['“', '"'])
                        && line[m.end..].starts_with(['”', '"']);
                    let is_ref = quoted
                        || table
                            && &line[..m.start] == "| "
                            && line[m.end..].starts_with(" | ")
                            && n.heads.iter().any(|heading| key(heading) == k)
                        || emphasis == 1 && line[m.end..].starts_with('*')
                        || k.starts_with("chapter ")
                        || n.kind == "appendix"
                        || line[..m.start].to_lowercase().ends_with("see ");
                    let mut path = targets.get(&k).cloned();
                    if (line[m.end..].to_ascii_lowercase().starts_with("” handout")
                        || line[..m.start].to_ascii_lowercase().ends_with("handout “"))
                        && let Some(options) = local.get(&k)
                        && let Some((_, dest)) =
                            options.iter().find(|(j, _)| notes[*j].kind == "handout")
                    {
                        path = Some(dest.clone());
                    }
                    if emphasis == 1
                        && let Some(term) = terms.get(&k)
                    {
                        path = Some(term.clone());
                    }
                    if emphasis == 3
                        && let Some(item) = items.get(&k)
                    {
                        path = Some(item.clone());
                    }
                    if n.kind == "appendix"
                        && path.is_none()
                        && !actors.contains_key(&k)
                        && !line[..m.start].ends_with(['“', '"'])
                    {
                        continue;
                    }
                    if is_ref
                        && path.is_none()
                        && let Some(options) = local.get(&k)
                    {
                        let tail = &line[m.end..];
                        if tail.starts_with("” section at the start of each chapter") {
                            continue;
                        }
                        let appendix = tail
                            .trim_start_matches(['”', '"', '*', ',', ' '])
                            .strip_prefix("in appendix ")
                            .and_then(|tail| tail.chars().next())
                            .and_then(|letter| {
                                s.appendix_titles
                                    .get(&letter.to_ascii_uppercase().to_string())
                            });
                        let chapter = chapter_ref
                            .captures(tail)
                            .and_then(|c| c[1].parse::<u32>().ok());
                        let same: Vec<_> = options
                            .iter()
                            .filter(|(j, _)| {
                                chapter.map_or(notes[*j].ch == n.ch, |v| notes[*j].ch == v)
                            })
                            .collect();
                        let contextual = sections.iter().rev().find_map(|(_, section)| {
                            let mut aliases =
                                n.heading_aliases.iter().filter(|(original, _, context)| {
                                    key(original) == k && context == section
                                });
                            let (_, heading, _) = aliases.next()?;
                            aliases
                                .next()
                                .is_none()
                                .then(|| format!("{prefix}{}#{heading}", n.path))
                        });
                        if contextual.is_some() {
                            path = contextual;
                        } else if let Some(title) = appendix
                            && let Some((_, dest)) = options.iter().find(|(j, _)| {
                                let mut j = *j;
                                while j > 0 && notes[j].kind != "appendix" {
                                    j = notes[j].parent;
                                }
                                j > 0 && notes[j].name == *title
                            })
                        {
                            path = Some(dest.clone());
                        } else if options
                            .iter()
                            .filter(|(j, _)| notes[*j].kind == "scene")
                            .count()
                            == 1
                        {
                            path = options
                                .iter()
                                .find(|(j, _)| notes[*j].kind == "scene")
                                .map(|v| v.1.clone())
                        } else if let Some((_, dest)) = options.iter().find(|(j, _)| *j == i) {
                            path = Some(dest.clone())
                        } else if options.len() == 1 {
                            path = Some(options[0].1.clone())
                        } else if same.len() == 1 {
                            path = Some(same[0].1.clone())
                        } else if path.is_none() {
                            warn.push(format!("{} ambiguous {label}", n.name))
                        }
                    }
                    let tail = line[m.end..].trim_start();
                    let stat_reference = emphasis == 2
                        || tail.starts_with("stat block")
                        || tail.starts_with("statblock");
                    if let Some(stat) = actors
                        .get(&k)
                        .filter(|_| stat_reference || n.kind == "appendix")
                    {
                        let display = if stat.contains(".pdf#page=") {
                            label
                        } else {
                            stat.rsplit('/').next().unwrap()
                        };
                        adversaries.insert(stat.clone(), display.to_owned());
                        path = Some(stat.clone())
                    }
                    // A character's "Goal:" field describes their motivation.
                    // It isn't a reference to the Handbook advancement rule.
                    let field_label = tail.starts_with(':') && emphasis > 0;
                    if path.is_none()
                        && let Some(options) = s.conflicts.get(k.strip_prefix("the ").unwrap_or(&k))
                        && let Some(order) = tail.strip_prefix("of the ")
                    {
                        let order = key(order
                            .split(|c: char| !c.is_alphabetic())
                            .next()
                            .unwrap_or(""));
                        let mut qualified = options.iter().filter(|v| {
                            v.rsplit_once('#').is_some_and(|(_, heading)| {
                                let suffix = key(heading
                                    .split(" (")
                                    .nth(1)
                                    .unwrap_or("")
                                    .trim_end_matches(')'));
                                !suffix.is_empty()
                                    && (order == suffix || order == format!("{suffix}s"))
                            })
                        });
                        path = qualified
                            .next()
                            .filter(|_| qualified.next().is_none())
                            .cloned();
                    }
                    // Skip partial matches inside longer quoted or bold labels.
                    let partial = (emphasis > 0
                        && !tail.starts_with('*')
                        && line[m.end..].starts_with(' '))
                        || (line[..m.start].ends_with(['“', '"']) && !tail.starts_with(['”', '"']));
                    if path.is_none()
                        && !partial
                        && !field_label
                        && (emphasis > 0
                            || is_ref
                            || tail.starts_with("test")
                            || tail.starts_with("action"))
                    {
                        path = s.rules.get(&k).cloned();
                        if let Some(options) = s.conflicts.get(&k) {
                            warn.push(format!(
                                "PDF {}: ambiguous Handbook reference {label}: {}",
                                n.start,
                                options.join(", ")
                            ));
                        }
                    }
                    path
                };
                if let Some(path) = path.filter(|v| v != &(prefix.clone() + &n.path)) {
                    if path.contains("/Characters/") {
                        chars.insert(path.clone(), path.rsplit('/').next().unwrap().to_owned());
                    }
                    if n.kind == "scene" {
                        backlinks
                            .entry(path.clone())
                            .or_default()
                            .insert(navlink(i));
                    }
                    text += &line[last..m.start];
                    let l = link(&path, label);
                    text += &if table { l.replace('|', "\\|") } else { l };
                    last = m.end;
                }
            }
            text += &line[last..];
            if line.contains("***")
                && let Some(book) = terms.get(&key(&s.handbook_title))
            {
                let rendered = special_item
                    .replace_all(&text[line_start..], |c: &regex::Captures| {
                        let label = &c[1];
                        if label.contains("[[") {
                            return c[0].to_owned();
                        }
                        if let Some((base, _)) = label.split_once(" (")
                            && let Some(dest) = s
                                .rules
                                .get(&key(base))
                                .filter(|d| d.contains("/Equipment/"))
                        {
                            let sep = if table { "\\|" } else { "|" };
                            format!("***[[{dest}{sep}{label}]]***")
                        } else if let Some(page) = s.handbook_items.get(&key(label)) {
                            let sep = if table { "\\|" } else { "|" };
                            format!("***[[{book}#page={page}{sep}{label}]]***")
                        } else {
                            c[0].to_owned()
                        }
                    })
                    .into_owned();
                text.truncate(line_start);
                text += &rendered;
            }
            text.push('\n');
        }
        let mut content = meta(n, &notes[0].name, s);
        if let Some(item) = &n.item {
            content += &format!("```statblock\n{}```\n\n", item.yaml(&n.name)?);
        }
        let mut nav = String::new();
        if let Some(j) = scenes.iter().position(|v| *v == i) {
            let mut parts = vec![];
            if j > 0 {
                parts.push(format!("← {}", navlink(scenes[j - 1])))
            }
            parts.push(navlink(n.parent));
            if j + 1 < scenes.len() {
                parts.push(format!("{} →", navlink(scenes[j + 1])))
            }
            nav = parts.join(" · ");
            content += &format!("{nav}\n\n");
        }
        let maps: BTreeSet<_> = art
            .iter()
            .filter(|a| a.kind == "Maps" && n.maps.contains(&a.id))
            .map(|a| &a.path)
            .collect();
        let resources =
            !maps.is_empty() || n.kind == "scene" && (!adversaries.is_empty() || !chars.is_empty());
        if resources {
            content += "[[#Resources|Jump to Resources]]\n\n"
        }
        if n.kind == "scene"
            && n.heads.len() >= s.obsidian.scene_contents_threshold
            && !n.heads.is_empty()
        {
            content += "## Contents\n\n";
            for h in &n.heads {
                content += &format!("- [[#{h}]]\n")
            }
            content.push('\n');
        }
        for pic in &n.pics {
            content += &format!("![[{prefix}{pic}]]\n\n")
        }
        if !text.trim().is_empty() {
            content += text.trim();
            content += "\n\n";
        }
        if !n.related_modules.is_empty() {
            content += if n.name == s.title {
                "## Adventures\n\n"
            } else {
                "## Sourcebook\n\n"
            };
            for title in &n.related_modules {
                let dir = module_dir(title, s);
                content += &format!("- [[{prefix}{dir}/{}|{title}]]\n", safe(title))
            }
            content.push('\n');
        }
        if n.kind == "appendix" && n.name == "Adversaries" {
            content += "## Statblocks\n\n";
            for h in &n.heads {
                if !n
                    .body
                    .lines()
                    .any(|line| line.strip_prefix("## ") == Some(h.as_str()))
                {
                    continue;
                }
                if let Some(names) = s.adversary_groups.get(h) {
                    for name in names {
                        if let Some(stat) = actors.get(&key(name)) {
                            content += &format!("- {}\n", link(stat, name));
                        } else {
                            warn.push(format!("PDF {} missing statblock {name}", n.start));
                        }
                    }
                } else if let Some(stat) = actors.get(&key(h)) {
                    content += &format!("- {}\n", link(stat, h))
                } else {
                    warn.push(format!("PDF {} missing statblock {h}", n.start));
                    content += &format!("- {h}\n")
                }
            }
        }
        if n.kind == "character"
            && let Some(stat) = actors.get(&key(&n.name))
        {
            content += &format!("## Statistics\n\n![[{stat}]]\n\n")
        }
        if i != 0
            && (matches!(n.kind, "introduction" | "chapter" | "section" | "scene")
                || n.kind == "appendix" && notes.iter().any(|c| c.parent == i && c.kind == "item"))
        {
            // Minor characters are already present in the introductory table.
            for child in notes.iter().filter(|c| c.parent == i) {
                if n.kind == "introduction" && child.kind == "character" {
                    continue;
                }
                let path = if child.kind == "item" {
                    items[&key(&child.name)].clone()
                } else {
                    format!("{prefix}{}", child.path)
                };
                content += &format!("## {}\n![[{path}]]\n\n", child.name);
            }
        } else if i == 0 || notes.iter().any(|child| child.parent == i) {
            content += "## Index\n\n";
            for (j, child) in notes.iter().enumerate().skip(1) {
                if i != 0 && child.parent != i {
                    continue;
                }
                if i == 0 && child.parent != 0 {
                    content += "  "
                }
                if shared.contains(&j) {
                    content += &format!("- {}\n", link(&items[&key(&child.name)], &child.name));
                    if i != 0 {
                        content += &format!("\n{}\n\n", child.body.trim())
                    }
                } else {
                    content += &format!("- {}\n", navlink(j))
                }
            }
            if i == 0 && !galleries.is_empty() {
                content += "\n## Galleries\n\n";
                for k in &galleries {
                    content += &format!("- [[{prefix}{root}/Assets/{k}/{k}|{k}]]\n")
                }
            }
        }
        if resources {
            content += "## Resources\n\n";
            if !maps.is_empty() {
                content += "### Maps\n\n";
                for path in maps {
                    content += &format!("![[{prefix}{path}]]\n\n");
                    if let Some(pdf) = &source_pdf
                        && let Some(asset) = art
                            .iter()
                            .find(|asset| &asset.path == path && asset.kind == "Maps")
                    {
                        let pages = asset
                            .pages
                            .iter()
                            .map(|p| format!("[[{pdf}#page={p}|{}]]", p.saturating_sub(s.offset)))
                            .collect::<Vec<_>>()
                            .join(", ");
                        content += &format!("Source map page {pages}\n\n");
                    }
                }
            }
            if n.kind == "scene" {
                for (title, group) in [("Adversaries", adversaries), ("Characters", chars)] {
                    if !group.is_empty() {
                        content += &format!("### {title}\n\n")
                    }
                    for (path, label) in group {
                        content += &format!("- {}\n", link(&path, &label));
                        if title == "Adversaries" && s.obsidian.embed_statblocks {
                            content += &format!("\n> [!example]- {label}\n> ![[{path}]]\n\n")
                        }
                    }
                }
            }
        }
        if !nav.is_empty() {
            content += &format!("\n---\n\n{nav}\n")
        }
        rendered[i] = content;
    }
    for (i, n) in crate::progress::track("Writing Module notes", notes.iter().enumerate()) {
        if !sel[i] || shared.contains(&i) {
            continue;
        }
        if n.kind == "character"
            && let Some(back) = backlinks.get(&(prefix.clone() + &n.path))
        {
            rendered[i] += "## Scenes\n\n";
            for l in back {
                rendered[i] += &format!("- {l}\n")
            }
        }
        write(out, &n.path, &rendered[i])?;
    }
    if sel.iter().all(|v| *v) {
        for k in galleries {
            let mut gallery = String::from("---\ntype: gallery\n---\n");
            for a in art.iter().filter(|a| a.kind == k) {
                gallery += &format!(
                    "\n## {}\n\n![[{prefix}{}|500]]\n\nSource pages {}\n\n",
                    a.who,
                    a.path,
                    a.pages
                        .iter()
                        .map(|p| {
                            let printed = p.saturating_sub(s.offset).to_string();
                            source_pdf.as_ref().map_or(printed.clone(), |path| {
                                format!("[[{path}#page={p}|{printed}]]")
                            })
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                for (i, _) in notes.iter().enumerate().filter(|(_, n)| {
                    !a.id.is_empty() && n.maps.contains(&a.id) || n.pics.contains(&a.path)
                }) {
                    gallery += &format!("- {}\n", navlink(i))
                }
            }
            write(out, &format!("{root}/Assets/{k}/{k}"), &gallery)?;
        }
    }
    Ok(())
}
