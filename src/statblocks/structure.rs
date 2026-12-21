use std::collections::HashMap;

use derive_more::Display;
use derive_more::with_trait::FromStr;
use serde::Serialize;

#[derive(FromStr, Display, PartialEq, Eq, Hash, PartialOrd, Ord, Clone, Copy, Debug, Serialize)]
pub enum Role {
    Minion,
    Rival,
    Boss,
    #[display("Special Companion")]
    #[serde(rename = "Special Companion")]
    SpecialCompanion,
}

#[derive(FromStr, Display, PartialEq, Eq, Hash, PartialOrd, Ord, Clone, Debug, Serialize)]
pub enum Size {
    Small,
    Medium,
    Large,
    Huge,
    Gargantuan,
}

#[derive(PartialEq, Eq, Hash, Clone, Copy, Debug, Serialize)]
pub struct Ranged {
    pub value: u64,
    pub min: u64,
    pub max: u64,
}

#[derive(PartialEq, Eq, Hash, Clone, Debug, Serialize)]
pub struct Attributes {
    pub strength: String,
    pub speed: String,
    pub intellect: String,
    pub willpower: String,
    pub awareness: String,
    pub presence: String,
}

#[derive(PartialEq, Eq, Hash, Clone, Debug, Serialize)]
pub struct Defenses {
    pub physical: String,
    pub cognitive: String,
    pub spiritual: String,
}

#[derive(PartialEq, Eq, Hash, Clone, Debug, Serialize)]
pub struct DescValue<T> {
    pub value: T,
    pub desc: String,
}

#[derive(PartialEq, Eq, Hash, Clone, Debug, Serialize)]
pub struct Movement {
    pub value: u64,
    pub extra: Vec<DescValue<u64>>,
    pub desc: Option<String>,
}

#[derive(PartialEq, Eq, Hash, Clone, Debug, Serialize)]
#[serde(into = "HashMap<String,String>")]
pub struct Skill {
    pub name: String,
    pub value: String,
}

impl From<Skill> for HashMap<String, String> {
    fn from(val: Skill) -> Self {
        HashMap::from([(val.name, val.value)])
    }
}

#[derive(PartialEq, Eq, Hash, Clone, Debug, Serialize)]
pub struct Feature {
    pub name: String,
    pub desc: String,
}

#[derive(Display, PartialEq, Eq, Hash, Clone, Copy, Debug, Serialize)]
pub enum Activation {
    #[display("▶")]
    One,
    #[display("▶▶")]
    Two,
    #[display("▶▶▶")]
    Three,
    #[display("▶▶▶▶")]
    Four,
    #[display("▶▶▶▶▶")]
    Five,
    #[display("▷")]
    Free,
    #[display("⮌")]
    Reaction,
    #[display("∞")]
    Passive,
    #[display("★")]
    Special,
}

impl FromStr for Activation {
    type Err = derive_more::FromStrError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(
            match s
                .to_ascii_lowercase()
                .replace(char::is_whitespace, "")
                .as_str()
            {
                "one" | "▶" => Self::One,
                "two" | "▶▶" => Self::Two,
                "three" | "▶▶▶" => Self::Three,
                "four" | "▶▶▶▶" => Self::Four,
                "five" | "▶▶▶▶▶" => Self::Five,
                "free" | "▷" => Self::Free,
                "reaction" | "↩" | "⮌" => Self::Reaction,
                "passive" | "∞" => Self::Passive,
                "special" | "★" => Self::Special,
                _ => return Err(derive_more::FromStrError::new("Activation")),
            },
        )
    }
}

#[derive(PartialEq, Eq, Hash, Clone, Debug, Serialize)]
pub struct Action {
    pub activation: Activation,
    pub name: String,
    pub desc: String,
}

#[derive(PartialEq, Eq, Hash, Clone, Debug, Serialize)]
pub struct ActionSection {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    pub actions: Vec<Action>,
}

#[derive(PartialEq, Eq, Hash, Clone, Debug, Serialize)]
pub struct Beast {
    pub name: String,
    pub tier: Option<u64>,
    pub role: Role,
    pub size: Option<String>,
    pub kind: String,
    pub attributes: Attributes,
    pub defenses: Defenses,
    pub health: Ranged,
    pub focus: u64,
    pub investiture: u64,
    pub deflect: Option<DescValue<u64>>,
    pub movement: Movement,
    pub senses: DescValue<u64>,
    pub immunities: Vec<String>,
    pub physical_skills: Vec<Skill>,
    pub cognitive_skills: Vec<Skill>,
    pub spiritual_skills: Vec<Skill>,
    pub surge_skills: Vec<Skill>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub metallic_art_skills: Vec<Skill>,
    pub languages: Option<Vec<String>>,
    pub features: Vec<Feature>,
    pub actions: Vec<Action>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub action_sections: Vec<ActionSection>,
    pub opportunity: Option<String>,
    pub complication: Option<String>,
}

pub(crate) fn unwrap_pdf_lines(input: &str) -> String {
    let mut text = String::with_capacity(input.len());
    for line in input.lines() {
        if line.is_empty() {
            // Column breaks can interrupt a sentence, including a damage roll.
            if !text.ends_with(' ') {
                text.push('\n');
            }
            continue;
        }
        if line.trim_start().starts_with('◆') && !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        let mut joined_word = false;
        if let Some(stem) = text
            .strip_suffix('-')
            .and_then(|s| s.split_whitespace().next_back())
        {
            // Keep compound prefixes, numeric ranges and proper names.
            if stem.chars().all(char::is_alphabetic)
                && !matches!(stem, "non" | "half" | "self" | "high" | "well")
                && line.starts_with(char::is_lowercase)
            {
                text.pop();
                joined_word = true;
            }
        }
        if !joined_word
            && !text.is_empty()
            && !text.ends_with(|c: char| c.is_whitespace() || "-([{".contains(c))
            && !line.starts_with(|c: char| c.is_whitespace() || ",.;:!?)]}".contains(c))
        {
            text.push(' ');
        }
        text.push_str(line);
    }
    text
}

#[test]
fn unwraps_column_breaks_and_discretionary_hyphens() {
    assert_eq!(
        unwrap_pdf_lines("A prac-\nticed non-\nattack test for him-\nself. Roll 2d10 \n\nvital."),
        "A practiced non-attack test for himself. Roll 2d10 vital."
    );
    assert_eq!(unwrap_pdf_lines("Options:\n\nFirst."), "Options:\nFirst.");
    assert_eq!(
        unwrap_pdf_lines("First. Move.\nSecond. Wait."),
        "First. Move. Second. Wait."
    );
    assert_eq!(
        unwrap_pdf_lines("◆ Walk through gaps\nsmaller than 1 inch."),
        "◆ Walk through gaps smaller than 1 inch."
    );
}

impl Beast {
    pub fn update_for_obsidian(mut self) -> Self {
        for text in self
            .actions
            .iter_mut()
            .chain(
                self.action_sections
                    .iter_mut()
                    .flat_map(|section| &mut section.actions),
            )
            .map(|a| &mut a.desc)
            .chain(self.features.iter_mut().map(|f| &mut f.desc))
            .chain(self.languages.iter_mut().flatten())
            .chain(&mut self.opportunity)
            .chain(&mut self.complication)
        {
            *text = unwrap_pdf_lines(text);
        }
        for section in &mut self.action_sections {
            if let Some(desc) = &mut section.desc {
                *desc = desc.split_whitespace().collect::<Vec<_>>().join(" ");
            }
        }
        self
    }
}
