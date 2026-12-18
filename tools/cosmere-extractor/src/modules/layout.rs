use super::{Line, config::Settings};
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
    pub maps: BTreeSet<String>,
    pub pics: Vec<String>,
    pub related_modules: Vec<String>,
}
pub fn safe(t: &str) -> String {
    let s = t
        .replace(
            [
                '\\', '/', ':', '?', '*', '"', '<', '>', '|', '#', '[', ']', '^',
            ],
            " ",
        )
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let s = s.trim_matches(['.', ' ']);
    let base = s.split('.').next().unwrap_or_default().to_uppercase();
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && base.ends_with(|c: char| c.is_ascii_digit())
    {
        return format!("_{s}");
    }
    if s.is_empty() {
        "Untitled".into()
    } else {
        s.chars().take(110).collect()
    }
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
pub fn normalize(t: &str) -> String {
    t.replace('\0', " ")
        .replace('\u{ad}', "-")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" .", ".")
        .replace(" ,", ",")
        .replace("ﬁ", "fi")
        .replace("ﬂ", "fl")
}
// Combine wrapped cells by baseline, using glyph positions for adjacent
// columns that the PDF text reader emitted as a single line.
fn wide_table(lines: &mut Vec<Line>, boundaries: &[f64]) {
    let mut cells: Vec<String> = vec![String::new(); boundaries.len() + 1];
    let mut first: Option<Line> = None;
    let mut previous = 0.;
    let mut rows = vec![];
    let flush = |mut line: Line, cells: &mut [String]| {
        line.text = cells.join(" | ");
        cells.fill(String::new());
        line
    };
    for line in lines.drain(..) {
        if (line.size != 8.5 || line.y - previous > 13.5)
            && let Some(start) = first.take()
        {
            rows.push(flush(start, &mut cells));
        }
        if line.size != 8.5 {
            rows.push(line);
            continue;
        }
        previous = line.y;
        let mut col = boundaries.partition_point(|x| *x <= line.x);
        let mut start = 0;
        let mut add = |col: usize, part: &str| {
            let part = normalize(part);
            let cell = &mut cells[col];
            if !cell.is_empty() && !cell.ends_with('-') {
                cell.push(' ');
            }
            cell.push_str(&part);
        };
        for &(offset, x) in &line.cells {
            if col < boundaries.len() && x >= boundaries[col] && offset > start {
                add(col, &line.text[start..offset]);
                start = offset;
                col += 1;
            }
        }
        if start == 0 && line.fonts.iter().any(|(_, f)| f.contains("Italic")) {
            add(col, &styled(&line));
        } else {
            add(col, &line.text[start..]);
        }
        first.get_or_insert(line);
    }
    if let Some(start) = first {
        rows.push(flush(start, &mut cells));
    }
    *lines = rows;
}

fn styled(line: &Line) -> String {
    let mut result = String::new();
    for (i, (start, font)) in line.fonts.iter().enumerate() {
        let end = line.fonts.get(i + 1).map_or(line.text.len(), |r| r.0);
        let part = &line.text[*start..end];
        let marker = match (font.contains("Bold"), font.contains("Italic")) {
            (true, true) => "***",
            (true, false) => "**",
            (false, true) => "*",
            _ => "",
        };
        let word = part.trim();
        if marker.is_empty() || !word.contains(char::is_alphanumeric) {
            result.push_str(part);
        } else {
            let from = part.len() - part.trim_start().len();
            result.push_str(&part[..from]);
            result.push_str(marker);
            result.push_str(word);
            result.push_str(marker);
            result.push_str(&part[from + word.len()..]);
        }
    }
    result
}

