use super::{Line, config::Settings};
pub use crate::shared::layout::{normalize, safe};
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;
pub static CAPTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^map\s+(\d+(?:\s*\.\s*\d+)?)\s*:\s*(.*)").unwrap());
pub static MAP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bmap\s+(\d+(?:\.\d+)?)").unwrap());
#[derive(Default, Debug)]
pub struct Note {
    pub name: String,
    pub path: String,
    pub kind: &'static str,
    pub parent: usize,
    pub ch: u32,
    pub num: u32,
    pub start: u32,
    pub end: u32,
    pub body: String,
    pub item: Option<super::item::Item>,
    pub heads: Vec<String>,
    pub heading_aliases: Vec<(String, String, String)>,
    pub maps: BTreeSet<String>,
    pub pics: Vec<String>,
    pub related_modules: Vec<String>,
}
impl Note {
    pub fn new(
        name: &str,
        kind: &'static str,
        path: String,
        parent: usize,
        ch: u32,
        p: u32,
    ) -> Self {
        Self {
            name: name.into(),
            kind,
            path,
            parent,
            ch,
            start: p,
            end: p,
            ..Default::default()
        }
    }
    pub fn heading(&mut self, t: &str, depth: usize) {
        if t.eq_ignore_ascii_case(&self.name) {
            return;
        }
        self.heads.push(t.into());
        self.body
            .push_str(&format!("\n\n{} {t}\n\n", "#".repeat(depth)));
    }
}
pub(crate) fn event_cards(lines: &mut Vec<Line>, drawn_slots: Option<usize>) {
    while let Some(start) = lines.iter().position(|l| l.text == "EVENT") {
        let Some(end) = (start + 1..lines.len())
            .take(15)
            .find(|&i| lines[i].text.starts_with('©'))
        else {
            break;
        };
        let card = &lines[start..=end];
        let Some(trigger) = card.iter().find(|l| l.text.starts_with("Triggers when")) else {
            break;
        };
        let slot = if trigger.text.contains("Opportunity") {
            "Opportunity"
        } else {
            "Complication"
        };
        let Some(title) = card.iter().find(|l| (18.0..30.0).contains(&l.size)) else {
            break;
        };
        let mut count = card
            .iter()
            .filter(|l| matches!(l.text.as_str(), "C" | "O"))
            .count();
        if count == 0 {
            count = drawn_slots.unwrap_or_default();
        }
        // Some cards use drawn slots. The adjoining rules give their count.
        if count == 0 {
            let prose = lines[..start]
                .iter()
                .rev()
                .take(8)
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>();
            let text = prose.into_iter().rev().collect::<Vec<_>>().join(" ");
            for (i, word) in ["one", "two", "three", "four", "five", "six"]
                .iter()
                .enumerate()
            {
                if text.contains(&format!("{word} slot"))
                    || text.contains(&format!("{} slot", i + 1))
                {
                    count = i + 1;
                }
            }
        }
        if count == 0 {
            break;
        }
        let text = format!(
            "- Event: {}{}",
            title.text,
            format!("\n  - [ ] {slot}").repeat(count)
        );
        lines.splice(
            start..=end,
            [Line {
                text,
                block: true,
                ..Default::default()
            }],
        );
    }
}

fn chapter_flowchart(lines: &mut Vec<Line>) {
    let Some(start) = lines.iter().position(|l| l.text.ends_with("Flowchart")) else {
        return;
    };
    if lines[start].text == "Eighty’s War Flowchart" {
        battle_flowchart(lines, start);
        return;
    }
    let mut nodes = Vec::new();
    let mut cursor = start + 1;
    while cursor < lines.len() && lines[cursor].text.starts_with("Chapter ") {
        let heading = &lines[cursor].text;
        cursor += 1;
        let mut parts = Vec::new();
        while cursor < lines.len() && lines[cursor].size == 9.5 {
            let text = lines[cursor].text.trim_matches('*');
            if text.starts_with("For ") && text.ends_with(" Characters") {
                parts.push(format!("<i>{text}</i>"));
            } else if let Some(last) = parts.last_mut().filter(|p| p.ends_with('-')) {
                last.pop();
                last.push_str(text);
            } else {
                parts.push(text.to_owned());
            }
            cursor += 1;
        }
        nodes.push(format!("<b>{heading}</b><br/>{}", parts.join("<br/>")).replace('"', "#quot;"));
    }
    if nodes.len() < 2 {
        return;
    }
    let mut text = String::from("```mermaid\nflowchart TD\n");
    for (i, label) in nodes.iter().enumerate() {
        text.push_str(&format!("  C{i}[\"{label}\"]\n"));
        if i > 0 {
            text.push_str(&format!("  C{} --> C{i}\n", i - 1));
        }
    }
    text.push_str("```");
    lines.splice(
        start + 1..cursor,
        [Line {
            text,
            block: true,
            ..Default::default()
        }],
    );
}

