use crate::modules::{Line, config::Settings, layout::CAPTION};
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
        line.text = cells
            .iter()
            .map(|v| if v.is_empty() { "&#160;" } else { v.as_str() })
            .collect::<Vec<_>>()
            .join(" | ");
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
            let part = normalize(part)
                .replace("#COMPLICATION# |", "#COMPLICATION#")
                .replace("#OPPORTUNITY# |", "#OPPORTUNITY#");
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

pub fn prepare(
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
    if let Some(regions) = s.table_regions.get(&p) {
        for region in regions {
            let [left, top, right, bottom] = region.bounds;
            // Era badges may be split into separate glyph runs above a table baseline.
            for line in lines.iter_mut().filter(|line| {
                (left..=right).contains(&line.x)
                    && (top..=bottom).contains(&line.y)
                    && line.size == 9.5
            }) {
                match line.text.trim() {
                    "ra 1" => {
                        line.text = "Era 1".into();
                        line.size = 8.5;
                    }
                    "ra 2" => {
                        line.text = "Era 2".into();
                        line.size = 8.5;
                    }
                    "e" => line.text.clear(),
                    _ => {}
                }
            }
            lines.retain(|line| !line.text.is_empty());
            let (mut table, rest) = lines.drain(..).partition::<Vec<_>, _>(|l| {
                l.size == 8.5 && (left..=right).contains(&l.x) && (top..=bottom).contains(&l.y)
            });
            *lines = rest;
            table.sort_by_key(|l| (l.y.round() as i32, l.x as i32));
            wide_table(&mut table, &region.columns);
            lines.extend(table);
        }
    } else if let Some(bounds) = s.table_columns.get(&p) {
        let (mut table, rest) = lines.drain(..).partition::<Vec<_>, _>(|l| l.size == 8.5);
        *lines = rest;
        table.sort_by_key(|l| (l.y.round() as i32, l.x as i32));
        if s.tier_tables.contains(&p) && bounds.len() >= 2 {
            // A centered tier label spans a group of levels. Align it with
            // the first row of that group before joining wrapped cells.
            let levels: Vec<_> = table
                .iter()
                .filter(|l| {
                    l.x >= bounds[0]
                        && l.x < bounds[1]
                        && l.text.trim().starts_with(|c: char| c.is_ascii_digit())
                })
                .map(|l| l.y)
                .collect();
            let mut start = 0;
            // The final level has one choice spanning the last two columns.
            if let Some(y) = table
                .iter()
                .find(|l| l.x >= bounds[0] && l.x < bounds[1] && l.text.ends_with('+'))
                .map(|l| l.y)
            {
                for line in table
                    .iter_mut()
                    .filter(|l| l.y >= y && l.x >= bounds[bounds.len() - 2])
                {
                    line.cells.clear();
                }
            }
            for tier in table
                .iter_mut()
                .filter(|l| l.x < bounds[0] && l.text.trim().parse::<usize>().is_ok())
            {
                if let Some(y) = levels.get(start) {
                    tier.y = *y;
                }
                start += 5;
            }
            table.sort_by_key(|l| (l.y.round() as i32, l.x as i32));
        }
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
            && !s.is_item_page(p)
            && !(s.adversaries.len() == 2 && (s.adversaries[0]..=s.adversaries[1]).contains(&p))
        {
            l.text = styled(l);
        }
        l.text = normalize(&l.text);
        if let Some(replacement) = s
            .line_corrections
            .get(&p)
            .and_then(|fixes| fixes.get(&l.text))
        {
            l.text = replacement.clone();
        }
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
        if c == "A" && (l.text.starts_with('p') || l.text.starts_with("small ")) {
            l.text.insert(0, ' ')
        }
        l.text.insert_str(0, &c)
    }
}

pub fn merge_lines(lines: &mut Vec<Line>, full: bool) -> Vec<Line> {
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
                && matches!(l.size, 11. | 12. | 13. | 13.5 | 16. | 18.)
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
    merged
}
