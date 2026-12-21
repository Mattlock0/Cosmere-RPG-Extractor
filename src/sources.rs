use anyhow::{Result, ensure};
use serde::Deserialize;
use std::{
    fs,
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sources {
    pub vault_root: PathBuf,
    pub pdf_dir: PathBuf,
    pub report_dir: Option<PathBuf>,
    #[serde(default)]
    pub handbooks: Vec<HandbookSource>,
    #[serde(default)]
    pub modules: Vec<ModuleSource>,
    #[serde(default)]
    pub statblocks: Vec<StatblockSource>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandbookSource {
    pub pdf: PathBuf,
    pub profile: String,
    pub out_dir: PathBuf,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleSource {
    pub pdf: PathBuf,
    pub profile: String,
    pub out_dir: PathBuf,
    pub statblocks_dir: PathBuf,
    #[serde(default)]
    pub statblocks: Vec<String>,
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
        let sources: Self = match path.or_else(|| {
            Path::new("sources.yaml")
                .is_file()
                .then_some(Path::new("sources.yaml"))
        }) {
            Some(path) => yaml_serde::from_str(&fs::read_to_string(path)?)?,
            None => Self::defaults().clone(),
        };
        ensure!(
            !sources.pdf_dir.as_os_str().is_empty()
                && sources
                    .pdf_dir
                    .components()
                    .all(|component| matches!(component, Component::Normal(_))),
            "pdf_dir must be a directory relative to vault_root"
        );
        Ok(sources)
    }

    pub fn pdfs(&self) -> impl Iterator<Item = &Path> {
        self.handbooks
            .iter()
            .map(|source| source.pdf.as_path())
            .chain(self.modules.iter().map(|source| source.pdf.as_path()))
            .chain(self.statblocks.iter().map(|source| source.pdf.as_path()))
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