// The two routes in this diagram reconnect at the gate and the final scene.
// The arrows are vector paths, so keep their topology separate from the PDF text.
fn battle_flowchart(lines: &mut Vec<Line>, start: usize) {
    let mut end = start + 1;
    let mut groups = Vec::<Vec<String>>::new();
    let mut choice = None;
    let mut previous = 0.;
    while let Some(line) = lines.get(end) {
        if !(8.4..=12.1).contains(&line.size) || line.x > 306. {
            break;
        }
        end += 1;
        if line.size == 12. {
            continue;
        }
        if line.text == "Choice" {
            choice = Some(line.text.clone());
            continue;
        }
        if line.y - previous > 14. {
            groups.push(Vec::new());
        }
        previous = line.y;
        groups.last_mut().unwrap().push(line.text.clone());
    }
    let Some(choice) = choice else { return };
    if groups.len() != 7 || groups[2].len() != 4 {
        return;
    }
    let gate = groups.remove(2);
    groups.insert(3, vec![choice]);
    let mut chart = String::from("```mermaid\nflowchart TD\n");
    for (i, node) in groups.iter().enumerate() {
        let label = node.join("<br/>").replace('"', "#quot;");
        if i == 3 {
            chart.push_str(&format!("  N{i}{{\"{label}\"}}\n"));
        } else {
            chart.push_str(&format!("  N{i}[\"{label}\"]\n"));
        }
    }
    chart.push_str(&format!(
        "  H[\"{} {}\"]\n  F[\"{} {}\"]\n",
        gate[0], gate[2], gate[1], gate[3]
    ));
    chart.push_str(
        "  N0 -->|Action| N1
  N0 -->|Inaction| N6
  N1 -->|Failure| H
  N1 -->|Success| F
  H --> N2
  N2 -->|Success| F
  N2 -->|Failure| N6
  F --> N3
  N3 --> N4
  N3 --> N5
  N4 -->|Failure| N5
  N4 -->|Success| N6
  N5 --> N6
```",
    );
    lines.splice(
        start + 1..end,
        [Line {
            text: chart,
            block: true,
            ..Default::default()
        }],
    );
}

// A bottom diagram may extend past the usual footer cutoff. Extract its
// boxes before trimming margins and append it after both prose columns.
fn bottom_chart(
    lines: &mut Vec<Line>,
    chart: &super::config::Flowchart,
    page: u32,
    warnings: &mut Vec<String>,
) -> Line {
    let mut body = String::from("```mermaid\nflowchart TD\n");
    let mut boxes = vec![Vec::new(); chart.nodes.len()];
    lines.retain(|line| {
        if line.y < chart.top {
            return true;
        }
        if let Some(index) = chart.nodes.iter().position(|&[left, top, right, bottom]| {
            (left..=right).contains(&line.x) && (top..=bottom).contains(&line.y)
        }) {
            boxes[index].push((line.y, normalize(&line.text)));
        } else if !line.text.trim().is_empty() {
            warnings.push(format!("PDF {page}: unmatched diagram text {}", line.text));
        }
        false
    });
    for (index, mut parts) in boxes.into_iter().enumerate() {
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        if parts.is_empty() {
            warnings.push(format!("PDF {page}: empty diagram node {index}"));
            continue;
        }
        let mut label = parts.remove(0).1;
        if !parts.is_empty() {
            label.push_str("<br/>");
            label.push_str(
                &parts
                    .into_iter()
                    .map(|(_, text)| text)
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        body.push_str(&format!(
            "  N{index}[\"{}\"]\n",
            label.replace('"', "#quot;")
        ));
    }
    for &[from, to] in &chart.edges {
        if from >= chart.nodes.len() || to >= chart.nodes.len() {
            warnings.push(format!("PDF {page}: invalid diagram edge {from} to {to}"));
            continue;
        }
        body.push_str(&format!("  N{from} --> N{to}\n"));
    }
    body.push_str("```");
    Line {
        text: body,
        block: true,
        ..Default::default()
    }
}

pub fn order(
    lines: &mut Vec<Line>,
    p: u32,
    s: &Settings,
    width: f64,
    height: f64,
    w: &mut Vec<String>,
) {
    if let Some(&[x1, y1, x2, y2]) = s.map_regions.get(&p) {
        lines.retain(|line| !((x1..=x2).contains(&line.x) && (y1..=y2).contains(&line.y)));
    }
    if let Some(track) = s.event_tracks.get(&p) {
        let [x1, y1, x2, y2] = track.bounds;
        lines.retain(|line| !((x1..=x2).contains(&line.x) && (y1..=y2).contains(&line.y)));
    }
    // An era badge sits above the baseline of its owning heading.
    let badges: Vec<_> = lines
        .iter()
        .filter(|line| {
            matches!(line.text.trim(), "era 1" | "era 2")
                && lines.iter().any(|owner| {
                    s.heading_eras.contains_key(owner.text.trim())
                        && (owner.y - line.y).abs() < 4.
                        && line.x >= owner.x
                        && line.x - owner.end < 20.
                })
        })
        .map(|line| (line.x, line.y))
        .collect();
    lines.retain(|line| !badges.contains(&(line.x, line.y)));
    let chart = s
        .bottom_charts
        .get(&p)
        .map(|spec| bottom_chart(lines, spec, p, w));
    crate::shared::layout::prepare(lines, p, s, width, height, w);
    if let Some(top) = s.full_width_footers.get(&p) {
        lines.sort_by_key(|line| line.y >= *top);
    }
    if let Some(track) = s.event_tracks.get(&p) {
        let [x1, y1, _, _] = track.bounds;
        let index = lines
            .iter()
            .position(|line| line.x >= x1 && line.y > y1)
            .unwrap_or(lines.len());
        lines.insert(
            index,
            Line {
                x: x1,
                y: y1,
                block: true,
                text: format!(
                    "- Event: {}{}",
                    track.name,
                    format!("\n  - [ ] {}", track.slot).repeat(track.count)
                ),
                ..Default::default()
            },
        );
    }
    let full = s.tables.contains(&p);
    if s.minor.contains(&p)
        && !s.table_columns.contains_key(&p)
        && !s.table_regions.contains_key(&p)
    {
        minor_rows(lines);
    }
    // A sidebar at the foot of the left column can interrupt a paragraph
    // that continues at the top right. Finish that paragraph first.
    if let Some(r) = lines.iter().position(|l| l.x >= width * 0.502)
        && lines[r].size == 9.5
        && lines[r].text.starts_with(char::is_lowercase)
        && let Some(side) = lines[..r].iter().rposition(|l| l.size == 11.)
        && lines[side + 1..r].iter().all(boxed_prose)
    {
        let count = lines[r..]
            .iter()
            .take_while(|l| l.size == 9.5 && !l.paragraph && !boxed_prose(l))
            .count();
        lines[side..r + count].rotate_right(count);
    }
    event_cards(lines, s.event_slots.get(&p).copied());
    chapter_flowchart(lines);
    if s.adversaries.len() == 2
        && (s.adversaries[0]..=s.adversaries[1]).contains(&p)
        && let Some(bio) = lines.iter().position(|l| l.size == 18.)
        && let Some(side) = lines
            .iter()
            .position(|l| l.size == 11. && l.text.ends_with("Tactics"))
        && side < bio
    {
        // A left-column tactics box belongs after the right-column biography.
        lines[side..].rotate_left(bio - side);
    }
    // Some vector plot-die icons sit a few points below their table row.
    let markers: Vec<_> =
        lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| {
                let label = line.text.trim_end_matches('|').trim();
                (line.size == 8.5 && matches!(label, "[Opportunity]" | "[Complication]"))
                    .then_some((i, label.to_owned(), line.x, line.y))
            })
            .collect();
    for (i, label, x, y) in markers {
        if let Some(row) = lines
            .iter_mut()
            .filter(|line| {
                line.size == 8.5
                    && line.x > x
                    && (line.y - y).abs() <= 4.
                    && !line.text.contains(" | ")
            })
            .min_by(|a, b| (a.y - y).abs().total_cmp(&(b.y - y).abs()))
        {
            row.text = format!("{label} | {}", row.text);
            lines[i].text.clear();
        }
    }
    lines.retain(|line| !line.text.is_empty());
    // Place each remaining era badge after its heading, including wrapped headings.
    let inline_badges: Vec<_> = lines
        .iter()
        .filter(|line| matches!(line.text.as_str(), "era 1" | "era 2"))
        .map(|line| (line.x, line.y))
        .collect();
    for (x, y) in inline_badges {
        let Some(index) = lines.iter().position(|line| {
            line.x == x && line.y == y && matches!(line.text.as_str(), "era 1" | "era 2")
        }) else {
            continue;
        };
        let owner = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                (12. ..=23.).contains(&line.size)
                    && (line.y - y).abs() < 4.
                    && (-3. ..=25.).contains(&(x - line.end))
            })
            .min_by(|(_, a), (_, b)| (a.y - y).abs().total_cmp(&(b.y - y).abs()))
            .map(|(i, _)| i);
        if let Some(owner) = owner {
            let mut badge = lines.remove(index);
            badge.text = format!("**Era {}**", badge.text.chars().last().unwrap());
            badge.block = true;
            let insertion = if owner > index { owner } else { owner + 1 };
            lines.insert(insertion, badge);
        }
    }
    let merged = crate::shared::layout::merge_lines(lines, full);
    // Wrapped table descriptions advance 12pt. A larger gap starts a new row.
    let mut results = false;
    let mut previous = 0.;
    for mut line in merged {
        if line.size != 8.5 {
            results = false;
        } else if line.text.starts_with("Result ") {
            results = true;
            line.text = line.text.replacen("Result Example", "Result | Example", 1);
        } else if results {
            if let Some(rest) = line.text.strip_prefix("O | ") {
                line.text = format!("[Opportunity] | {rest}");
            } else if let Some(rest) = line.text.strip_prefix("C | ") {
                line.text = format!("[Complication] | {rest}");
            }
            let gap = line.y - previous;
            if !(0. ..=20.).contains(&gap) {
                results = false;
            } else if gap < 14.
                && !line.text.contains(" | ")
                && let Some(last) = lines.last_mut()
            {
                last.text.push(' ');
                last.text.push_str(&line.text);
                previous = line.y;
                continue;
            } else if !line.text.contains(" | ") {
                let marker = format!("Table-{p}-{}", line.y.round());
                let label = s.symbols.get(&marker).cloned().unwrap_or_else(|| {
                    w.push(format!(
                        "PDF {p} at {:.0},{:.0} unidentified table result {marker}",
                        line.x, line.y
                    ));
                    format!("[Unknown Symbol {marker}]")
                });
                line.text = format!("{label} | {}", line.text);
            }
        }
        previous = line.y;
        lines.push(line);
    }
    lines.extend(chart);
}
// Character rows wrap at 12pt and start a new person after 16pt.
fn minor_rows(lines: &mut Vec<Line>) {
    let mut rows = Vec::new();
    let mut row: Option<(Line, [String; 5])> = None;
    let mut last_y = 0.;
    let finish = |mut line: Line, cells: [String; 5]| {
        line.text = cells.join(" | ");
        line
    };
    for l in lines.drain(..) {
        if (l.size != 8.5 || l.y - last_y > 13.5)
            && let Some((line, c)) = row.take()
        {
            rows.push(finish(line, c))
        }
        if l.size != 8.5 {
            rows.push(l);
            continue;
        }
        last_y = l.y;
        let col = [130., 200., 235., 280.]
            .iter()
            .filter(|&&v| l.x >= v)
            .count();
        let cells = &mut row.get_or_insert_with(|| (l.clone(), Default::default())).1;
        let mut add = |i: usize, v: &str| {
            if !cells[i].is_empty() && !cells[i].ends_with('-') {
                cells[i].push(' ')
            }
            cells[i].push_str(v)
        };
        if col == 2 && l.text.starts_with("Chapter") {
            add(2, "Chapter");
            add(3, "Pronouns");
            add(4, "Description");
            continue;
        }
        if col == 3
            && let Some((a, b)) = l.text.split_once(' ')
        {
            add(3, a);
            add(4, b);
            continue;
        }
        if col == 0
            && let Some(k) = l
                .text
                .split_whitespace()
                .enumerate()
                .skip(1)
                .find(|(_, t)| t.chars().filter(|c| c.is_uppercase()).count() >= 2)
                .map(|(k, _)| k)
        {
            let words: Vec<_> = l.text.split_whitespace().collect();
            add(0, &words[..k].join(" "));
            add(1, &words[k..].join(" "));
            continue;
        }
        add(col, &l.text);
    }
    if let Some((line, c)) = row {
        rows.push(finish(line, c))
    }
    *lines = rows;
}
fn boxed_prose(l: &Line) -> bool {
    l.size == 9.5
        && l.fonts
            .first()
            .is_some_and(|(_, font)| font.starts_with("LaskiSans"))
}

