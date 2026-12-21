use super::*;
use crate::modules::Line;
use crate::shared::{
    layout::prepare,
    pdf::{Geometry, ordered_pages, positioned},
};

fn card_text(mut lines: Vec<Line>, columns: &[f64]) -> String {
    lines.sort_by_key(|l| {
        (
            l.size != 12.,
            columns.partition_point(|x| *x <= l.x),
            l.y.round() as i32,
        )
    });
    let mut out = String::new();
    let mut content = String::new();
    for l in lines {
        match l.size {
            12. => out += &format!("\n\n### {}\n", plain(&l.text)),
            11. => {
                out += content.trim();
                content.clear();
                out += &format!("\n- **{}** — ", plain(&l.text));
            }
            9.5 => join(&mut content, &l),
            _ => {}
        }
    }
    out += content.trim();
    out
}

fn align_faces(lines: &mut [Line]) {
    for i in 0..lines.len() {
        let icon = &lines[i];
        if icon.size != 9.5 {
            continue;
        }
        let expected = icon.y
            + match icon.text.as_str() {
                "#OPPORTUNITY#" => -0.5,
                "#COMPLICATION#" => 6.,
                _ => continue,
            };
        // Snap before the integer reading-order sort. Fractional rounding
        // alone can put a face one line before its cost or result.
        if let Some(baseline) = lines
            .iter()
            .filter(|l| {
                l.size == 9.5
                    && !l.text.starts_with('#')
                    && (l.y - expected).abs() < 2.
                    && (l.x - icon.x).abs() < 250.
            })
            .min_by_key(|l| {
                (
                    ((l.y - expected).abs() * 100.) as i32,
                    (l.x - icon.x - 4.6).abs() as i32,
                )
            })
            .map(|l| l.y)
        {
            lines[i].y = baseline;
        }
    }
}

#[test]
fn snap_die_faces_before_sorting() {
    let mut lines = ["spend", "#OPPORTUNITY#", "or", "#COMPLICATION#"].map(|text| Line {
        text: text.into(),
        size: 9.5,
        ..Default::default()
    });
    for (line, y) in lines.iter_mut().zip([10.6, 11., 10.6, 5.5]) {
        line.y = y;
    }
    align_faces(&mut lines);
    assert!(lines.iter().all(|l| l.y == 10.6));
}

fn plain(s: &str) -> String {
    s.replace('*', "")
}
// Vector costs arrive on the next text fragment. Reattach them to the
// preceding action before merging the two parallel columns of the summary.
fn action_costs(lines: &mut [Line]) {
    let mut prev: Option<&mut Line> = None;
    for line in lines.iter_mut().filter(|line| line.size == 8.5) {
        let cost: String = line
            .text
            .chars()
            .take_while(|c| matches!(c, '▶' | '▷' | '↩'))
            .collect();
        if !cost.is_empty()
            && let Some(action) = prev.take()
        {
            action.text += &format!(" | {cost}");
            line.text.drain(..cost.len());
            if line.text.trim() == "*" {
                action.text.push('*');
                line.text.clear();
                continue;
            }
            if line.text.starts_with('*') {
                line.size = 9.5;
            }
        }
        prev = Some(line);
    }
}
fn join(body: &mut String, line: &Line) {
    let t = line.text.trim();
    if t.is_empty() {
        return;
    }
    if !body.is_empty() {
        if line.paragraph
            || t.starts_with('◆')
            || t.starts_with("**Activation")
            || t.starts_with("**Prerequisite")
            || body.ends_with('|')
        {
            body.push_str("\n\n")
        } else if body.ends_with('-') && t.starts_with(char::is_lowercase) {
            body.pop();
        } else if !body.ends_with('\n') {
            body.push(' ')
        }
    }
    body.push_str(t);
    if t.starts_with("{{panel:") {
        body.push_str("\n\n");
    }
}
fn step(name: &str) -> Option<u32> {
    name.strip_prefix("Step ")?.split_once(':')?.0.parse().ok()
}
fn classify(title: &str, size: f64, chapter: usize, next: &[Line]) -> &'static str {
    if chapter == 1 && step(title).is_some() {
        return "step";
    }
    if size == 13.5
        && matches!(chapter, 2 | 4 | 5 | 6)
        && next
            .iter()
            .take(4)
            .take_while(|l| l.size < 13.)
            .any(|l| plain(&l.text).starts_with("Activation:"))
        && !title.ends_with(" Surge")
    {
        return "talent";
    }
    if chapter == 3 && size == 16. && title.contains(" (") {
        return "skill";
    }
    // Stormlight actions also occur outside the Combat chapter.
    if title
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .is_some_and(|(_, cost)| {
            let cost = cost.trim();
            !cost.is_empty() && cost.chars().all(|c| matches!(c, '▶' | '▷' | '↩'))
        })
    {
        return "action";
    }
    "section"
}

