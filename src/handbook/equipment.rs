use super::*;

// Ignore quantities in table labels, but keep variant names distinct.
fn label(title: &str) -> (String, String) {
    let (name, suffix) = title.split_once(" (").unwrap_or((title, ""));
    let variant = suffix.trim_end_matches(')').split(',').next().unwrap();
    (key(name), key(variant))
}

fn applies(title: &str, description: &str) -> bool {
    let (name, variant) = label(title);
    let (topic, qualifier) = label(description);
    topic == name && (qualifier.is_empty() || qualifier == variant)
}

// The descriptions can precede or follow the table and can span paragraphs.
// Resolve them against rows in this section only, never a similarly named
// weapon or armor in another table.
pub(super) fn collect(parent: &mut Entry) -> Vec<Entry> {
    let mut items = std::mem::take(&mut parent.items);
    if !items.iter().any(|item| item.basic) {
        return items;
    }
    let mut descriptions = BTreeMap::<String, Vec<&str>>::new();
    let mut current = None;
    let mut retained = vec![];
    for paragraph in parent
        .body
        .split("\n\n")
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        if paragraph.starts_with('#') || paragraph.starts_with("| Name |") {
            current = None;
        } else if let Some((heading, _)) = paragraph
            .strip_prefix("**")
            .and_then(|s| s.split_once(".**"))
        {
            let name = heading.replace('*', "");
            current = items
                .iter()
                .any(|item| item.basic && applies(&item.title, &name))
                .then_some(name);
        }
        if let Some(name) = &current {
            descriptions
                .entry(name.clone())
                .or_default()
                .push(paragraph)
        } else {
            retained.push(paragraph)
        }
    }
    items.retain_mut(|item| {
        if !item.basic {
            return true;
        }
        let Some((name, paragraphs)) = descriptions
            .iter()
            .filter(|(name, _)| applies(&item.title, name))
            .max_by_key(|(name, _)| name.len())
        else {
            return false;
        };
        let desc = paragraphs.join(" ").replace('*', "");
        let value = yaml_serde::to_string(&desc).expect("plain description");
        item.body = item.body.replace(
            "description: ''",
            &format!("description: {}", value.trim_end()),
        );
        item.body += "\n\n";
        item.body += &paragraphs.join("\n\n");
        if let Some(&page) = parent.description_pages.get(name) {
            item.description_page = Some(page);
            item.end = item.end.max(page);
        }
        true
    });
    let mut body = retained.join("\n\n");
    // The two columns on the printed page are halves of one price list.
    let header = "| Name | Weight | Price |\n| --- | --- | --- |\n";
    if let Some((first, second)) = body.split_once(header)
        && let Some((left, right)) = second.split_once(header)
    {
        let (rows, footnotes): (Vec<_>, Vec<_>) = left.lines().partition(|l| l.starts_with("| "));
        body = format!(
            "{first}{header}{}\n{}\n\n{}",
            rows.join("\n"),
            right.trim(),
            footnotes.join("\n").trim()
        );
    }
    parent.body = body;
    items
}

pub(super) fn link_rows(text: &str, targets: &BTreeMap<String, String>) -> String {
    let mut in_table = false;
    text.split('\n')
        .map(|line| {
            if !line.starts_with("| ") {
                in_table = false;
            }
            if let Some(header) = line.strip_prefix("| ").and_then(|s| s.strip_suffix(" |"))
                && super::parse::equipment_header(header)
            {
                in_table = true;
                return line.to_owned();
            }
            if in_table
                && let Some((cell, rest)) = line[2..].split_once(" | ")
                && let Some(target) = targets.get(cell.trim_end_matches('*').trim())
            {
                return format!(
                    "| {}{} | {rest}",
                    target.replace('|', "\\|"),
                    if cell.ends_with('*') { "*" } else { "" }
                );
            }
            line.to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn only_described_basic_rows_become_notes() {
    let mut section = Entry::new("Supplies", "section", 1, 1, "");
    section.body = "**Signal** **Bell.** Ring it.\n\n**Dye** **(blue).** Mix it.".into();
    for title in [
        "Signal bell",
        "Dye (blue, 2 doses)",
        "Dye (red, 1 dose)",
        "Cloth",
    ] {
        let mut item = Entry::new(title, "item", 1, 1, "");
        item.basic = true;
        section.items.push(item);
    }
    let items = collect(&mut section);
    assert_eq!(items.len(), 2);
    assert!(items[0].body.contains("Ring it."));
    assert_eq!(items[1].title, "Dye (blue, 2 doses)");
}
