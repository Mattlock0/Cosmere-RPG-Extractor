use anyhow::{Result, ensure};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use yaml_serde::Value;
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub extends: String,
    pub title: String,
    pub expected_pages: u32,
    pub start: u32,
    pub end: u32,
    pub offset: u32,
    pub columns: u8,
    pub scene_size: f64,
    pub collection: bool,
    pub adversaries: Vec<u32>,
    pub items: u32,
    pub characters: Vec<u32>,
    pub minor: Vec<u32>,
    pub tables: Vec<u32>,
    pub table_columns: BTreeMap<u32, Vec<f64>>,
    pub map_pages: Vec<u32>,
    pub portraits: BTreeMap<u32, Vec<String>>,
    pub images: BTreeMap<u32, String>,
    pub image_index: BTreeMap<u32, usize>,
    pub aliases: BTreeMap<String, String>,
    pub handbook_items: BTreeMap<String, u32>,
    pub symbols: BTreeMap<String, String>,
    pub corrections: BTreeMap<u32, BTreeMap<String, String>>,
    pub headings: BTreeMap<String, String>,
    pub page_columns: BTreeMap<u32, u8>,
    pub maps: BTreeMap<String, Vec<String>>,
    pub references: BTreeMap<String, PathBuf>,
    pub output: Output,
    pub obsidian: Obsidian,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Output {
    pub modules: Option<PathBuf>,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Obsidian {
    pub vault_root: Option<PathBuf>,
    pub scene_contents_threshold: usize,
    pub embed_statblocks: bool,
}
fn merge(a: &mut Value, b: Value) {
    match (a, b) {
        (Value::Mapping(a), Value::Mapping(b)) => {
            for (k, v) in b {
                merge(a.entry(k).or_insert(Value::Null), v)
            }
        }
        (a, b) => *a = b,
    }
}
pub fn detect(title: &str) -> &'static str {
    let s = title.to_lowercase().replace([' ', '-'], "");
    if s.contains("stonewalkers") {
        "stonewalkers"
    } else if s.contains("scenarios") {
        "stormlight-scenarios"
    } else if s.contains("worldguide") {
        "stormlight-worldguide"
    } else {
        "cosmere"
    }
}
pub fn settings(profile: &str, config: Option<&Path>) -> Result<Settings> {
    let mut value: Value = yaml_serde::from_str(include_str!("../../profiles/cosmere.yaml"))?;
    let extra = match profile {
        "cosmere" => "".into(),
        "stonewalkers" => include_str!("../../profiles/stonewalkers.yaml").to_owned(),
        "stormlight-scenarios" => {
            include_str!("../../profiles/stormlight-scenarios.yaml").to_owned()
        }
        "stormlight-worldguide" => {
            include_str!("../../profiles/stormlight-worldguide.yaml").to_owned()
        }
        path => fs::read_to_string(path)?,
    };
    if !extra.is_empty() {
        merge(&mut value, yaml_serde::from_str(&extra)?)
    }
    if let Some(file) = config {
        merge(
            &mut value,
            yaml_serde::from_str(&fs::read_to_string(file)?)?,
        )
    }
    let s: Settings = yaml_serde::from_value(value)?;
    ensure!(
        s.extends.is_empty() || s.extends == "cosmere",
        "Only extends: cosmere is supported"
    );
    ensure!(
        s.start > 0 && (1..=2).contains(&s.columns) && s.scene_size > 0.,
        "Invalid layout"
    );
    Ok(s)
}
#[test]
fn profile_defaults() {
    let s = settings("stonewalkers", None).unwrap();
    assert!(s.obsidian.embed_statblocks);
    assert_eq!(s.offset, 4);
    assert_eq!(s.symbols["#OPPORTUNITY#"], "[Opportunity]");
}