pub(super) fn equipment_header(header: &str) -> bool {
    let fields: Vec<_> = header.split(" | ").map(str::trim).collect();
    matches!(fields.first(), Some(&"Type" | &"Name"))
        && fields.contains(&"Weight")
        && fields
            .iter()
            .any(|field| matches!(*field, "Price" | "Purchase Price"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detached_columns_and_services_are_not_equipment() {
        assert!(!equipment_header("Expert Traits | Weight | Price"));
        assert!(!equipment_header("Lodging | Price per Person per Night"));
        assert!(equipment_header(
            "Type | Skill | Damage | Range | Traits | Expert Traits | Weight | Price"
        ));
        assert!(equipment_header("Name | Charges | Weight | Purchase Price"));
    }
    #[test]
    fn overview_only_consumes_pairs_in_the_index_column() {
        let mut lines = vec![
            Line {
                x: 120.,
                size: 18.,
                text: "First".into(),
                ..Default::default()
            },
            Line {
                x: 120.,
                size: 12.,
                text: "attribute".into(),
                ..Default::default()
            },
            Line {
                x: 390.,
                size: 18.,
                text: "First".into(),
                ..Default::default()
            },
        ];
        assert_eq!(
            overview(&mut lines, 300.),
            vec![("First".to_owned(), "attribute".to_owned())]
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].x, 390.);
    }
}

fn overview(ls: &mut Vec<Line>, boundary: f64) -> Vec<(String, String)> {
    let mut result = vec![];
    let mut paired = BTreeSet::new();
    for (i, pair) in ls.windows(2).enumerate() {
        let (name, attribute) = (&pair[0], &pair[1]);
        if name.x < boundary && attribute.x < boundary && name.size == 18. && attribute.size == 12.
        {
            result.push((name.text.clone(), attribute.text.clone()));
            paired.extend([i, i + 1]);
        }
    }
    let mut index = 0;
    ls.retain(|_| {
        index += 1;
        !paired.contains(&(index - 1))
    });
    result
}

fn table(rows: &[Line], notes: &mut [Entry], ch: usize, p: u32, w: &mut Vec<String>) {
    let cols = rows[0].text.split(" | ").count();
    if cols < 2 {
        for row in rows {
            join(&mut notes.last_mut().unwrap().body, row)
        }
        return;
    }
    if rows.len() == 1 {
        w.push(format!(
            "PDF {p} table at y={:.0} has no data rows",
            rows[0].y
        ));
    }
    let header = &rows[0].text;
    let mut md = format!("\n\n| {header} |\n|{}|\n", vec![" --- "; cols].join("|"));
    let mut items = vec![];
    for row in &rows[1..] {
        let cells: Vec<_> = row.text.split(" | ").collect();
        if cells.len() != cols {
            w.push(format!(
                "PDF {p} table at y={:.0}: expected {cols} columns, got {}",
                row.y,
                cells.len()
            ));
            md += &format!("\n{}\n\n", row.text);
            continue;
        }
        md += &format!("| {} |\n", row.text);
        if ch == 7 && equipment_header(header) && !cells[0].is_empty() {
            let name = cells[0].trim_end_matches('*').trim();
            let mut item = Entry::new(name, "item", ch, p, "");
            item.basic = header == "Name | Weight | Price";
            let mut block = crate::modules::item::Item::default();
            for (label, value) in header.split(" | ").zip(&cells).skip(1) {
                block.read_line(&format!("{label}: {value}"));
            }
            item.body = format!(
                "| {header} |\n|{}|\n| {} |",
                vec![" --- "; cols].join("|"),
                row.text
            );
            if let Ok(yaml) = block.yaml(name) {
                item.body += &format!("\n\n~~~statblock\n{yaml}~~~\n");
            }
            items.push(item);
        }
    }
    notes.last_mut().unwrap().body += &md;
    // Keep the chapter's reading order independent of the item lookup notes.
    let parent = notes.last_mut().unwrap();
    parent.items.extend(items);
}

pub(super) fn parse(pdf: &Pdf, s: &Settings, w: &mut Vec<String>) -> Result<Vec<Entry>> {
    let mut notes: Vec<Entry> = vec![];
    let mut ch = 0;
    let mut path = String::new();
    let mut conditions = false;
    let decoded = ordered_pages(pdf, "Reading Handbook pages", s.start..=s.end, |pdf, p| {
        let mut geometry = Geometry::default();
        let lines = positioned(pdf, p, s.trees.contains(&p).then_some(&mut geometry));
        (lines, geometry)
    });
    for (p, (lines, geometry)) in decoded {
        if let Some(name) = s.chapters.get(&p) {
            ch = s.chapters.keys().position(|k| *k == p).unwrap();
            path.clear();
            notes.push(Entry::new(name, "chapter", ch, p, ""));
        }
        if let Some(name) = s.paths.get(&p)
            && !s.path_heading_pages.contains(&p)
        {
            path = name.clone();
            notes.push(Entry::new(name, "path", ch, p, &path));
        }
        let mut ls = lines?;
        if s.action_tables.contains(&p) {
            action_costs(&mut ls);
        }
        let (width, height) = pdf.pages()[p as usize - 1].base_dimensions();
        // Pull quotes use 11–12pt Plantin, including occasional roman emphasis.
        // Actual subheads use Laski Sans at the same size.
        ls.retain(|l| {
            !(matches!(l.size, 11. | 12.)
                && l.fonts.iter().any(|(_, font)| font.starts_with("Plantin")))
        });
        // Shape origins sit above or below the baseline depending on the die face.
        align_faces(&mut ls);
        prepare(&mut ls, p, s, width.into(), height.into(), w);
        // Preserve connected graphics as a single source embed when linear
        // reading order would interleave independent boxes.
        if let Some(&[x, y, right, bottom]) = s.source_panels.get(&p) {
            let (panel, rest): (Vec<_>, Vec<_>) = ls
                .into_iter()
                .partition(|l| (x..=right).contains(&l.x) && (y..=bottom).contains(&l.y));
            ls = rest;
            let mut text = format!("{{{{panel:{p}}}}}");
            if let Some(columns) = s.card_columns.get(&p) {
                text.push_str(&card_text(panel, columns));
            }
            ls.push(Line {
                x,
                y,
                size: 9.5,
                block: true,
                paragraph: true,
                text,
                ..Default::default()
            });
        }
        if let Some(&boundary) = s.path_overviews.get(&p) {
            let entries = overview(&mut ls, boundary);
            ensure!(
                !entries.is_empty(),
                "PDF {p}: no path overview entries found"
            );
            notes.last_mut().unwrap().overview = entries;
        }
        if s.trees.contains(&p) {
            // A leading passive icon can set the line size to 9.6pt even
            // though the card name following it is set in 10pt type.
            for line in &mut ls {
                if (9.55..9.65).contains(&line.size) && line.text.trim_start().starts_with('∞') {
                    line.size = 10.;
                }
            }
            let mut tree = Entry::new(&format!("{path} Talent Tree"), "tree", ch, p, &path);
            tree.edges = super::diagram::connections(&geometry, &ls);
            tree.branches
                .extend(ls.iter().filter(|l| l.size == 21.).map(|l| key(&l.text)));
            for l in &ls {
                if l.size == 10. && l.text.contains(char::is_alphabetic) {
                    tree.nodes.push(l.text.clone())
                }
            }
            if let Some(prev) = notes
                .iter_mut()
                .rev()
                .find(|n| n.kind == "tree" && n.path == path)
            {
                prev.end = p;
                prev.nodes.extend(tree.nodes);
                prev.edges.extend(tree.edges);
                prev.branches.extend(tree.branches);
            } else {
                notes.push(tree)
            }
            ls.retain(|l| {
                !matches!(l.size, 8.5 | 10. | 21. | 24. | 14.)
                    || (l.size == 8.5
                        && s.table_regions.get(&p).is_some_and(|regions| {
                            regions.iter().any(|r| {
                                let [left, top, right, bottom] = r.bounds;
                                (left..=right).contains(&l.x) && (top..=bottom).contains(&l.y)
                            })
                        }))
            });
            if !ls.iter().any(|l| l.size == 9.5) {
                continue;
            }
            // Inline diagrams can interrupt a talent description.
            if notes.last().unwrap().kind == "tree" {
                let n = notes.len();
                notes.swap(n - 2, n - 1);
            }
        }
        if s.glossary_start > 0 && p >= s.glossary_start {
            let columns = s
                .glossary_columns
                .range(..=p)
                .next_back()
                .map(|(_, v)| v.as_slice())
                .unwrap_or(&[57., 229., 401.]);
            // Vector glyphs are positioned by their shape origin rather than
            // the baseline. Align a glyph with its surrounding parentheses.
            for i in 0..ls.len() {
                if matches!(ls[i].text.as_str(), "[Opportunity]" | "[Complication]") {
                    let glyph = &ls[i];
                    if let Some(y) = ls
                        .iter()
                        .find(|l| {
                            l.text.starts_with(')')
                                && (l.y - glyph.y).abs() < 7.
                                && (l.x - glyph.x).abs() < 12.
                        })
                        .map(|l| l.y)
                    {
                        ls[i].y = y;
                    }
                }
            }
            ls.sort_by_key(|l| {
                (
                    columns.partition_point(|x| *x <= l.x + 1.),
                    l.y.round() as i32,
                    l.x.round() as i32,
                )
            });
            for l in ls.iter().filter(|l| l.size == 9.5) {
                if columns.iter().any(|x| (l.x - x).abs() < 1.) {
                    let name = plain(&l.text);
                    let name = name.split([':', '(']).next().unwrap().trim();
                    if !name.is_empty() {
                        let label = name.trim_end_matches(['▶', '▷', '↩', '↻']).trim_end();
                        let title = label.strip_suffix(" 2").unwrap_or(label);
                        notes.push(Entry::new(title, "term", ch, p, ""))
                    }
                }
                let n = notes.last_mut().unwrap();
                if l.text.starts_with("***") && n.subentries.last().is_none_or(|t| t.contains(':'))
                {
                    n.subentries.push(String::new());
                }
                join(n.subentries.last_mut().unwrap_or(&mut n.body), l);
                n.end = p;
            }
            continue;
        }
        crate::modules::layout::event_cards(&mut ls, s.event_slots.get(&p).copied());
        ls = crate::shared::layout::merge_lines(&mut ls, s.tables.contains(&p));
        if s.action_tables.contains(&p) {
            // The last row has a left-hand action but no corresponding right-hand one.
            if let Some(last) = ls.iter_mut().rev().find(|l| l.size == 8.5)
                && last.text.matches(" | ").count() == 1
            {
                last.text += " |  | ";
            }
        }
        ls.retain(|l| l.size < 20. && !(l.size == 16. && l.text == "appendix"));
        let mut i = 0;
        while i < ls.len() {
            let l = &ls[i];
            i += 1;
            if l.size == 8.5 && l.text.contains(" | ") {
                let start = i - 1;
                while i < ls.len()
                    && ls[i].size == 8.5
                    && ls[i].text.contains(" | ")
                    && !ls[i].text.starts_with("Plot Die | ")
                {
                    i += 1
                }
                table(&ls[start..i], &mut notes, ch, p, w);
                continue;
            }
            if matches!(l.size, 13.5 | 16. | 18.) {
                let mut name = plain(&l.text);
                while i < ls.len()
                    && ls[i].size == l.size
                    && (ls[i].x - l.x).abs() < 12.
                    && (ls[i].y - ls[i - 1].y).abs() < l.size + 4.
                {
                    name.push(' ');
                    name += &plain(&ls[i].text);
                    i += 1;
                }
                if s.path_heading_pages.contains(&p) && s.paths.get(&p) == Some(&name) {
                    path = name.clone();
                    notes.push(Entry::new(&name, "path", ch, p, &path));
                    continue;
                }
                if name == path {
                    continue;
                }
                if l.size == 18. || name == "Durations" {
                    conditions = name == "Conditions"
                }
                let mut kind = if conditions && l.size == 16. {
                    "condition"
                } else {
                    classify(&name, l.size, ch, &ls[i..])
                };
                if kind == "step"
                    && notes
                        .iter()
                        .any(|n| n.kind == "step" && n.step() == step(&name))
                {
                    kind = "section";
                }
                notes.push(Entry::new(&name, kind, ch, p, &path));
                continue;
            }
            let n = notes.last_mut().unwrap();
            n.end = p;
            if ch == 7
                && let Some((heading, _)) =
                    l.text.strip_prefix("**").and_then(|t| t.split_once(".**"))
            {
                n.description_pages.insert(plain(heading), p);
            }
            if l.block && l.text.starts_with("- Event: ") {
                n.body += &format!("\n\n{}\n\n", l.text);
                continue;
            }
            if l.size == 12.
                && (l.text == "Skill Examples"
                    || l.text.starts_with("Weapons: ")
                    || (l.text == "Armor" && ch == 7))
            {
                let title = if l.text == "Armor" {
                    "Armor Reference"
                } else {
                    &l.text
                };
                notes.push(Entry::new(title, "section", ch, p, &path));
                continue;
            }
            if l.size == 11. || l.size == 12. {
                if l.text == n.title && ls.get(i).is_some_and(|next| next.size == 8.5) {
                    n.body += "\n\n";
                    continue;
                }
                n.body += &format!("\n\n### {}\n\n", l.text);
                if p == s.plot_die_page && l.text == "Plot Die" {
                    n.body += "| d6 | Result |\n| --- | --- |\n| 1 | [Complication] +2 |\n| 2 | [Complication] +4 |\n| 3–4 | Blank |\n| 5–6 | [Opportunity] |\n\n";
                }
                continue;
            }
            let raw = plain(&l.text);
            if raw.starts_with("Activation:") {
                let cost = ls
                    .get(i)
                    .map(|next| {
                        next.text
                            .trim_start_matches('*')
                            .chars()
                            .take_while(|c| matches!(c, '▶' | '▷' | '↩' | '∞' | '★'))
                            .collect::<String>()
                    })
                    .unwrap_or_default();
                n.activation = raw[11..].trim().into();
                if n.activation.is_empty() && !cost.is_empty() {
                    n.activation = cost.clone();
                    ls[i].text = ls[i].text.replacen(&cost, "", 1);
                }
                if n.activation.is_empty() {
                    w.push(format!("PDF {p}: missing activation for {}", n.title));
                    n.activation = "[Unknown Symbol]".into();
                }
                n.body += &format!("\n\n**Activation:** {}\n\n", n.activation);
                continue;
            }
            if raw.starts_with("Prerequisite") && n.requirement.is_empty() {
                let mut text = String::new();
                for r in ls[i - 1..]
                    .iter()
                    .take_while(|r| r.size == 9.5 && !plain(&r.text).starts_with("Activation:"))
                    .take(4)
                {
                    join(&mut text, r);
                }
                n.requirement = plain(&text);
            }
            join(&mut n.body, l);
        }
    }
    let items: Vec<_> = notes
        .iter_mut()
        .flat_map(super::equipment::collect)
        .collect();
    notes.extend(items);
    Ok(notes)
}

#[test]
fn action_costs_are_independent_of_chapter() {
    for title in ["Dash ( ▶▶)", "Dash (▶)", "Dash ( ▷)", "Dash (↩)"] {
        let note = Entry::new(title, classify(title, 16., 5, &[]), 5, 1, "");
        assert_eq!(note.kind, "action");
        assert_eq!(display_title(&note), "Dash");
    }
    assert_eq!(classify("Dash (example)", 16., 5, &[]), "section");
}

#[test]
fn local_handbook_boundaries() -> Result<()> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("copyrighted/Stormlight Handbook.pdf");
    if std::env::var_os("COSMERE_TEST_BOOKS").is_none() || !file.is_file() {
        return Ok(());
    }
    let pdf = Pdf::new(std::sync::Arc::new(fs::read(file)?))
        .map_err(|err| anyhow::anyhow!("PDF: {err:?}"))?;
    let s = crate::modules::config::settings("stormlight-handbook", None)?;
    let mut warnings = vec![];
    let notes = parse(&pdf, &s, &mut warnings)?;
    assert!(
        !warnings
            .iter()
            .any(|w| w.contains("table at") || w.contains("missing activation"))
    );
    let entries = |kind| notes.iter().filter(move |n| n.kind == kind);
    let prose = notes
        .iter()
        .map(|n| n.body.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(prose.contains("- Event: Reinforcements Arrive\n  - [ ] Opportunity\n  - [ ] Opportunity\n  - [ ] Opportunity"));
    for excerpt in [
        "Boulders crashed",
        "He sucked in so much",
        "In my books, I tell",
    ] {
        assert!(!prose.contains(excerpt));
    }
    assert_eq!(entries("step").count(), 8);
    assert_eq!(entries("action").count(), 20);
    assert_eq!(entries("term").count(), 383);
    assert_eq!(
        entries("term").map(|n| n.subentries.len()).sum::<usize>(),
        115
    );
    assert!(
        entries("talent")
            .any(|n| n.title == "Vision Void" && n.requirement.contains("Search the Past"))
    );
    assert!(prose.contains("| Material | DC |"));
    assert!(prose.contains("{{panel:332}}\n\n### Investigative Web"));
    let web = notes
        .iter()
        .find(|n| n.body.contains("{{panel:332}}"))
        .unwrap();
    assert_eq!(
        web.body
            .split("{{panel:332}}")
            .nth(1)
            .unwrap()
            .lines()
            .filter(|l| l.starts_with("- **"))
            .count(),
        13
    );
    assert!(prose.contains("| Solids like metal, stone, and crystal | DC 20 |"));
    assert_eq!(entries("item").count(), 87);
    assert_eq!(entries("item").filter(|n| n.basic).count(), 41);
    let glossary = glossary::Glossary::new(&notes);
    let rendered: Vec<_> = entries("term")
        .map(|term| glossary.render(term, &|_| "NOTE".into(), &notes, "copyrighted/test.pdf", &s))
        .collect();
    let entry = |name: &str| &rendered[entries("term").position(|n| n.title == name).unwrap()];
    assert!(entry("title").starts_with("NOTE"));
    assert!(
        entry("attack").contains("**attack, area** — p. [[copyrighted/test.pdf#page=311|307]]")
    );
    assert!(entry("Invested").contains("#page=128"));
    assert!(entry("round").contains("Index p."));
    assert!(rendered.iter().all(|text| !text.is_empty()));
    for name in ["Ear trumpet", "Candle", "Flint and steel"] {
        assert!(entries("item").any(|n| n.title == name && n.description_page.is_some()));
    }
    assert!(entries("item").all(|n| !matches!(n.title.as_str(), "Perfume (1 vial)" | "Pouch")));
    assert_eq!(entries("item").filter(|n| n.start == 252).count(), 7);
    assert!(entries("item").all(|n| n.start != 265));
    assert_eq!(entries("talent").count(), 324);
    assert_eq!(entries("tree").count(), 25);
    assert_eq!(notes.iter().map(|n| n.overview.len()).sum::<usize>(), 10);
    assert!(entries("section").all(|n| n.start != 216 || !s.paths.values().any(|v| v == &n.title)));
    for (_, surge) in s.paths.range(216..=241) {
        assert_eq!(entries("talent").filter(|n| &n.path == surge).count(), 8);
    }
    Ok(())
}