#[derive(Default)]
struct Flow {
    y: f64,
    x: f64,
    quote: bool,
    table: usize,
    bullet: bool,
    side: bool,
}
impl Flow {
    fn push(&mut self, n: &mut Note, l: &Line, preserve_hyphens: bool) {
        let t = &l.text;
        if l.block {
            n.body.push_str(&format!("\n\n{t}\n\n"));
            *self = Self::default();
            return;
        }
        let gap = l.y - self.y;
        let indent = l.x - self.x;
        let body = &mut n.body;
        if (l.size - 8.5).abs() < 0.2 {
            let cells = t.split(" | ").collect::<Vec<_>>();
            if self.table == 0 {
                self.table = cells.len().max(2);
                body.push_str("\n\n| ");
                body.push_str(&cells.join(" | "));
                body.push_str(&" | ".repeat(self.table - cells.len()));
                body.push_str(" |\n|");
                body.push_str(&" --- |".repeat(self.table));
                body.push('\n');
            } else {
                let mut row = cells;
                if row.len() > self.table {
                    let tail = row.split_off(self.table - 1).join(" ");
                    body.push_str(&format!("| {} | {} |\n", row.join(" | "), tail))
                } else {
                    body.push_str(&format!(
                        "| {}{} |\n",
                        row.join(" | "),
                        " | ".repeat(self.table - row.len())
                    ))
                }
            }
            self.y = l.y;
            return;
        }
        if self.table > 0 {
            body.push_str("\n\n");
            self.table = 0
        }
        let boxed = boxed_prose(l);
        if (self.quote || self.side) && !boxed && l.size == 9.5 && !l.fonts.is_empty()
            || !(boxed && (self.quote || self.side) && gap <= 24.)
                && (!(0. ..=21.).contains(&gap) || gap > 17. && !self.side)
        {
            if (self.side || self.quote || self.bullet) && !body.ends_with("\n\n") {
                body.push_str("\n\n")
            }
            self.quote = false;
            self.side = false;
            self.bullet = false
        }
        // A hanging indent moves the second line right, while the next entry
        // returns to the left margin. A page break can also split a sentence.
        let sentence_end = body
            .trim_end_matches(['*', '”', '’', '"', ')', ']'])
            .ends_with(['.', '!', '?', ':', '…']);
        let new_para = sentence_end
            && (l.paragraph
                || gap >= 17.
                || gap < 0.
                || (indent.abs() > 5.
                    && !self.bullet
                    && !self.side
                    && gap > 10.
                    && t.starts_with("**"))
                || (indent > 5. && !self.bullet && !self.side && gap > 10.))
            || (self.side
                && t.starts_with("**")
                && t.split_once(':').is_some_and(|(a, _)| a.len() < 22));
        if self.bullet && indent < -5.0 && !t.starts_with('◆') {
            self.bullet = false;
            body.push_str("\n\n")
        }
        if t.starts_with('◆') {
            body.push_str("\n- ");
            body.push_str(t.trim_start_matches('◆').trim());
            self.bullet = true
        } else if l.size == 11. && !t.starts_with("A Tier") && t.len() > 2
            || l.size >= 12. && l.size <= 18.
        {
            self.bullet = false;
            self.quote = false;
            if l.size == 11. {
                let style = if t.starts_with("Roleplaying") || t.starts_with("GM ") {
                    "tip"
                } else if t.starts_with("Warning") {
                    "warning"
                } else if t.contains("Rule") {
                    "info"
                } else {
                    "note"
                };
                self.side = true;
                body.push_str(&format!("\n\n> [!{style}] {t}\n> "));
            } else {
                self.side = false;
                n.heading(
                    t,
                    if l.size >= 16. || n.heads.is_empty() {
                        2
                    } else if l.size >= 13. {
                        3
                    } else {
                        4
                    },
                )
            }
        } else {
            let read = body
                .trim_end()
                .lines()
                .next_back()
                .unwrap_or_default()
                .to_lowercase();
            if boxed && !self.side && !self.quote
                || t.starts_with("Text in a box like this is meant to be read aloud")
                || l.fonts.is_empty()
                    && read.ends_with(':')
                    && read
                        .rsplit('\n')
                        .next()
                        .is_some_and(|v| v.contains("read") || v.contains("aloud"))
            {
                self.quote = true;
                body.push_str("\n\n> [!quote] Read Aloud\n> ");
            } else if new_para && !body.ends_with('\n') && !body.ends_with("> ") {
                body.push_str(if self.quote || self.side {
                    "\n>\n> "
                } else {
                    "\n\n"
                })
            } else if body.ends_with('*')
                && t.starts_with('*')
                && body.chars().rev().take_while(|c| *c == '*').count()
                    == t.chars().take_while(|c| *c == '*').count()
            {
                body.truncate(body.trim_end_matches('*').len());
                if body.ends_with('-') {
                    if !preserve_hyphens {
                        body.pop();
                    }
                } else {
                    body.push(' ');
                }
                body.push_str(t.trim_start_matches('*'));
                self.y = l.y;
                self.x = l.x;
                return;
            } else if body.ends_with('-') && (preserve_hyphens || t.starts_with(char::is_lowercase))
            {
                if !preserve_hyphens {
                    body.pop();
                }
            } else if body.ends_with('/') && t.starts_with(char::is_lowercase) {
                // Pronouns can wrap across a line boundary.
            } else if !body.ends_with(char::is_whitespace) {
                body.push(' ')
            }
            if let Some((lead, rest)) = t.split_once(": ")
                && matches!(
                    lead,
                    "Characteristics"
                        | "Goal"
                        | "Appearance"
                        | "Tactics"
                        | "Motivation"
                        | "Success"
                        | "Failure"
                )
            {
                body.push_str(&format!("**{lead}:** {rest}"))
            } else {
                body.push_str(t)
            }
        }
        self.y = l.y;
        self.x = l.x;
    }
}
pub fn module_dir(title: &str, s: &Settings) -> String {
    if s.collection && title != s.title {
        format!("{}/{}", safe(&s.title), safe(title))
    } else {
        safe(title)
    }
}

