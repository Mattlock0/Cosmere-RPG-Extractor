use super::*;
use regex::Regex;
use std::sync::LazyLock;

// Use the same title comparisons as the reviewed glossary crosswalk.
fn normalized(title: &str) -> String {
    static COST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+(?:[↩↻▷▶]+|2)$").unwrap());
    let base = title.split(" (").next().unwrap();
    key(&COST.replace(base, ""))
}

fn pages(text: &str) -> Option<String> {
    static PAGES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:^|[\s:])(\d{1,3}(?:[–-]\d{1,3})?(?:,\s*\d{1,3}(?:[–-]\d{1,3})?)*)\.?$")
            .unwrap()
    });
    let plain = text.replace('*', "");
    PAGES.captures(plain.trim()).map(|c| c[1].to_owned())
}

fn parts(text: &str) -> impl Iterator<Item = (String, String)> + '_ {
    text.split(" ***").filter_map(|s| {
        let (label, body) = s.trim().split_once(':')?;
        Some((
            key(&label.replace('*', "")),
            body.replace('*', "").trim().to_owned(),
        ))
    })
}

pub(super) struct Glossary {
    targets: BTreeMap<String, Vec<usize>>,
    references: BTreeMap<String, String>,
}

impl Glossary {
    pub fn new(notes: &[Entry]) -> Self {
        let mut targets = BTreeMap::<String, Vec<usize>>::new();
        let mut references = BTreeMap::new();
        for (i, n) in notes.iter().enumerate() {
            if n.kind == "term" {
                for (label, text) in std::iter::once(&n.body)
                    .chain(&n.subentries)
                    .flat_map(|t| parts(t))
                {
                    if let Some(p) = pages(&text) {
                        references
                            .entry(normalized(&label))
                            .or_insert_with(|| p.clone());
                        references.insert(label, p);
                    }
                }
            } else {
                targets.entry(normalized(&n.title)).or_default().push(i);
            }
        }
        Self {
            targets,
            references,
        }
    }

    pub fn render(
        &self,
        term: &Entry,
        link: &impl Fn(usize) -> String,
        notes: &[Entry],
        pdf: &str,
        s: &Settings,
    ) -> String {
        let mut result = self.resolve(term, link, notes, pdf, s);
        for sub in &term.subentries {
            let Some((title, _)) = sub.split_once(':') else {
                continue;
            };
            let title = title.replace('*', "");
            let mut child = Entry::new(&title, "term", term.ch, term.start, "");
            child.body = sub.clone();
            result += &format!(
                "\n- **{}** — {}",
                title.trim(),
                self.resolve(&child, link, notes, pdf, s)
            );
        }
        result
    }
    fn resolve(
        &self,
        term: &Entry,
        link: &impl Fn(usize) -> String,
        notes: &[Entry],
        pdf: &str,
        s: &Settings,
    ) -> String {
        let query = normalized(&term.title);
        let citations = parts(&term.body).next().and_then(|(_, body)| pages(&body));
        let cited = |i: usize| {
            citations.as_ref().is_some_and(|refs| {
                refs.split(',').any(|range| {
                    let mut ends = range
                        .trim()
                        .split(['–', '-'])
                        .filter_map(|n| n.parse::<u32>().ok());
                    let Some(start) = ends.next() else {
                        return false;
                    };
                    let end = ends.next().unwrap_or(start);
                    notes[i].start <= end + s.offset
                        && notes[i].end.max(notes[i].start) >= start + s.offset
                })
            })
        };
        let mut indices = self.targets.get(&query).cloned().unwrap_or_default();
        if indices.iter().all(|&i| !cited(i))
            && let Some(plural) = self.targets.get(&format!("{query}s"))
        {
            indices.extend(plural.iter().copied().filter(|&i| cited(i)));
        }
        if indices.iter().any(|&i| cited(i))
            || indices.len() > 1 && citations.is_some()
            || matches!(query.as_str(), "deflect value" | "invested")
        {
            indices.retain(|&i| cited(i));
        }
        if !indices.is_empty() {
            return indices
                .iter()
                .map(|&i| {
                    let target = &notes[i];
                    if indices.len() > 1 && !target.path.is_empty() {
                        format!("{} — {}", target.path, link(i))
                    } else {
                        link(i)
                    }
                })
                .collect::<Vec<_>>()
                .join(" · ");
        }
        let entries: Vec<_> = parts(&term.body).collect();
        let direct = entries.first().and_then(|(_, body)| pages(body));
        let see = entries
            .first()
            .and_then(|(_, text)| text.strip_prefix("See "))
            .map(|t| t.trim_end_matches('.'));
        let indirect = see.and_then(|title| {
            let resolve = |t: &str| {
                self.references
                    .get(&key(t))
                    .or_else(|| self.references.get(&normalized(t)))
                    .cloned()
            };
            resolve(title).or_else(|| {
                title
                    .split(" and ")
                    .map(resolve)
                    .collect::<Option<Vec<_>>>()
                    .map(|v| v.join(", "))
            })
        });
        let mut refs = vec![];
        if let Some(pages) = direct.or(indirect) {
            for range in pages.split(',').map(str::trim) {
                if let Ok(page) = range.split(['–', '-']).next().unwrap().parse::<u32>() {
                    refs.push(format!(
                        "[[copyrighted/{pdf}#page={}|{range}]]",
                        page + s.offset
                    ));
                }
            }
        }
        if !refs.is_empty() {
            let label = if refs.len() == 1 && !refs[0].contains('–') {
                "p."
            } else {
                "pp."
            };
            return format!("{label} {}", refs.join(", "));
        }
        // Some index entries only say "See …" or have no page reference.
        // Label the fallback explicitly so it cannot be confused with a rule page.
        let redirect = see.map(|t| format!("See {t}. ")).unwrap_or_default();
        format!(
            "{redirect}[[copyrighted/{pdf}#page={}|Index p. {}]]",
            term.start,
            term.start.saturating_sub(s.offset)
        )
    }
}

#[test]
fn normalized_costs_and_printed_ranges() {
    assert_eq!(normalized("Signal 2"), normalized("Signal ( ▶▶)"));
    assert_eq!(normalized("Recall ↻"), normalized("Recall ( ↩)"));
    assert_eq!(
        pages("Use 3 units. **12–14**, 35").as_deref(),
        Some("12–14, 35")
    );
    assert_eq!(pages("See another entry."), None);
}
