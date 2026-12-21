use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub(super) struct Properties {
    #[serde(skip_serializing)]
    pub id: String,
    #[serde(skip_serializing)]
    pub title: String,
    pub source: String,
    pub setting: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub page: u32,
    pub pdf_page: u32,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prerequisites: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub activation: String,
}
pub(super) fn key(s: &str) -> String {
    s.trim().to_lowercase().replace('’', "'")
}
#[derive(Clone, Serialize, Deserialize)]
struct Target {
    id: String,
    source: String,
    setting: String,
    kind: String,
    path: String,
    names: Vec<String>,
}
#[derive(Default)]
pub struct Lookup {
    pub review: BTreeSet<String>,
    targets: Vec<Target>,
    preferences: BTreeMap<String, BTreeMap<String, String>>,
}

impl Lookup {
    pub fn configure(&mut self, s: &crate::modules::config::Settings) {
        self.preferences
            .insert(s.title.clone(), s.preferred_rules.clone());
    }
    pub fn extend(&mut self, other: Self) {
        self.targets.extend(other.targets);
        self.preferences.extend(other.preferences);
        self.review.extend(other.review);
    }
    pub(super) fn add(&mut self, m: &Properties, path: &str) {
        if m.source.is_empty() {
            return;
        }
        let mut names = vec![key(&m.title)];
        names.extend(m.aliases.iter().map(|a| key(a)));
        self.targets.push(Target {
            id: m.id.clone(),
            source: m.source.clone(),
            setting: key(&m.setting),
            kind: m.kind.clone(),
            path: path.into(),
            names,
        });
    }