pub fn build(title: &str, pages: &[(u32, Vec<Line>)], s: &Settings) -> Vec<Note> {
    let root = module_dir(title, s);
    let introduction = s.collection && title == s.title;
    let mut notes = vec![Note::new(
        title,
        if introduction {
            "introduction"
        } else {
            "module"
        },
        format!("{root}/{}", safe(title)),
        0,
        0,
        pages[0].0,
    )];
    let mut parent = 0;
    let mut ch = 0;
    let mut count = 0;
    let mut current = 0;
    for (p, lines) in pages {
        let p = *p;
        let mut f = Flow::default();
        let has_map = lines.iter().any(|l| CAPTION.is_match(&l.text));
        let map_only = s.map_pages.contains(&p);

        let appendix = s.adversaries.contains(&p)
            || s.adversaries.len() == 2 && (s.adversaries[0]..=s.adversaries[1]).contains(&p);
        if let Some(titles) = s.source_page_notes.get(&p) {
            if let Some(heading) = lines.iter().find(|line| line.size == 23.) {
                let name = &heading.text;
                let dir = safe(name);
                parent = notes.len();
                current = parent;
                count = 0;
                notes.push(Note::new(
                    name,
                    "appendix",
                    format!("{root}/{dir}/{dir}"),
                    0,
                    ch,
                    p,
                ));
            }
            for name in titles {
                let path = format!("{root}/Handouts/{}", safe(name));
                let j = if let Some(j) = notes.iter().position(|n| n.path == path) {
                    j
                } else {
                    let j = notes.len();
                    notes.push(Note::new(name, "handout", path, parent, 0, p));
                    j
                };
                notes[j].end = p;
                notes[j].body.push_str(&format!(
                    "\n![[{}/{}.pdf#page={p}]]\n",
                    s.obsidian
                        .pdf_dir()
                        .display()
                        .to_string()
                        .replace('\\', "/"),
                    s.title
                ));
            }
            continue;
        }
        let mut mechanics = appendix && !lines.iter().any(|l| l.size == 23.);
        let mut tactics = None::<(f64, f64)>;
        for l in lines {
            let t = l.text.as_str();
            if map_only {
                notes[current].end = p;
                continue;
            }
            if has_map
                && !s.map_pages.is_empty()
                && ((8.95..9.49).contains(&l.size)
                    || (9.95..10.9).contains(&l.size)
                    || (11.3..11.7).contains(&l.size)
                    || (12.5..12.7).contains(&l.size)
                    || t == "N")
            {
                continue;
            }
            if l.size == 12. && t.starts_with(char::is_lowercase) && !t.starts_with("and ") {
                if matches!(t, "success" | "failure" | "action" | "inaction") {
                    notes[current].body.push_str(&format!("\n- {t}\n"))
                }
                continue;
            }
            let role = s.headings.get(t).map(String::as_str).unwrap_or("");
            if role == "ignore" || CAPTION.is_match(t) || t.starts_with("1 square") {
                continue;
            }
            if l.size == 23. || matches!(role, "chapter" | "appendix") {
                if t == title || (introduction && t == "Introduction") {
                    continue;
                }
                let kind = if appendix || s.is_item_page(p) || role == "appendix" {
                    "appendix"
                } else if t == "Introduction" {
                    "introduction"
                } else {
                    "chapter"
                };
                if kind == "chapter" {
                    ch += 1
                }
                let dir = if kind == "appendix" {
                    safe(t)
                } else {
                    format!("{ch:02} - {}", safe(t))
                };
                parent = notes.len();
                current = parent;
                count = 0;
                notes.push(Note::new(t, kind, format!("{root}/{dir}/{dir}"), 0, ch, p));
                continue;
            }
            if appendix {
                if matches!(t, "[Complication]" | "[Opportunity]") {
                    continue;
                }
                // Statblocks may wrap into the other column beneath the
                // biography. Only the boxed tactics sidebar belongs in prose.
                if l.size == 11. && t.ends_with("Tactics") {
                    tactics = Some((l.x, l.y));
                } else if let Some((left, y)) = tactics
                    && l.size == 9.5
                    && (l.x - left).abs() < 16.
                    && (0. ..=20.).contains(&(l.y - y))
                {
                    tactics = Some((left, l.y));
                } else {
                    tactics = None;
                }
                let narrative = l
                    .fonts
                    .first()
                    .is_some_and(|(_, font)| font.starts_with("Plantin"));
                if l.size == 16. && narrative {
                    notes[current].heading(t, 3);
                    mechanics = false;
                    continue;
                }
                if l.size == 12.
                    || tactics.is_none()
                        && !narrative
                        && !l.fonts.is_empty()
                        && !matches!(l.size, 16. | 18. | 23.)
                {
                    continue;
                }
                if l.size == 18. {
                    mechanics = false
                } else if l.size == 16. || t.starts_with("Tier ") {
                    mechanics = true
                }
                if mechanics && tactics.is_none() {
                    continue;
                }
            }
            let kind = if s.characters.contains(&p) && l.size == 16. {
                "character"
            } else if s.minor.contains(&p)
                && l.size == 8.5
                && l.x < 90.
                && t.split(" | ").count() == 5
                && !t.starts_with("Name")
            {
                "minor"
            } else if s.is_item_page(p) && (l.size == 13.5 || role == "item") {
                "item"
            } else if role == "scene"
                || role.is_empty()
                    && l.size == s.scene_size
                    && !matches!(t, "Chapter Background" | "Running This Chapter")
                    && !appendix
            {
                "scene"
            } else {
                ""
            };
            if !kind.is_empty() {
                let mut name = t;
                let path = match kind {
                    "minor" | "character" => {
                        if kind == "minor" {
                            name = t.split(" | ").next().unwrap()
                        }
                        format!("{root}/Characters/{}", safe(name))
                    }
                    "item" => format!("{root}/Items/{}", safe(t)),
                    _ => {
                        count += 1;
                        format!(
                            "{}/{count:02} - {}",
                            notes[parent].path.rsplit_once('/').unwrap().0,
                            safe(t)
                        )
                    }
                };
                let mut n = Note::new(
                    name,
                    if kind == "minor" { "character" } else { kind },
                    path,
                    parent,
                    ch,
                    p,
                );
                if kind == "scene" {
                    n.num = count;
                    if matches!(notes[parent].kind, "introduction" | "appendix") {
                        n.kind = "section";
                        if notes[parent].kind == "appendix" {
                            n.ch = 0;
                            n.num = 0;
                        }
                    }
                }
                if kind == "character" {
                    let ancestor = if notes[current].kind == "character" {
                        notes[current].parent
                    } else {
                        current
                    };
                    if matches!(notes[ancestor].kind, "section" | "scene") {
                        n.parent = ancestor;
                    }
                }
                if kind == "minor" {
                    n.body = t.replace(" | ", " · ");
                    notes.push(n);
                } else {
                    current = notes.len();
                    notes.push(n);
                    f = Flow::default();
                    continue;
                }
            }
            let n = &mut notes[current];
            n.end = p;
            // Preserve hanging indents before Flow merges trait paragraphs.
            if n.kind == "item" {
                n.item.get_or_insert_with(Default::default).push(l);
                continue;
            }
            if l.size == 18. && appendix {
                n.heading(t, 2);
                continue;
            }
            f.push(n, l, s.preserve_line_hyphens);
        }
    }
    for i in (1..notes.len()).rev() {
        let j = notes[i].parent;
        notes[j].end = notes[j].end.max(notes[i].end)
    }
    for note in &mut notes {
        qualify_repeated_headings(note);
    }
    notes
}

