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
#[derive(Deserialize)]
pub struct Flowchart {
    pub top: f64,
    pub nodes: Vec<[f64; 4]>,
    pub edges: Vec<[usize; 2]>,
}
#[derive(Deserialize)]
pub struct EventTrack {
    pub bounds: [f64; 4],
    pub name: String,
    pub slot: String,
    pub count: usize,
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
    pub bottom_charts: BTreeMap<u32, Flowchart>,
    pub full_width_footers: BTreeMap<u32, f64>,
    pub preserve_line_hyphens: bool,
    pub text_only_pages: Vec<u32>,
    pub adversaries: Vec<u32>,
    pub items: u32,
    pub item_pages: Vec<u32>,
    pub characters: Vec<u32>,
    pub minor: Vec<u32>,
    pub tables: Vec<u32>,
    pub table_columns: BTreeMap<u32, Vec<f64>>,
    pub map_pages: Vec<u32>,
    pub map_regions: BTreeMap<u32, [f64; 4]>,
    pub map_objects: BTreeMap<u32, BTreeMap<i32, [String; 2]>>,
    pub handout_objects: BTreeMap<u32, BTreeMap<i32, String>>,
    pub source_page_notes: BTreeMap<u32, Vec<String>>,
    pub appendix_titles: BTreeMap<String, String>,
    pub adversary_groups: BTreeMap<String, Vec<String>>,
    pub portraits: BTreeMap<u32, Vec<String>>,
    pub event_slots: BTreeMap<u32, usize>,
    pub event_tracks: BTreeMap<u32, EventTrack>,
    pub heading_eras: BTreeMap<String, u8>,
    pub illustrations: BTreeMap<u32, BTreeMap<i32, [String; 2]>>,
    pub images: BTreeMap<u32, String>,
    pub image_index: BTreeMap<u32, usize>,
    pub aliases: BTreeMap<String, String>,
    pub handbook_title: String,
    pub handbook_items: BTreeMap<String, u32>,
    pub symbols: BTreeMap<String, String>,
    pub corrections: BTreeMap<u32, BTreeMap<String, String>>,
    pub line_corrections: BTreeMap<u32, BTreeMap<String, String>>,
    pub headings: BTreeMap<String, String>,
    pub page_columns: BTreeMap<u32, u8>,
    pub maps: BTreeMap<String, Vec<String>>,
    pub references: BTreeMap<String, PathBuf>,
    pub output: Output,
    pub obsidian: Obsidian,
}
impl Settings {
    pub fn is_item_page(&self, page: u32) -> bool {
        page == self.items || self.item_pages.contains(&page)
    }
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
    #[serde(skip)]
    pub pdf_dir: Option<PathBuf>,
    pub scene_contents_threshold: usize,
    pub embed_statblocks: bool,
}
impl Obsidian {
    pub fn pdf_dir(&self) -> &Path {
        self.pdf_dir
            .as_deref()
            .unwrap_or(&crate::sources::Sources::defaults().pdf_dir)
    }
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
pub fn settings(profile: &str, config: Option<&Path>) -> Result<Settings> {
    let mut value: Value = yaml_serde::from_str(include_str!("../../profiles/cosmere.yaml"))?;
    let extra = match profile {
        "stormlight-handbook" => include_str!("../../profiles/stormlight-handbook.yaml").to_owned(),
        "cosmere" => "".into(),
        "stonewalkers" => include_str!("../../profiles/stonewalkers.yaml").to_owned(),
        "mistborn-scenarios" => include_str!("../../profiles/mistborn-scenarios.yaml").to_owned(),
        "mistborn-legacy" => include_str!("../../profiles/mistborn-legacy.yaml").to_owned(),
        "stormlight-scenarios" => {
            include_str!("../../profiles/stormlight-scenarios.yaml").to_owned()
        }
        "stormlight-worldguide" => {
            include_str!("../../profiles/stormlight-worldguide.yaml").to_owned()
        }
        path => fs::read_to_string(path)?,
    };
    if !extra.is_empty() {
        let book: Value = yaml_serde::from_str(&extra)?;
        // Page fallbacks are edition-specific. A different handbook starts its own lookup.
        if let Some(title) = book.get("handbook_title")
            && value.get("handbook_title") != Some(title)
            && let Value::Mapping(base) = &mut value
        {
            base.remove(Value::String("handbook_items".into()));
        }
        merge(&mut value, book)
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

#[test]
fn handbook_fallback_pages_stay_in_their_setting() {
    let s = settings("mistborn-legacy", None).unwrap();
    assert_eq!(s.handbook_title, "Mistborn Handbook");
    assert_eq!(s.handbook_items["boot pistol"], 265);
    assert!(!s.handbook_items.contains_key("painrial"));
    assert!(!s.handbook_items.contains_key("spanreed"));
    assert_eq!(s.offset, 3);
    assert!(s.is_item_page(244));
}
