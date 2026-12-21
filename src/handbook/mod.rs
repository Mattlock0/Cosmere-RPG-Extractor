mod diagram;
mod equipment;
mod glossary;
mod grouping;
mod lookup;
mod parse;
mod reading;
use crate::modules::{
    art,
    config::Settings,
    layout::{Note, safe},
    validate::validate,
};
use anyhow::{Result, ensure};
use hayro_syntax::Pdf;
pub use lookup::Lookup;
use lookup::{Properties, key};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default)]
struct Entry {
    subentries: Vec<String>,
    basic: bool,
    description_pages: BTreeMap<String, u32>,
    description_page: Option<u32>,
    overview: Vec<(String, String)>,
    edges: BTreeSet<(String, String)>,
    branches: BTreeSet<String>,
    title: String,
    kind: &'static str,
    ch: usize,
    start: u32,
    end: u32,
    path: String,
    body: String,
    requirement: String,
    activation: String,
    nodes: Vec<String>,
    items: Vec<Entry>,
}
impl Entry {
    fn new(title: &str, kind: &'static str, ch: usize, p: u32, path: &str) -> Self {
        Self {
            title: title.trim().into(),
            kind,
            ch,
            start: p,
            end: p,
            path: path.into(),
            ..Default::default()
        }
    }
    fn step(&self) -> Option<u32> {
        self.title
            .strip_prefix("Step ")?
            .split_once(':')?
            .0
            .parse()
            .ok()
    }
    fn short_title(&self) -> &str {
        self.title.split(" (").next().unwrap()
    }
    fn folder(&self, s: &Settings) -> String {
        let path = format!("Paths/{}", safe(&self.path));
        match self.kind {
            "chapter" => "Chapters".into(),
            "path" | "tree" => path,
            "ancestry" => "Rules".into(),
            "talent" if !self.path.is_empty() => format!("{path}/Talents"),
            "term" => "Glossary".into(),
            "skill" => "Rules/Skills".into(),
            "condition" => "Rules/Conditions".into(),
            "action" => "Rules/Actions".into(),
            "item" => "Equipment".into(),
            _ if self.ch == 1 => "Character Creation".into(),
            _ if !self.path.is_empty() => path,
            _ => format!("Rules/{}", safe(s.chapters.values().nth(self.ch).unwrap())),
        }
    }
    fn properties(&self, s: &Settings, id: String) -> Properties {
        let mut aliases = vec![];
        if let Some((short, _)) = self.title.split_once(" (") {
            aliases.push(short.to_owned());
        }
        Properties {
            id,
            title: self.title.clone(),
            setting: s.setting.clone(),
            source: s.title.clone(),
            kind: self.kind.into(),
            page: self.start.saturating_sub(s.offset),
            pdf_page: self.start,
            aliases,
            tags: vec![format!("cosmere/{}", self.kind)],
            path: self.path.clone(),
            activation: self.activation.clone(),
            prerequisites: if self.requirement.is_empty() {
                vec![]
            } else {
                vec![self.requirement.clone()]
            },
            ..Default::default()
        }
    }
}
fn illustration_target(n: &Entry, target: &str) -> bool {
    display_title(n) == target && matches!(n.kind, "step" | "skill" | "item" | "section")
}
fn display_title(n: &Entry) -> &str {
    if matches!(n.kind, "action" | "skill") {
        n.short_title()
    } else {
        &n.title
    }
}
fn slug(s: &str) -> String {
    key(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
fn write(out: &Path, path: &str, body: &str) -> Result<()> {
    let file = out.join(format!("{path}.md"));
    fs::create_dir_all(file.parent().unwrap())?;
    crate::progress::write(file, body)?;
    Ok(())
}

pub struct Selection {
    pub pages: Option<Vec<u32>>,
    pub chapter: Option<u32>,
}
pub fn extract(
    pdf: &Pdf,
    file: &Path,
    s: &Settings,
    out: &Path,
    sel: Selection,
    lookup: &mut Lookup,
    w: &mut Vec<String>,
) -> Result<usize> {
    ensure!(
        s.chapters.contains_key(&s.start)
            && s.end >= s.start
            && s.end <= pdf.pages().len() as u32
            && !s.title.is_empty(),
        "Invalid Handbook profile or page range"
    );
    ensure!(
        s.expected_pages == 0 || s.expected_pages == pdf.pages().len() as u32,
        "Handbook edition mismatch"
    );
    lookup.configure(s);
    let mut notes = parse::parse(pdf, s, w)?;
    if s.title == "Stormlight Handbook" {
        for n in &mut notes {
            crate::errata::handbook(&n.title, &mut n.body, &mut n.requirement, &mut n.activation);
        }
    }
    if let Some(i) = notes
        .iter()
        .position(|n| n.kind == "talent" && n.path.is_empty())
    {
        let first = &notes[i];
        notes.insert(
            i,
            Entry::new("Ancestry Talents", "ancestry", first.ch, first.start, ""),
        );
    }
    reading::organize(&mut notes);
    let mut variants = BTreeMap::<String, Vec<usize>>::new();
    for (i, n) in notes.iter().enumerate().filter(|(_, n)| n.kind == "item") {
        variants.entry(n.short_title().into()).or_default().push(i);
    }
    variants.retain(|_, v| v.len() > 1);
    let root = safe(&s.title);
    fs::create_dir_all(out)?;
    let vault = s.obsidian.vault_root.as_deref().unwrap_or_else(|| {
        out.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    });
    let prefix = out
        .canonicalize()?
        .strip_prefix(vault.canonicalize()?)?
        .to_string_lossy()
        .replace('\\', "/");
    let prefix = if prefix.is_empty() {
        prefix
    } else {
        prefix + "/"
    };
    let pdf_name = file.file_name().unwrap_or_default().to_string_lossy();
    let full = sel.pages.is_none() && sel.chapter.is_none();
    let mut used = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut paths = vec![];
    let mut meta = vec![];
    let mut active = BTreeSet::new();
    let mut steps = BTreeMap::new();
    let mut groups = BTreeMap::<String, Vec<usize>>::new();
    let mut chapters = BTreeMap::new();
    for (i, n) in notes.iter().enumerate() {
        let name = if n.kind == "item" && variants.contains_key(n.short_title()) {
            n.short_title()
        } else {
            display_title(n)
        };
        let base = format!("{root}/{}/{}", n.folder(s), safe(name));
        let mut path = base.clone();
        let mut suffix = 1;
        while !used.insert(key(&path)) {
            suffix += 1;
            path = format!("{base} ({suffix})");
        }
        let base_id = format!(
            "{}.{}.{}",
            slug(&s.title),
            n.kind,
            slug(&format!("{} {}", n.path, n.title))
        );
        let mut id = base_id.clone();
        let mut k = 1;
        while !ids.insert(id.clone()) {
            k += 1;
            id = format!("{base_id}-{k}");
        }
        let mut props = n.properties(s, id);
        if name != n.title && n.kind != "item" {
            props.aliases = vec![n.title.clone()];
            props.title = name.into();
        }
        let selected = sel.chapter.is_none_or(|ch| ch as usize == n.ch)
            && sel.pages.as_ref().is_none_or(|v| {
                v.iter().any(|p| {
                    (n.start..=n.end).contains(p)
                        || Some(*p) == n.description_page
                        || s.illustrations.get(p).is_some_and(|figures| {
                            figures
                                .values()
                                .any(|[_, target]| illustration_target(n, target))
                        })
                })
            });
        if selected {
            active.insert(i);
        }
        paths.push(path);
        meta.push(props);
        if n.kind == "chapter" {
            chapters.insert(n.ch, i);
        }
        if n.kind == "step"
            && let Some(num) = n.step()
        {
            steps.insert(num, i);
        }
        if !n.path.is_empty() {
            groups.entry(n.path.clone()).or_default().push(i);
        }
    }
    ensure!(!active.is_empty(), "No matching Handbook pages or chapter");
    let emphasis = regex::Regex::new(r#"(\*{1,3}|“)([^*\n”]{2,80})(\*{1,3}|”)"#)?;
    let mut owners = grouping::owners(&notes, &meta, &paths, s, &emphasis);
    let mut headings = grouping::headings(&notes, &owners);
    let mut section_ids = BTreeMap::new();
    for (name, group) in &variants {
        let owner = group[0];
        for &i in group {
            owners[i] = owner;
            headings[i] = if notes[i].title == *name {
                let qualifier =
                    if notes[i].body.starts_with("| Type | Deflect Value") && name == "Chain" {
                        "armor"
                    } else {
                        "standard"
                    };
                format!("{name} ({qualifier})")
            } else {
                notes[i].title.clone()
            };
            section_ids.insert(i, meta[i].id.clone());
            meta[i].aliases.clear();
        }
        meta[owner].title = name.clone();
        meta[owner].id = format!("{}.equipment.{}", slug(&s.title), slug(name));
    }
    let files: BTreeSet<_> = active.iter().map(|&i| owners[i]).collect();
    active = (0..notes.len())
        .filter(|&i| files.contains(&owners[i]))
        .collect();
    let available =
        |i: usize| active.contains(&i) || out.join(format!("{}.md", paths[owners[i]])).is_file();
    let destinations: Vec<_> = owners
        .iter()
        .enumerate()
        .map(|(i, &owner)| {
            let mut dest = format!("{prefix}{}", paths[owner]);
            if !headings[i].is_empty() {
                dest.push('#');
                dest += &headings[i];
            }
            if available(i) {
                if notes[i].kind == "item" && !headings[i].is_empty() {
                    if owner == i {
                        lookup.add(&meta[i], &format!("{prefix}{}", paths[i]));
                    }
                    let mut variant = meta[i].clone();
                    variant.id = section_ids[&i].clone();
                    variant.title = headings[i].clone();
                    lookup.add(&variant, &dest);
                } else {
                    lookup.add(&meta[i], &dest);
                }
            }
            dest
        })
        .collect();
    let link = |i: usize| {
        if available(i) {
            format!("[[{}|{}]]", destinations[i], display_title(&notes[i]))
        } else {
            format!(
                "[[copyrighted/{pdf_name}#page={}|{}]]",
                notes[i].start, notes[i].title
            )
        }
    };
    let mut footer = vec![String::new(); notes.len()];
    let mut extra = vec![String::new(); notes.len()];
    for (&num, dependencies) in &s.creation_steps {
        let Some(&i) = steps.get(&num) else {
            w.push(format!("Missing creation step {num}"));
            continue;
        };
        for j in i + 1..notes.len() {
            if notes[j].kind != "section"
                || notes[j].step().is_some()
                || notes[j].title == "Character Advancement"
            {
                break;
            }
            extra[i] += &format!("\n- {}", link(j));
        }
        extra[i] += "\n";
        for dep in dependencies {
            if let Some(&j) = steps.get(dep) {
                extra[i] += &format!("\nRequires choices from {}\n", link(j));
            }
        }
        if let Some(page) = s.worked_sheets.get(&num) {
            footer[i] += &format!(
                "\n> [!example]- Worked character sheet\n> ![[copyrighted/{pdf_name}#page={page}]]\n"
            );
        }
        if let Some(&j) = steps.get(&(num + 1)) {
            footer[i] += &format!("\nNext: {}\n", link(j));
        }
    }
    for (name, group) in &groups {
        let path = group.iter().copied().find(|&i| notes[i].kind == "path");
        let Some(tree) = group.iter().copied().find(|&i| notes[i].kind == "tree") else {
            continue;
        };
        let talents: Vec<_> = groups
            .iter()
            .filter(|(label, _)| *label == name || notes[tree].branches.contains(&key(label)))
            .flat_map(|(_, g)| g)
            .copied()
            .filter(|&i| notes[i].kind == "talent")
            .collect();
        let mut chart = String::from("\n~~~mermaid\nflowchart TD\n");
        let mut list = String::new();
        let mut written = BTreeSet::new();
        for &i in &talents {
            let title = notes[i].title.replace('"', "'");
            chart += &format!("  t{i}[\"{title}\"]\n");
            list += &format!("- {}\n", link(i));
            if notes[i].path == *name {
                extra[i] += &format!("\nTree: {}\n", link(tree));
            }
            let req = key(&notes[i].requirement);
            for &j in &talents {
                let label = notes[j].title.split(" (").next().unwrap();
                if i != j
                    && req.contains(&key(label))
                    && (notes[j].path == notes[i].path || notes[j].path == *name)
                {
                    written.insert((key(label), key(title.split(" (").next().unwrap())));
                    let label = if req.contains(" or ") { "|OR|" } else { "" };
                    chart += &format!("  t{j} -->{label} t{i}\n");
                    if notes[i].path == *name {
                        extra[i] += &format!("\nPreceded by {}\n", link(j));
                        extra[j] += &format!("\nLeads to {}\n", link(i));
                    }
                }
            }
        }
        if talents.is_empty() {
            w.push(format!("{name}: missing talent details"));
        }
        let t = &notes[tree];
        for (a, b) in &t.edges {
            let short = |name: &str| {
                key(s
                    .diagram_aliases
                    .get(name)
                    .map_or(name, String::as_str)
                    .split(" (")
                    .next()
                    .unwrap())
            };
            let edge = (short(a), short(b));
            if !written.contains(&edge) && !written.contains(&(edge.1.clone(), edge.0.clone())) {
                // Record reviewed edition discrepancies separately from unverified
                // connections, and only if the written prerequisite still matches.
                if let Some([_, _, parent]) =
                    s.diagram_discrepancies.iter().find(|[from, to, parent]| {
                        edge == (key(from), key(to)) && written.contains(&(key(parent), key(to)))
                    })
                {
                    lookup.review.insert(format!("{}: the printed diagram connects {a} to {b}. The written prerequisite names {parent} instead. The generated tree follows the written prerequisites.",t.title));
                    continue;
                }
                w.push(format!(
                    "PDF {}: verify diagram connection {a} / {b}",
                    t.start
                ));
            }
        }
        if t.nodes.is_empty() {
            w.push(format!("PDF {}: no visual talent labels", t.start));
        }
        extra[tree] += &format!("{chart}~~~\n");
        for p in t.start..=t.end {
            extra[tree] += &format!("\n![[copyrighted/{pdf_name}#page={p}]]\n");
        }
        if let Some(j) = path {
            extra[j] += &format!("\n{}\n\n{list}", link(tree));
        }
    }
    let (rules, conflicts) = lookup.candidates(&s.setting);
    let mut index = format!("{}\n\n", crate::errata::reference());
    for &i in chapters.values() {
        index += &format!("- {}\n", link(i));
    }
    index += "\n## Character creation\n\n";
    for &i in steps.values() {
        index += &format!("- [ ] {}\n", link(i));
    }
    for &p in &s.sheets {
        index += &format!("\n![[copyrighted/{pdf_name}#page={p}]]\n");
    }
    if !s.images.is_empty() || !s.illustrations.is_empty() {
        let catalog = art::candidates(pdf);
        let pages: Vec<_> = s
            .images
            .keys()
            .chain(s.illustrations.keys())
            .filter(|p| {
                active.iter().any(|&i| {
                    s.illustrations.get(p).map_or_else(
                        || (notes[i].start..=notes[i].end).contains(p),
                        |figures| {
                            figures
                                .values()
                                .any(|[_, target]| illustration_target(&notes[i], target))
                        },
                    )
                }) || full
            })
            .map(|p| (*p, vec![]))
            .collect();
        for asset in art::export(
            &catalog,
            &pages,
            &mut [Note {
                name: s.title.clone(),
                ..Default::default()
            }],
            s,
            out,
            &[true],
            w,
        )? {
            for p in asset.pages {
                if let Some(&i) = active.iter().find(|&&i| {
                    if asset.id.is_empty() {
                        (notes[i].start..=notes[i].end).contains(&p)
                    } else {
                        illustration_target(&notes[i], &asset.id)
                    }
                }) {
                    extra[i] += &format!("\n![[{prefix}{}]]\n", asset.path);
                } else if full {
                    w.push(format!("PDF {p}: unassigned illustration {}", asset.who));
                }
            }
        }
    }
    let glossary = glossary::Glossary::new(&notes);
    let item_links = notes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.kind == "item")
        .map(|(i, n)| (n.title.clone(), link(i)))
        .collect();
    let mut output = BTreeMap::<usize, String>::new();
    for &i in &files {
        output.insert(i, format!("---\n{}---\n", yaml_serde::to_string(&meta[i])?));
    }
    // The PDF often emits a separate bold span for each word. Resolve a
    // complete label before looking up individual words such as "range".
    let bold_run = regex::Regex::new(r"\*\*[^*\n]+\*\*(?: \*\*[^*\n]+\*\*)+")?;
    let mut group_headers = BTreeSet::new();
    for (i, n) in crate::progress::track("Rendering Handbook entries", notes.iter().enumerate()) {
        if owners[i] == i
            && n.kind != "chapter"
            && let Some(&j) = chapters.get(&n.ch)
        {
            if let Some(chapter) = output.get_mut(&j) {
                if !n.overview.is_empty() {
                    *chapter += "\n## Surge overview\n\n| Surge | Attribute |\n| --- | --- |\n";
                    for (title, attribute) in &n.overview {
                        let destination = groups
                            .get(title)
                            .and_then(|g| g.iter().find(|&&k| notes[k].kind == "path"));
                        if let Some(&k) = destination {
                            *chapter +=
                                &format!("| {} | {} |\n", link(k).replace('|', "\\|"), attribute);
                        } else {
                            w.push(format!(
                                "PDF {}: unresolved overview entry {title}",
                                n.start
                            ));
                            *chapter += &format!("| {title} | {attribute} |\n");
                        }
                    }
                }
                let embed = if matches!(n.kind, "term" | "item") || !available(i) {
                    "- "
                } else {
                    "!"
                };
                let group = match n.kind {
                    "skill" => Some("Skill Descriptions"),
                    "path" => Some(if n.ch == 6 {
                        "Surge Descriptions"
                    } else {
                        "Path Descriptions"
                    }),
                    "section"
                        if notes
                            .get(i + 1)
                            .is_some_and(|next| next.kind == "condition") =>
                    {
                        Some("Conditions")
                    }
                    _ => None,
                };
                if let Some(label) = group
                    && group_headers.insert((j, label))
                {
                    *chapter += &format!("\n## {label}\n");
                }
                *chapter += &format!("\n{embed}{}\n", link(i));
            }
            footer[i] += &format!("\nChapter: {}\n", link(j));
        }
        let Some(text) = output.get_mut(&owners[i]) else {
            continue;
        };
        if !headings[i].is_empty() {
            *text += &format!("\n## {}\n", headings[i]);
        }
        if n.kind == "term" {
            *text += &format!("\n{}\n", glossary.render(n, &link, &notes, &pdf_name, s));
            continue;
        }
        let prose = bold_run.replace_all(&n.body, |c: &regex::Captures| {
            let label = c[0].trim_matches('*').replace("** **", " ");
            let name = label.trim_end_matches(['.', ':', ',']);
            if rules.contains_key(&key(name)) || conflicts.contains_key(&key(name)) {
                format!("**{name}**{}", &label[name.len()..])
            } else {
                c[0].to_owned()
            }
        });
        let body = emphasis.replace_all(&prose, |c: &regex::Captures| {
            let name = key(&c[2]);
            let found = c.get(0).unwrap();
            let tail = &prose[found.end()..];
            let before = &prose[..found.start()];
            if before.ends_with("\n- ") && tail.starts_with(" — ") {
                return c[0].into();
            }
            if tail
                .trim_start_matches([' ', '*'])
                .starts_with("World Guide")
            {
                return c[0].into();
            }
            let mut target = rules.get(&name);
            // A word in a longer label is not a standalone reference.
            if &c[1] == "**" && (tail.starts_with(" **") || before.ends_with("** ")) {
                return c[0].into();
            }
            if let Some(options) = conflicts.get(&name) {
                let owner = destinations[i].split('#').next().unwrap();
                let mut local = options
                    .iter()
                    .filter(|d| d.split('#').next() == Some(owner));
                target = local.next().filter(|_| local.next().is_none());
                if target.is_none() {
                    w.push(format!(
                        "PDF {}: ambiguous reference '{}' in {}: {}",
                        n.start,
                        name,
                        n.title,
                        options.join(", ")
                    ));
                }
            }
            if let Some(dest) = target
                && dest != &destinations[i]
                && !(n.kind == "item" && destinations[i].split('#').next() == Some(dest.as_str()))
            {
                let sep = if before.rsplit('\n').next().unwrap().starts_with('|') {
                    "\\|"
                } else {
                    "|"
                };
                format!("{}[[{dest}{sep}{}]]{}", &c[1], &c[2], &c[3])
            } else {
                c[0].into()
            }
        });
        let body = if n.kind != "item" && body.contains("| Weight |") {
            equipment::link_rows(&body, &item_links)
        } else {
            body.into_owned()
        };
        if matches!(n.kind, "action" | "skill")
            && let Some((_, value)) = n.title.split_once(" (")
        {
            let field = if n.kind == "action" {
                "Activation"
            } else {
                "Attribute"
            };
            *text += &format!("\n**{field}:** {}\n", value.trim_end_matches(')').trim());
        }
        *text += &format!("\n{}\n\n{}", reading::lists(body.trim()), extra[i]);
        let related = match n.kind {
            "skill" => Some("Skill Examples"),
            "item" if n.title == "Warhammer" => Some("Warhammers"),
            "item" if n.body.contains("| Damage |") => Some("Weapon Traits"),
            "item" if n.body.contains("| Deflect Value |") => Some("Armor Traits"),
            "item" if n.body.contains("| Charges |") => Some("Fabrials"),
            _ => None,
        };
        if let Some(title) = related
            && let Some(k) = notes
                .iter()
                .position(|a| a.ch == n.ch && a.title == title && a.kind == "section")
        {
            *text += &format!("\nSee {}\n", link(k));
        }
    }
    for (i, text) in crate::progress::track("Writing Handbook notes", output) {
        let mut text = reading::format_body(&text);
        for p in s.source_panels.keys() {
            text = text.replace(
                &format!("{{{{panel:{p}}}}}"),
                &format!("![[copyrighted/{pdf_name}#page={p}]]"),
            );
        }
        text += &footer[i];
        write(out, &paths[i], &text)?;
    }
    if full {
        write(out, &format!("{root}/{root}"), &index)?;
    }
    w.extend(validate(&out.join(root), vault)?);
    Ok(files.len() + usize::from(full))
}