fn qualify_repeated_headings(note: &mut Note) {
    use std::collections::BTreeMap;
    let lines: Vec<_> = note.body.lines().collect();
    let headings: Vec<_> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| {
            let title = line.trim_start_matches('#');
            let depth = line.len() - title.len();
            title
                .strip_prefix(' ')
                .filter(|_| depth > 0)
                .map(|title| (i, depth, title))
        })
        .collect();
    let mut groups = BTreeMap::<&str, Vec<usize>>::new();
    for (i, (_, _, title)) in headings.iter().enumerate() {
        groups.entry(title).or_default().push(i);
    }
    let mut occupied: BTreeSet<_> = headings
        .iter()
        .map(|(_, _, title)| title.to_string())
        .collect();
    let mut replacements = BTreeMap::new();
    let mut ancestors: Vec<(usize, &str)> = Vec::new();
    for &(line, depth, title) in &headings {
        ancestors.retain(|(level, _)| *level < depth);
        let matches = &groups[title];
        let canonical = matches.iter().filter(|&&j| headings[j].1 <= depth).count() == 1;
        if matches.len() > 1 && !canonical {
            let table = lines[line + 1..]
                .iter()
                .find(|line| !line.trim().is_empty())
                .is_some_and(|line| line.starts_with('|'));
            let context = if table {
                "Table"
            } else {
                ancestors
                    .iter()
                    .rev()
                    .find(|(_, parent)| *parent != title)
                    .map_or(note.name.as_str(), |(_, parent)| *parent)
            };
            let base = format!("{title} ({context})");
            let mut unique = base.clone();
            let mut ordinal = 2;
            while !occupied.insert(unique.clone()) {
                unique = format!("{base} {ordinal}");
                ordinal += 1;
            }
            note.heading_aliases
                .push((title.to_owned(), unique.clone(), context.to_owned()));
            replacements.insert(line, unique);
        }
        ancestors.push((depth, title));
    }
    if replacements.is_empty() {
        return;
    }
    note.heads = headings
        .iter()
        .map(|(line, _, title)| {
            replacements
                .get(line)
                .cloned()
                .unwrap_or_else(|| title.to_string())
        })
        .collect();
    let mut body = String::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(title) = replacements.get(&i) {
            body.push_str(&format!(
                "{} {title}",
                line.split_whitespace().next().unwrap()
            ));
        } else {
            body.push_str(line);
        }
        body.push('\n');
    }
    note.body = body;
}

