use super::*;
use regex::Regex;
use std::sync::LazyLock;

pub(super) fn organize(notes: &mut [Entry]) {
    // Inline surge diagrams can come before the path introduction on a page.
    for i in 1..notes.len() {
        if notes[i - 1].kind == "tree"
            && notes[i].kind == "path"
            && notes[i - 1].path == notes[i].path
        {
            notes.swap(i - 1, i);
        }
    }
    let mut attribute = None;
    for n in notes {
        if n.kind == "chapter" {
            attribute = None;
        }
        if n.kind == "section" {
            if matches!(
                n.title.as_str(),
                "Strength" | "Speed" | "Intellect" | "Willpower" | "Awareness" | "Presence"
            ) {
                attribute = Some(n.title.clone());
            } else if n.title == "Affected Statistics"
                && let Some(a) = &attribute
            {
                n.title = format!("{a} — Affected Statistics");
            }
        }
        if n.kind != "path" {
            continue;
        }
        let body = n.body.trim();
        for label in ["Heroic Path", "Radiant Path", "Radiant Order"] {
            if let Some(rest) = body.strip_prefix(label) {
                n.body = format!("**{label}**\n\n{}", rest.trim_start());
                break;
            }
        }
        if let Some((attr, rest)) = n
            .body
            .trim()
            .strip_prefix("### ")
            .and_then(|t| t.split_once('\n'))
            && matches!(
                attr,
                "speed" | "strength" | "intellect" | "willpower" | "awareness" | "presence"
            )
        {
            n.body = format!(
                "**Attribute:** {}{}\n\n{}",
                attr[..1].to_uppercase(),
                &attr[1..],
                rest.trim_start()
            );
        }
    }
}

pub(super) fn lists(s: &str) -> String {
    static STEP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" \*\*(\d+)\.\*\* ").unwrap());
    s.split("\n\n")
        .map(|p| {
            if p.contains(" **1.** ") && p.contains(" **2.** ") {
                return STEP
                    .replace_all(p, "\n$1. ")
                    .replacen("\n1. ", "\n\n1. ", 1);
            }
            if let Some(item) = p.strip_prefix('◆') {
                return format!("- {}", item.trim_start());
            }
            p.to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

// The PDF prints each domain above three values. Only consume a complete
// array, leaving the following Health paragraph outside the table.
pub(super) fn format_body(text: &str) -> String {
    static ARRAY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"\*\*Physical\*\*\s+\*\*Cognitive\*\*\s+\*\*Spiritual\*\*\s+str def spd int def wil awa def pre\s+((?:-?\d+ ){9})"
    ).unwrap()
    });
    ARRAY
        .replace_all(text, |c: &regex::Captures| {
            let mut table = String::from(
                "| Domain | Attribute | Defense | Attribute |\n| --- | --- | --- | --- |\n",
            );
            let values: Vec<_> = c[1].split_whitespace().collect();
            let domains = [
                ("Physical", "STR", "SPD"),
                ("Cognitive", "INT", "WIL"),
                ("Spiritual", "AWA", "PRE"),
            ];
            for ((domain, left, right), v) in domains.into_iter().zip(values.chunks_exact(3)) {
                table += &format!(
                    "| {domain} | {left} {} | {} | {right} {} |\n",
                    v[0], v[1], v[2]
                );
            }
            table.push('\n');
            table
        })
        .replace("] ,", "],")
        .replace("] .", "].")
        .replace("] )", "])")
        .replace("( [", "([")
}

#[test]
fn keep_single_numbers_and_convert_sequences() {
    assert_eq!(lists("Roll **1.** Once"), "Roll **1.** Once");
    assert_eq!(
        lists("Steps: **1.** Go **2.** Stop"),
        "Steps:\n\n1. Go\n2. Stop"
    );
    assert_eq!(lists("◆ First"), "- First");
}
