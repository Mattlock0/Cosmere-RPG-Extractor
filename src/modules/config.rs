use anyhow::{Result, ensure};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use yaml_serde::Value;
#[derive(Deserialize)]
pub struct TableRegion {
    pub bounds: [f64; 4],
    pub columns: Vec<f64>,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    #[serde(skip)]
    pub rules: BTreeMap<String, String>,
    #[serde(skip)]
    pub conflicts: BTreeMap<String, Vec<String>>,
    pub diagram_aliases: BTreeMap<String, String>,
    pub diagram_discrepancies: Vec<[String; 3]>,
    pub preferred_rules: BTreeMap<String, String>,
    pub setting: String,
    pub chapters: BTreeMap<u32, String>,
    pub paths: BTreeMap<u32, String>,
    pub path_heading_pages: Vec<u32>,
    pub path_overviews: BTreeMap<u32, f64>,
    pub table_regions: BTreeMap<u32, Vec<TableRegion>>,
    pub tier_tables: Vec<u32>,
    pub action_tables: Vec<u32>,
    pub trees: Vec<u32>,
    pub worked_sheets: BTreeMap<u32, u32>,
    pub plot_die_page: u32,
    pub card_columns: BTreeMap<u32, Vec<f64>>,
    pub source_panels: BTreeMap<u32, [f64; 4]>,
    pub sheets: Vec<u32>,
    pub glossary_start: u32,
    pub glossary_columns: BTreeMap<u32, Vec<f64>>,
    pub creation_steps: BTreeMap<u32, Vec<u32>>,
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
    pub event_slots: BTreeMap<u32, usize>,
    pub illustrations: BTreeMap<u32, BTreeMap<i32, [String; 2]>>,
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
        "stormlight-handbook" => include_str!("../../profiles/stormlight-handbook.yaml").to_owned(),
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