#[test]
fn reviewed_art_and_event_regions_preserve_surrounding_prose() {
    use super::config::EventTrack;
    let mut settings = Settings::default();
    settings.columns = 2;
    settings.map_regions.insert(7, [0., 0., 612., 300.]);
    settings.event_tracks.insert(
        7,
        EventTrack {
            bounds: [310., 400., 570., 575.],
            name: "A Test Event".into(),
            slot: "Opportunity".into(),
            count: 4,
        },
    );
    let line = |x, y, size, text: &str| Line {
        x,
        y,
        size,
        text: text.into(),
        ..Default::default()
    };
    let mut lines = vec![
        line(100., 100., 18., "Map Label"),
        line(57., 350., 9.5, "Narrative text."),
        line(318., 390., 16., "Event Rules"),
        line(420., 430., 10.2, "EVENT"),
        line(318., 600., 9.5, "After the card."),
    ];
    let mut warnings = vec![];
    order(&mut lines, 7, &settings, 612., 792., &mut warnings);
    assert!(warnings.is_empty());
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0].text, "Narrative text.");
    assert_eq!(lines[1].text, "Event Rules");
    assert!(lines[2].block);
    assert_eq!(lines[2].text.matches("- [ ] Opportunity").count(), 4);
    assert_eq!(lines[3].text, "After the card.");
}