    // Save only the current book, so another edition cannot overwrite an unrelated book.
    pub fn save(&self, root: &Path, source: &str) -> Result<()> {
        let dir = root.join(".cosmere-registry");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(".gitignore"), "*\n")?;
        let targets: Vec<_> = self.targets.iter().filter(|t| t.source == source).collect();
        let path = dir.join(format!("{}.yaml", crate::shared::layout::safe(source)));
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, yaml_serde::to_string(&targets)?)?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn load(root: &Path) -> Result<Self> {
        Self::load_in(
            root,
            root.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )
    }
    pub fn load_in(root: &Path, vault: &Path) -> Result<Self> {
        let dir = root.join(".cosmere-registry");
        let mut lookup = Self::scan_in(root, vault)?;
        if !dir.is_dir() {
            return Ok(lookup);
        }
        let valid: BTreeSet<_> = lookup.targets.iter().map(|t| t.path.clone()).collect();
        for f in fs::read_dir(dir)? {
            let p = f?.path();
            if p.extension().is_none_or(|e| e != "yaml") {
                continue;
            }
            let mut targets: Vec<Target> = yaml_serde::from_str(&fs::read_to_string(p)?)?;
            // Edited, deleted or moved notes must never produce stale destinations.
            targets.retain(|t| valid.contains(&t.path));
            let cached: BTreeSet<_> = targets.iter().map(|t| &t.path).collect();
            lookup.targets.retain(|t| !cached.contains(&t.path));
            lookup.targets.extend(targets);
        }
        Ok(lookup)
    }
    pub fn forget(&mut self, source: &str) {
        self.targets.retain(|t| t.source != source);
    }

    pub fn candidates(
        &self,
        setting: &str,
    ) -> (BTreeMap<String, String>, BTreeMap<String, Vec<String>>) {
        let mut names = BTreeMap::<String, Vec<&Target>>::new();
        for t in &self.targets {
            // A general rule can define a shared term even when only
            // order-specific talents use it as their exact title.
            if let Some(prefs) = self.preferences.get(&t.source) {
                for (name, suffix) in prefs {
                    if t.path.ends_with(suffix) && !t.names.contains(name) {
                        names.entry(name.clone()).or_default().push(t);
                    }
                }
            }
            for name in &t.names {
                if name.len() > 2 {
                    names.entry(name.clone()).or_default().push(t);
                }
            }
        }
        let mut result = BTreeMap::new();
        let mut ambiguous = BTreeMap::new();
        let setting = key(setting);
        for (name, entries) in names {
            let rank = |t: &&Target| {
                let preferred = self
                    .preferences
                    .get(&t.source)
                    .and_then(|prefs| prefs.get(&name))
                    .is_some_and(|suffix| t.path.ends_with(suffix));
                (
                    t.setting != "cosmere",
                    t.setting != setting,
                    !preferred,
                    t.kind == "term",
                    t.kind == "section",
                )
            };
            let best = entries.iter().map(rank).min();
            let paths: BTreeSet<_> = entries
                .iter()
                .filter(|e| Some(rank(e)) == best)
                .map(|e| e.path.clone())
                .collect();
            if paths.len() == 1 {
                result.insert(name, paths.into_iter().next().unwrap());
            } else {
                ambiguous.insert(name, paths.into_iter().collect());
            }
        }
        (result, ambiguous)
    }
    pub fn resolve(&self, setting: &str, warnings: &mut Vec<String>) -> BTreeMap<String, String> {
        let (rules, conflicts) = self.candidates(setting);
        warnings.extend(
            conflicts
                .keys()
                .map(|name| format!("Ambiguous Handbook reference: {name}")),
        );
        rules
    }
    pub fn scan(root: &Path) -> Result<Self> {
        Self::scan_in(
            root,
            root.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )
    }
    pub fn scan_in(root: &Path, vault: &Path) -> Result<Self> {
        let mut lookup = Self::default();
        for source in &crate::sources::Sources::defaults().handbooks {
            lookup.configure(&crate::modules::config::settings(&source.profile, None)?);
        }
        if !root.is_dir() {
            return Ok(lookup);
        }
        let vault = vault.canonicalize()?;
        let mut dirs = vec![root.canonicalize()?];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let file = entry.path();
                if entry.file_type()?.is_dir() {
                    dirs.push(file);
                    continue;
                }
                if !entry.file_type()?.is_file() || file.extension().is_none_or(|e| e != "md") {
                    continue;
                }
                let text = fs::read_to_string(&file)?.replace("\r\n", "\n");
                if let Some((yaml, _)) = text
                    .strip_prefix("---\n")
                    .and_then(|s| s.split_once("\n---\n"))
                    && let Ok(mut props) = yaml_serde::from_str::<Properties>(yaml)
                {
                    let path = file.strip_prefix(&vault)?.with_extension("");
                    let path = path.to_string_lossy().replace('\\', "/");
                    if props.title.is_empty() {
                        props.title = file
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                    }
                    if props.source.is_empty() {
                        continue;
                    }
                    lookup.add(&props, &path);
                    let glossary = props.kind == "chapter" && props.title.contains("Glossary");
                    for (title, body) in text
                        .split("\n## ")
                        .skip(1)
                        .filter_map(|s| s.split_once('\n'))
                    {
                        // Group headings duplicate an embedded note's filename.
                        if body.trim_start().starts_with("![[")
                            && body
                                .trim_start()
                                .lines()
                                .next()
                                .is_some_and(|line| line.ends_with(&format!("|{title}]]")))
                        {
                            continue;
                        }
                        let kind = if glossary {
                            "term"
                        } else if props.kind == "item" {
                            "item"
                        } else if props.kind == "path" && body.contains("**Activation:") {
                            "talent"
                        } else {
                            "section"
                        };
                        let entry = Properties {
                            title: title.into(),
                            kind: kind.into(),
                            source: props.source.clone(),
                            setting: props.setting.clone(),
                            aliases: if kind == "item" {
                                vec![]
                            } else {
                                title
                                    .split_once(" (")
                                    .map(|(t, _)| vec![t.into()])
                                    .unwrap_or_default()
                            },
                            ..Default::default()
                        };
                        lookup.add(&entry, &format!("{path}#{title}"));
                    }
                }
            }
        }
        Ok(lookup)
    }
}
#[test]
fn ambiguity_and_setting() {
    let mut index = Lookup::default();
    for world in ["North", "South"] {
        index.add(
            &Properties {
                id: "id".into(),
                title: "Signal".into(),
                source: world.into(),
                setting: world.into(),
                ..Default::default()
            },
            world,
        );
    }
    let mut warnings = vec![];
    assert_eq!(index.resolve("South", &mut warnings)["signal"], "South");
    assert!(index.resolve("East", &mut warnings).is_empty());
    assert_eq!(warnings.len(), 1);
}

#[test]
fn preferred_definition_keeps_qualified_entries_and_ignores_missing_targets() {
    let mut index = Lookup::default();
    let mut s = crate::modules::config::Settings::default();
    s.title = "Manual".into();
    s.preferred_rules
        .insert("signal".into(), "Overview#Signals".into());
    index.configure(&s);
    for title in ["Signal (A)", "Signal (B)"] {
        index.add(
            &Properties {
                source: s.title.clone(),
                title: title.into(),
                aliases: vec!["Signal".into()],
                kind: "talent".into(),
                ..Default::default()
            },
            title,
        );
    }
    assert!(index.candidates("North").1.contains_key("signal"));
    index.add(
        &Properties {
            source: s.title.clone(),
            title: "Signals".into(),
            kind: "section".into(),
            ..Default::default()
        },
        "Overview#Signals",
    );
    let (rules, conflicts) = index.candidates("North");
    assert!(conflicts.is_empty());
    assert_eq!(rules["signal"], "Overview#Signals");
    assert_eq!(rules["signal (a)"], "Signal (A)");
}
