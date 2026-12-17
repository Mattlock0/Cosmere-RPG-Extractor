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
            && !l.text.trim().is_empty()
    });
    for l in lines.iter_mut() {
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
    let full = s.tables.contains(&p);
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
    let mut merged: Vec<Line> = vec![];
    for l in lines.drain(..) {
        if let Some(last) = merged.last_mut() {
            if (last.y - l.y).abs() < 1.5
                && last.size == l.size
                && l.x > last.x
                && (full || l.size == 8.5 || l.x - last.end < 22.)
            {
                last.text.push_str(if l.size == 8.5 { " | " } else { " " });
                last.text.push_str(&l.text);
                last.end = l.end;
                continue;
            }
            if last.size == 18.
                && l.size == 18.
                && (l.y - last.y).abs() < 23.
                && (l.x - last.x).abs() < 12.
            {
                last.text.push(' ');
                last.text.push_str(&l.text);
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
                .position(|t| t.chars().filter(|c| c.is_uppercase()).count() >= 2)
                .filter(|&k| k > 0)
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
        if !(0. ..=21.).contains(&gap) || gap > 17. && !self.side {
            if (self.side || self.quote || self.bullet) && !body.ends_with("\n\n") {
                body.push_str("\n\n")
            }
            self.quote = false;
            self.side = false;
            self.bullet = false
        }
        let new_para = gap > 17.
            || (indent > 5. && !self.bullet && !self.side && gap > 10.)
            || (self.side && t.split_once(':').is_some_and(|(a, _)| a.len() < 22));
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
            if read.ends_with(':')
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
        if introduction { "introduction" } else { "module" },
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
        for l in lines {
            let t = l.text.as_str();
            if map_only {
                notes[current].end = p;
                continue;
            }
            if has_map
                && !s.map_pages.is_empty()
                && (matches!(l.size, 9.0 | 10.0 | 10.5 | 11.5 | 12.6) || t == "N")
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
                if l.size == 12. {
                    continue;
                }
                if l.size == 18. {
                    mechanics = false
                } else if l.size == 16. || t.starts_with("Tier ") {
                    mechanics = true
                }
                if mechanics {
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
