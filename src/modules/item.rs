use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

#[derive(Debug, Serialize)]
struct UniqueTrait {
    name: String,
    desc: String,
}

fn append_text(text: &mut String, line: &str) {
    if text.ends_with('-') && line.starts_with(char::is_lowercase) {
        text.pop();
    } else if !text.is_empty() && !text.ends_with('-') {
        text.push(' ');
    }
    text.push_str(line);
}

#[derive(Debug, Default, Serialize)]
pub struct Item {
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    weight: Option<String>,
    price: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    charges: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    damage: Option<String>,
    traits: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    damage_die: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    damage_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    range: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    expert_traits: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    deflect: Option<String>,
    description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    unique_traits_intro: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unique_traits: Vec<UniqueTrait>,
    #[serde(skip_serializing_if = "String::is_empty")]
    unique_traits_note: String,
    #[serde(skip)]
    section_origin: Option<(f64, f64)>,
}

impl Item {
    pub fn push(&mut self, line: &super::Line) {
        let text = line.text.trim();
        if text.is_empty() {
            return;
        }
        if let Some(intro) = text
            .strip_prefix("Unique Traits.")
            .or_else(|| text.strip_prefix("Unique Traits:"))
        {
            self.section_origin = Some((line.x, line.y));
            self.unique_traits_intro = intro.trim().into();
            return;
        }
        let Some((margin, previous_y)) = self.section_origin else {
            if !self.description.is_empty() || !self.read_line(text) {
                append_text(&mut self.description, text);
            }
            return;
        };
        self.section_origin = Some((margin, line.y));
        // Named entries start at the section margin. Continuations are
        // indented, including the first line after a column break.
        let at_margin = (line.x - margin).abs() < 4.;
        if !self.unique_traits_note.is_empty()
            || (text.starts_with("If you have ") && text.contains("expertise"))
            || (at_margin && !self.unique_traits.is_empty() && line.y - previous_y > 16.)
        {
            append_text(&mut self.unique_traits_note, text);
        } else if at_margin && let Some((name, desc)) = text.split_once(". ") {
            self.unique_traits.push(UniqueTrait {
                name: name.into(),
                desc: desc.into(),
            });
        } else if let Some(entry) = self.unique_traits.last_mut() {
            append_text(&mut entry.desc, text);
        } else {
            append_text(&mut self.unique_traits_intro, text);
        }
    }

    pub fn read_line(&mut self, line: &str) -> bool {
        static HEADER: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?i)^([^,:]+),\s*([\d./½¼¾ ]+\s*(?:lbs?|oz)\.?)\s*(?:,\s*(?:price:\s*)?(.+))?$",
            )
            .unwrap()
        });
        if let Some(m) = HEADER.captures(line.trim()) {
            self.category = Some(m[1].trim().into());
            self.weight = Some(m[2].trim().into());
            self.price = m.get(3).map(|v| v.as_str().into());
            return true;
        }
        let Some((label, value)) = line.split_once(':') else {
            return false;
        };
        let value = value.trim();
        let list = || value.split(',').map(|v| v.trim().to_owned()).collect();
        match label.trim().to_ascii_lowercase().as_str() {
            "weight" => self.weight = Some(value.into()),
            "charges" => self.charges = Some(value.into()),
            "purchase price" | "price" | "cost" => self.price = Some(value.into()),
            "traits" => self.traits = list(),
            "expert traits" => self.expert_traits = list(),
            "skill" => self.skill = Some(value.into()),
            "damage" => {
                if !value.split_whitespace().next().is_some_and(|v| {
                    v.split_once('d')
                        .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok())
                }) {
                    self.damage = Some(value.into());
                    return true;
                }
                let mut parts = value.splitn(2, char::is_whitespace);
                self.damage_die = parts.next().map(String::from);
                self.damage_type = parts.next().map(|s| s.trim().into());
            }
            "range" => self.range = Some(value.into()),
            "deflect" | "deflect value" => self.deflect = Some(value.into()),
            _ => return false,
        }
        true
    }

    pub fn yaml(&self, name: &str) -> yaml_serde::Result<String> {
        #[derive(Serialize)]
        struct Block<'a> {
            layout: &'static str,
            name: &'a str,
            #[serde(flatten)]
            item: &'a Item,
        }
        yaml_serde::to_string(&Block {
            layout: "Cosmere RPG Item",
            name,
            item: self,
        })
    }
}

#[test]
fn item_fields_end_before_prose() {
    let mut item = Item::default();
    for line in [
        "Armor, 12 lb.",
        "Price: 40 marks",
        "Deflect: 2",
        "Traits: Heavy, Unique",
    ] {
        assert!(item.read_line(line));
    }
    assert!(!item.read_line("Unique Traits. More detail follows."));
    assert_eq!(item.price.as_deref(), Some("40 marks"));
    assert_eq!(item.deflect.as_deref(), Some("2"));
    assert_eq!(item.traits, ["Heavy", "Unique"]);
    let yaml = item.yaml("Coat: Winter").unwrap();
    assert!(!yaml.contains("damage_die"));
    assert!(yaml.contains("layout: Cosmere RPG Item"));
}

#[test]
fn item_damage_and_optional_fields() {
    let mut item = Item::default();
    for line in [
        "Special Weapon, 1 lb.",
        "Damage: 1d4 keen",
        "Range: Melee",
        "Expert Traits: Unique (special rule)",
    ] {
        assert!(item.read_line(line));
    }
    assert_eq!(item.damage_die.as_deref(), Some("1d4"));
    assert_eq!(item.damage_type.as_deref(), Some("keen"));
    assert_eq!(item.range.as_deref(), Some("Melee"));
    assert_eq!(item.weight.as_deref(), Some("1 lb."));
    assert_eq!(item.price, None);
    assert_eq!(item.expert_traits, ["Unique (special rule)"]);
}

#[test]
fn expert_item_trait_on_following_page_keeps_its_condition() {
    let mut item = Item::default();
    for (x, y, text) in [
        (
            318.,
            620.,
            "Unique Traits. The cloak has the following trait:",
        ),
        (318., 640., "Veil. Gain an advantage."),
        (57., 60., "If you have the specialist expertise, also add"),
        (57., 73., "the following special expert trait:"),
        (57., 90., "Presence. Gain a further benefit."),
    ] {
        item.push(&super::Line {
            x,
            y,
            text: text.into(),
            ..Default::default()
        });
    }
    assert_eq!(item.unique_traits[0].desc, "Gain an advantage.");
    assert!(item.unique_traits_note.contains("specialist expertise"));
    assert!(
        item.unique_traits_note
            .contains("Presence. Gain a further benefit.")
    );
}