fn event_cards(lines: &mut Vec<Line>) {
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

pub fn order(
    lines: &mut Vec<Line>,
    p: u32,
    s: &Settings,
    width: f64,
    height: f64,
    w: &mut Vec<String>,
) {
    let cols = *s.page_columns.get(&p).unwrap_or(&s.columns);
    lines.retain(|l| {
        l.size.is_finite()
            && l.y > height * 0.05
            && l.y < height * 0.945
            && l.x > 0.
            && l.x < width
            && !l.text.trim().is_empty()
    });
    lines.retain(|l| {
        !l.fonts.first().is_some_and(|(_, font)| {
            font == "EmilyAustin"
                || ((11.9..12.2).contains(&l.size)
                    && font == "LaskiSans-SemiBold"
                    && !CAPTION.is_match(&l.text))
        })
    });
    // Read prose down each column. Only explicitly full-width tables
    // share baselines across the gutter.
    let full = s.tables.contains(&p);
    lines.sort_by_key(|l| {
        (
            !full && cols == 2 && l.x >= width * 0.502,
            l.y.round() as i32,
            l.x as i32,
        )
    });
    if let Some(bounds) = s.table_columns.get(&p) {
        let mut table = Vec::new();
        lines.retain(|l| {
            if l.size != 8.5 {
                return true;
            }
            table.push(l.clone());
            false
        });
        table.sort_by_key(|l| (l.y.round() as i32, l.x as i32));
        wide_table(&mut table, bounds);
        lines.extend(table);
    } else {
        // Narrow tables can share a page with an unrelated results table.
        let mut i = 0;
        while i < lines.len() {
            let l = &lines[i];
            let bounds = match l.text.trim() {
                t if t.starts_with("d4 ") => vec![l.x + 15.],
                "Damage Ship State" => vec![l.x + 35., l.x + 157.],
                "Object" if l.size == 8.5 => vec![l.x + 193.],
                _ => {
                    i += 1;
                    continue;
                }
            };
            let mut end = i + 1;
            while end < lines.len()
                && lines[end].size == 8.5
                && (0.0..=20.).contains(&(lines[end].y - lines[end - 1].y))
            {
                end += 1;
            }
            let mut table = lines.drain(i..end).collect();
            wide_table(&mut table, &bounds);
            let count = table.len();
            lines.splice(i..i, table);
            i += count;
        }
    }
    for l in lines.iter_mut() {
        if (9.1..9.5).contains(&l.size)
            && l.fonts
                .first()
                .is_some_and(|(_, f)| f.starts_with("Plantin") || f == "LaskiSans-Regular")
        {
            l.size = 9.5;
        }
        l.paragraph = l.text.starts_with(' ');
        if (l.size == 9.5
            || l.text.trim_start().starts_with('◆')
            || l.size == 8.5
                && s.minor.contains(&p)
                && l.fonts.iter().any(|(_, f)| f.contains("Italic")))
            && !l.fonts.is_empty()
            && p != s.items
            && !(s.adversaries.len() == 2 && (s.adversaries[0]..=s.adversaries[1]).contains(&p))
        {
            l.text = styled(l);
        }
        l.text = normalize(&l.text);
        if let Some(fixes) = s.corrections.get(&p) {
            for (k, v) in fixes {
                l.text = l.text.replace(k, v)
            }
        }
        for (k, v) in &s.symbols {
            l.text = l.text.replace(k, v)
        }
        if l.text.contains(['\u{fffd}', '\u{e000}'])
            || l.text
                .chars()
                .any(|c| ('\u{e000}'..='\u{f8ff}').contains(&c))
        {
            for c in l
                .text
                .clone()
                .chars()
                .filter(|c| *c == '\u{fffd}' || ('\u{e000}'..='\u{f8ff}').contains(c))
            {
                let key = format!("U+{:04X}", c as u32);
                let text = s.symbols.get(&key).cloned().unwrap_or_else(|| {
                    w.push(format!(
                        "PDF {p} at {:.0},{:.0} unknown symbol {key}",
                        l.x, l.y
                    ));
                    format!("[Unknown Symbol {key}]")
                });
                l.text = l.text.replace(c, &text);
            }
        }
    }
    lines.sort_by_key(|l| {
        (
            if l.size == 23. {
                0
            } else if !full && cols == 2 && l.x >= width * 0.502 {
                2
            } else {
                1
            },
            l.y.round() as i32,
            l.x as i32,
        )
    });
    // Two parallel lists under one title follow both introductory columns.
    if lines
        .iter()
        .filter(|l| l.size == 8.5 && l.text == "Pronunciation")
        .count()
        == 2
    {
        lines.sort_by_key(|l| l.size == 8.5 || (l.size == 12. && l.text == "Pronunciation Guide"));
        let mut right = false;
        lines.retain(|l| {
            if l.size == 8.5 && l.text == "Name" && l.x > width / 2. {
                right = true;
            }
            !(right && l.size == 8.5 && matches!(l.text.as_str(), "Name" | "Pronunciation"))
        });
    }
    let cap = lines.iter().find(|l| l.size > 45.).map(|l| l.text.clone());
    lines.retain(|l| {
        l.size < 40.
            && l.size != 20.5
            && !l.text.is_empty()
            && !(l.y < 85.
                && l.size == 16.
                && (l.text.starts_with("chapter ") || l.text.starts_with("appendix ")))
    });
    if let Some(c) = cap
        && let Some(l) = lines.iter_mut().find(|l| l.size == 9.5 && l.x < 150.)
    {
        if c == "A" && l.text.starts_with(['p', 's']) {
            l.text.insert(0, ' ')
        }
        l.text.insert_str(0, &c)
    }
    if s.minor.contains(&p) {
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
    event_cards(lines);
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
    let mut merged: Vec<Line> = vec![];
    for l in lines.drain(..) {
        if let Some(last) = merged.last_mut() {
            if !last.block
                && !l.block
                && (last.y - l.y).abs() < 1.5
                && last.size == l.size
                && l.x > last.x
                && (full || l.size == 8.5 || l.x - last.end < 22.)
            {
                last.text.push_str(if l.size == 8.5 { " | " } else { " " });
                last.text.push_str(&l.text);
                last.end = l.end;
                continue;
            }
            if last.size == l.size
                && matches!(l.size, 11. | 12. | 13.5 | 16. | 18.)
                && (l.y - last.y).abs() < l.size + 4.
                && (l.x - last.x).abs() < 12.
            {
                last.text.push(' ');
                last.text.push_str(&l.text);
                last.y = l.y;
                continue;
            }
        }
        merged.push(l)
    }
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
    fn push(&mut self, n: &mut Note, l: &Line) {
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
                    body.pop();
                } else {
                    body.push(' ');
                }
                body.push_str(t.trim_start_matches('*'));
                self.y = l.y;
                self.x = l.x;
                return;
            } else if body.ends_with('-') && t.starts_with(char::is_lowercase) {
                body.pop();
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
        let map_only = has_map && s.map_pages.contains(&p);

        let appendix = s.adversaries.contains(&p)
            || s.adversaries.len() == 2 && (s.adversaries[0]..=s.adversaries[1]).contains(&p);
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
            if l.size == 23. || role == "chapter" {
                if t == title || (introduction && t == "Introduction") {
                    continue;
                }
                let kind = if appendix || p == s.items {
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
                && t.contains(" | ")
                && !t.starts_with("Name")
            {
                "minor"
            } else if p == s.items && l.size == 13.5 {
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
                    if notes[parent].kind == "introduction" {
                        n.kind = "section"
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
            f.push(n, l);
        }
    }
    for i in (1..notes.len()).rev() {
        let j = notes[i].parent;
        notes[j].end = notes[j].end.max(notes[i].end)
    }
    notes
}
