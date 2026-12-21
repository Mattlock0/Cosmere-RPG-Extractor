use anyhow::Result;
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sources {
    pub vault_root: PathBuf,
    pub handbooks: Vec<HandbookSource>,
    pub modules: Vec<ModuleSource>,
    pub statblocks: Vec<StatblockSource>,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            vault_root: "output".into(),
            handbooks: vec![],
            modules: vec![],
            statblocks: vec![],
        }
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandbookSource {
    pub pdf: PathBuf,
    pub profile: String,
    #[serde(default = "default_handbooks_dir")]
    pub out_dir: PathBuf,
}

fn default_handbooks_dir() -> PathBuf {
    "output/Handbooks".into()
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleSource {
    pub pdf: PathBuf,
    pub profile: String,
    #[serde(default = "default_modules_dir")]
    pub out_dir: PathBuf,
    pub statblocks_dir: PathBuf,
    #[serde(default)]
    pub statblocks: Vec<String>,
}

fn default_modules_dir() -> PathBuf {
    "output/modules".into()
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatblockSource {
    pub pdf: PathBuf,
    pub profile: String,
    pub pages: String,
    pub out_dir: PathBuf,
}

impl Sources {
    pub fn defaults() -> &'static Self {
        static DEFAULTS: OnceLock<Sources> = OnceLock::new();
        DEFAULTS.get_or_init(|| {
            yaml_serde::from_str(include_str!("../sources.yaml")).expect("Valid built-in sources")
        })
    }

    pub fn load(path: Option<&Path>) -> Result<Self> {
        match path.or_else(|| {
            Path::new("sources.yaml")
                .is_file()
                .then_some(Path::new("sources.yaml"))
        }) {
            Some(path) => Ok(yaml_serde::from_str(&fs::read_to_string(path)?)?),
            None => Ok(Self::defaults().clone()),
        }
    }

    pub fn handbook(&self, pdf: &Path) -> Option<&HandbookSource> {
        self.handbooks
            .iter()
            .find(|s| s.pdf.file_name() == pdf.file_name())
    }

    pub fn module(&self, pdf: &Path) -> Option<&ModuleSource> {
        self.modules
            .iter()
            .find(|s| s.pdf.file_name() == pdf.file_name())
    }

    pub fn statblock(&self, pdf: &Path) -> Option<&StatblockSource> {
        self.statblocks
            .iter()
            .find(|s| s.pdf.file_name() == pdf.file_name())
    }

    pub fn preset(&self, profile: &str) -> Option<&StatblockSource> {
        self.statblocks.iter().find(|s| s.profile == profile)
    }
}