#[test]
fn source_handout_spanning_two_pages_has_one_destination() {
    let mut settings = Settings {
        title: "Example Adventure".into(),
        scene_size: 18.,
        ..Default::default()
    };
    settings
        .source_page_notes
        .insert(2, vec!["Newspaper".into(), "Letter".into()]);
    settings
        .source_page_notes
        .insert(3, vec!["Newspaper".into()]);
    let heading = Line {
        size: 23.,
        text: "Handouts".into(),
        ..Default::default()
    };
    let pages = vec![(1, vec![]), (2, vec![heading]), (3, vec![])];
    let notes = build(&settings.title, &pages, &settings);
    let newspaper = notes.iter().find(|n| n.name == "Newspaper").unwrap();
    assert_eq!(newspaper.kind, "handout");
    assert_eq!(newspaper.end, 3);
    assert!(newspaper.body.contains("Example Adventure.pdf#page=2"));
    assert!(newspaper.body.contains("Example Adventure.pdf#page=3"));
    assert_eq!(notes.iter().filter(|n| n.name == "Newspaper").count(), 1);
}

#[test]
fn repeated_headings_are_qualified_by_their_owning_section() {
    let mut note = Note::new("Example", "scene", "Example".into(), 0, 1, 1);
    note.heading("Room One", 2);
    note.heading("Aftermath", 3);
    note.heading("Room Two", 2);
    note.heading("Aftermath", 3);
    note.heading("Rewards", 2);
    note.heading("Rewards", 4);
    note.body
        .push_str("| Item | Count |\n| --- | --- |\n| Box | 1 |\n");
    qualify_repeated_headings(&mut note);
    assert!(note.body.contains("### Aftermath (Room One)"));
    assert!(note.body.contains("### Aftermath (Room Two)"));
    assert!(note.body.contains("## Rewards\n"));
    assert!(note.body.contains("#### Rewards (Table)"));
}

#[test]
fn bottom_diagram_keeps_columns_and_outcomes_separate() {
    let spec = super::config::Flowchart {
        top: 500.,
        nodes: vec![[0., 500., 300., 780.], [301., 500., 600., 780.]],
        edges: vec![[0, 1]],
    };
    let line = |x, y, text: &str| Line {
        x,
        y,
        text: text.into(),
        ..Default::default()
    };
    let mut lines = vec![
        line(10., 100., "Prose"),
        line(320., 761., "Success"),
        line(10., 530., "Start"),
        line(320., 530., "Finish"),
        line(10., 550., "Find clues"),
    ];
    let mut warnings = vec![];
    let chart = bottom_chart(&mut lines, &spec, 1, &mut warnings);
    assert!(warnings.is_empty());
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "Prose");
    assert!(chart.block && chart.text.contains("Start<br/>Find clues"));
    assert!(chart.text.contains("Finish<br/>Success"));
    assert!(chart.text.contains("N0 --> N1"));
}
