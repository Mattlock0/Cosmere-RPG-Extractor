pub mod errata;
pub mod errata_site;
pub mod handbook;
pub mod progress;
pub mod shared;
use shared::pdf;
pub mod modules;
#[cfg(all(test, copyrighted))]
mod test_copyrighted;

use derive_more::{Display, Error};
pub use pdf::extract_pages;
#[cfg(feature = "rayon")]
pub use pdf::extract_pages_rayon;

#[path = "statblocks/structure.rs"]
pub mod structure;

#[path = "statblocks/text.rs"]
mod text;
pub use text::parse_page;

pub use crate::structure::Beast;

pub mod pages {
    pub fn resolve(s: &str) -> &str {
        match s {
            "stormlight-worldguide" => STORMLIGHT_WORLDGUIDE,
            "stonewalkers" => STONEWALKERS,
            o => o,
        }
    }
    pub const STORMLIGHT_WORLDGUIDE: &str = "191-269";
    pub const STONEWALKERS: &str = "136-170";
}

impl Beast {
    pub fn to_yaml(&self) -> String {
        yaml_serde::to_string(self).unwrap()
    }

    fn into_obsidian_yaml(self) -> String {
        format!(
            "layout: Cosmere RPG Adversary\n{}",
            self.update_for_obsidian().to_yaml()
        )
    }

    pub fn into_obsidian_frontmatter(self) -> String {
        format!("---\nstatblock: true\n{}\n---\n", self.into_obsidian_yaml())
    }

    pub fn into_obsidian_inline(self) -> String {
        // The YAML serializer already ends the last field with a newline.
        format!(
            "---\nstatblock: inline\n---\n```statblock\n{}```\n",
            self.into_obsidian_yaml()
        )
    }
}

#[test]
fn inline_statblock_wraps_the_obsidian_fields() {
    let mut entries = parse_page(
        "Scout
Tier 1 Rival – Medium Humanoid
 Physical Cognitive Spiritual
 str def spd int def wil awa def pre
 1 14 3 0 11 1 3 16 3

Health: 18 (14–22) Focus: 2 Investiture: 0
Movement: 30 ft.
Senses: 20 ft. (sight)

actions

▶ Watch. Look \nclosely.",
    );
    let scout = entries.pop().unwrap();
    assert!(scout.to_yaml().contains("name: Scout"));
    assert!(
        scout
            .clone()
            .into_obsidian_frontmatter()
            .starts_with("---\nstatblock: true\nlayout: Cosmere RPG Adversary\n")
    );
    let inline = scout.into_obsidian_inline();
    assert!(inline.starts_with(
        "---\nstatblock: inline\n---\n```statblock\nlayout: Cosmere RPG Adversary\nname: Scout\n"
    ));
    assert!(
        inline.ends_with("  desc: Look closely.\nopportunity: null\ncomplication: null\n```\n")
    );
}

/// Contains the offending portion of the string that was expected to be a u32
#[derive(Error, Display, Debug)]
#[display("Expected unsigned integer, found: {_0}")]
#[error(ignore)]
pub struct ParsePageError(pub String);
pub fn parse_pages(s: &str) -> Result<impl Iterator<Item = u32>, ParsePageError> {
    Ok(pages::resolve(s)
        .split(',')
        .map(|s| s.split_once('-').unwrap_or((s, s)))
        .map(|(f, t)| {
            let f: u32 = f
                .trim()
                .parse()
                .map_err(|_| ParsePageError(f.trim().to_string()))?;
            let t: u32 = t
                .trim()
                .parse()
                .map_err(|_| ParsePageError(t.trim().to_string()))?;
            Ok(if f > t { t..=f } else { f..=t })
        })
        .collect::<Result<Vec<_>, ParsePageError>>()?
        .into_iter()
        .flatten())
}

#[test]
fn preset_ranges() {
    for (name, start, end) in [
        ("stonewalkers", 136, 170),
        ("stormlight-worldguide", 191, 269),
    ] {
        assert!(parse_pages(name).unwrap().eq(start..=end));
    }
    assert!(parse_pages("1-3,5").unwrap().eq([1, 2, 3, 5]));
}
pub mod statblocks;
