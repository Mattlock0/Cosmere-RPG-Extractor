use super::*;

// Decide ownership before page selection so a partial run always rewrites
// a complete parent, and every run produces the same heading destinations.
pub(super) fn owners(
    notes: &[Entry],
    meta: &[Properties],
    paths: &[String],
    s: &Settings,
    emphasis: &regex::Regex,
) -> Vec<usize> {
    let mut local = Lookup::default();
    for (m, path) in meta.iter().zip(paths) {
        local.add(m, path);
    }
    let rules = local.resolve(&s.setting, &mut Vec::new());
    let mut referenced = BTreeSet::new();
    for (n, source) in notes.iter().zip(paths) {
        for c in emphasis.captures_iter(&n.body) {
            if let Some(target) = rules.get(&key(&c[2]))
                && target != source
            {
                referenced.insert(target);
            }
        }
    }
    let mut chapter = 0;
    let mut parent = 0;
    let mut ancestry = None;
    let mut path_notes = BTreeMap::new();
    for (i, n) in notes.iter().enumerate() {
        if n.kind == "path" {
            path_notes.insert(&n.path, i);
        }
        if n.kind == "ancestry" {
            ancestry = Some(i);
        }
    }
    let mut owners = Vec::new();
    for (i, n) in notes.iter().enumerate() {
        let owner = match n.kind {
            "chapter" => {
                chapter = i;
                parent = i;
                i
            }
            "path" | "step" => {
                parent = i;
                i
            }
            "term" => chapter,
            "talent" | "tree" => path_notes
                .get(&n.path)
                .copied()
                .or(ancestry)
                .unwrap_or(chapter),
            "section" => {
                if n.title == "Character Advancement" {
                    parent = chapter;
                }
                match s.headings.get(&n.title).map(String::as_str) {
                    Some("inline") => parent,
                    Some("standalone") => i,
                    _ if referenced.contains(&paths[i]) => i,
                    _ => parent,
                }
            }
            _ => i,
        };
        owners.push(owner);
    }
    owners
}

pub(super) fn headings(notes: &[Entry], owners: &[usize]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut terms = BTreeMap::new();
    for n in notes.iter().filter(|n| n.kind == "term") {
        *terms.entry(key(&n.title)).or_insert(0) += 1;
    }
    for (i, n) in notes.iter().enumerate() {
        if owners[i] == i {
            seen.insert((i, key(&n.title)));
        }
        for line in n.body.lines() {
            if let Some(title) = line.strip_prefix("### ") {
                seen.insert((owners[i], key(title)));
            }
        }
    }
    notes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if owners[i] == i {
                return String::new();
            }
            let label =
                if n.kind == "term" && terms.get(&key(&n.title)).is_some_and(|&count| count > 1) {
                    n.body
                        .split_once(':')
                        .map(|(t, _)| t.replace('*', ""))
                        .unwrap_or_else(|| n.title.clone())
                } else {
                    n.title.clone()
                };
            let base = label.replace(['#', '|', '[', ']', '^'], " ");
            let base = base.trim();
            let mut h = base.to_owned();
            let mut count = 1;
            while !seen.insert((owners[i], key(&h))) {
                count += 1;
                h = format!("{base} ({count})");
            }
            h
        })
        .collect()
}

#[test]
fn repeated_headings_are_local_to_each_owner() {
    let notes = ["Alpha", "Repeat", "Repeat", "Beta", "Repeat"]
        .map(|title| Entry::new(title, "section", 0, 1, ""));
    assert_eq!(
        headings(&notes, &[0, 0, 0, 3, 3]),
        ["", "Repeat", "Repeat (2)", "", "Repeat"]
    );
}

#[test]
fn inline_sections_keep_their_parent_even_when_referenced() {
    let mut notes = [
        Entry::new("Overview", "chapter", 0, 1, ""),
        Entry::new("Timing", "section", 0, 1, ""),
        Entry::new("Scout", "path", 0, 2, "Scout"),
        Entry::new("Examples", "section", 0, 2, "Scout"),
        Entry::new("Detection", "section", 0, 2, "Scout"),
    ];
    notes[0].body = "**Timing** **Examples** **Detection**".into();
    let mut settings = Settings::default();
    settings.title = "Manual".into();
    for name in ["Timing", "Examples"] {
        settings.headings.insert(name.into(), "inline".into());
    }
    let paths = notes.each_ref().map(|n| n.title.clone());
    let meta = notes
        .each_ref()
        .map(|n| n.properties(&settings, n.title.clone()));
    let emphasis = regex::Regex::new(r"(\*\*)([^*]+)(\*\*)").unwrap();
    let owners = owners(&notes, &meta, &paths, &settings, &emphasis);
    assert_eq!(owners, [0, 0, 2, 2, 4]);
    assert_eq!(
        headings(&notes, &owners),
        ["", "Timing", "", "Examples", ""]
    );
}
