use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Parse a string value that may contain a trailing asterisk (e.g., "4*") or leading/trailing whitespace.
fn parse_u32_value(s: &str) -> Result<u32, String> {
    let cleaned = s.trim().trim_end_matches('*');
    cleaned.parse::<u32>().map_err(|e| e.to_string())
}

/// Custom deserializer for u32 that accepts both quoted strings and raw integers.
fn deserialize_u32_str_or_num<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    use serde::de::Error;
    let value: serde_yaml::Value = Deserialize::deserialize(deserializer)?;
    match value {
        serde_yaml::Value::String(s) => parse_u32_value(&s).map_err(D::Error::custom),
        serde_yaml::Value::Number(n) => n.as_u64()
            .ok_or_else(|| D::Error::custom("expected unsigned integer"))
            .and_then(|v| v.try_into().map_err(|e: std::num::TryFromIntError| D::Error::custom(e.to_string()))),
        _ => Err(D::Error::custom("expected a string or number")),
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StatBlock {
    pub name: String,
    pub tier: u16,
    pub role: String,
    pub size: String,
    pub kind: String,
    pub attributes: Attributes,
    pub defenses: Defenses,
    pub health: Health,
    pub focus: u32,
    pub investiture: u32,
    pub deflect: Option<Deflect>,
    pub movement: Movement,
    pub senses: Senses,
    pub immunities: Vec<String>,
    #[serde(deserialize_with = "deserialize_skill_map")]
    pub physical_skills: HashMap<String, u32>,
    #[serde(deserialize_with = "deserialize_skill_map")]
    pub cognitive_skills: HashMap<String, u32>,
    #[serde(deserialize_with = "deserialize_skill_map")]
    pub spiritual_skills: HashMap<String, u32>,
    #[serde(deserialize_with = "deserialize_surge_skills")]
    pub surge_skills: HashMap<String, String>,
    pub languages: Option<Vec<String>>,
    pub features: Vec<Feature>,
    pub actions: Vec<Action>,
    pub opportunity: Option<String>,
    pub complication: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Attributes {
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub strength: u32,
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub speed: u32,
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub intellect: u32,
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub willpower: u32,
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub awareness: u32,
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub presence: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Defenses {
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub physical: u32,
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub cognitive: u32,
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub spiritual: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Health {
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub value: u32,
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub min: u32,
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub max: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Deflect {
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub value: u32,
    pub desc: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Movement {
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub value: u32,
    pub extra: Vec<ExtraMovement>,
    pub desc: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ExtraMovement {
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub value: u32,
    pub desc: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Senses {
    #[serde(deserialize_with = "deserialize_u32_str_or_num")]
    pub value: u32,
    pub desc: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Feature {
    pub name: String,
    pub desc: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Action {
    pub kind: String,
    pub name: String,
    pub desc: String,
}

/// Deserialize a YAML list of single-key mappings (e.g., `- Agility: '3'`) into a HashMap<String, u32>.
fn deserialize_skill_map<'de, D>(deserializer: D) -> Result<HashMap<String, u32>, D::Error>
where
    D: Deserializer<'de>,
{
    use serde::de::Error;
    use serde_yaml::Value;

    let value = Value::deserialize(deserializer)?;
    let mut map = HashMap::new();

    match value {
        Value::Sequence(items) => {
            for item in items {
                if let Value::Mapping(m) = item {
                    for (k, v) in m {
                        if let (Value::String(key), val) = (k, v) {
                            let num = match val {
                                Value::String(s) => parse_u32_value(&s).map_err(D::Error::custom)?,
                                Value::Number(n) => n.as_u64()
                                    .ok_or_else(|| D::Error::custom("expected unsigned integer"))?
                                    .try_into()
                                    .map_err(|e: std::num::TryFromIntError| D::Error::custom(e.to_string()))?,
                                _ => return Err(D::Error::custom("expected string or number for skill value")),
                            };
                            map.insert(key, num);
                        }
                    }
                }
            }
        }
        _ => {}
    }

    Ok(map)
}

/// Deserialize a YAML list of single-key mappings (e.g., `- Adhesion: 4 (1 rank)`) into a HashMap<String, String>.
fn deserialize_surge_skills<'de, D>(deserializer: D) -> Result<HashMap<String, String>, D::Error>
where
    D: Deserializer<'de>,
{
    use serde_yaml::Value;

    let value = Value::deserialize(deserializer)?;
    let mut map = HashMap::new();

    match value {
        Value::Sequence(items) => {
            for item in items {
                if let Value::Mapping(m) = item {
                    for (k, v) in m {
                        if let Value::String(key) = k {
                            let val_str = match v {
                                Value::String(s) => s,
                                Value::Number(n) => n.to_string(),
                                _ => String::new(),
                            };
                            map.insert(key, val_str);
                        }
                    }
                }
            }
        }
        _ => {}
    }

    Ok(map)
}

/// Parse a YAML statblock file from the given path and return a StatBlock.
pub fn parse_statblock(path: &Path) -> Result<StatBlock, Box<dyn std::error::Error>> {
    let contents = fs::read_to_string(path)?;
    let statblock: StatBlock = serde_yaml::from_str(&contents)?;
    Ok(statblock)
}