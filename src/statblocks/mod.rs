use crate::{modules::layout::safe, parse_page, parse_pages};
use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use hayro_syntax::Pdf;
use std::{fs, path::Path};
#[derive(ValueEnum, Clone, Copy, PartialEq)]
pub enum Format {
    Raw,
    Yaml,
    ObsidianFrontmatter,
    ObsidianInline,
}
pub fn range(spec: &str, len: usize) -> Result<Vec<u32>> {
    let mut v = vec![];
    for p in parse_pages(spec)? {
        ensure!(p > 0 && p as usize <= len, "Page {p} outside PDF");
        v.push(p)
    }
    Ok(v)
}
pub fn stats(pdf: &Pdf, spec: &str, out: &Path, format: Format) -> Result<()> {
    stats_for_source(pdf, spec, out, format, spec)
}
pub fn stats_for_source(
    pdf: &Pdf,
    spec: &str,
    out: &Path,
    format: Format,
    source: &str,
) -> Result<()> {
    let v =
        range(spec, pdf.pages().len()).context("Use --pages for an unknown statblock source")?;
    fs::create_dir_all(out)?;
    for n in v {
        let text = crate::shared::pdf::page_text(pdf, n)?;
        if format == Format::Raw {
            fs::write(out.join(format!("{n}.txt")), text)?;
            continue;
        }
        for mut b in parse_page(&text) {
            crate::errata::adversary(source, &mut b);
            let name = safe(&b.name);
            let (ext, data) = match format {
                Format::Yaml => ("yaml", b.to_yaml()),
                Format::ObsidianFrontmatter => ("md", b.into_obsidian_frontmatter()),
                _ => ("md", b.into_obsidian_inline()),
            };
            fs::write(out.join(format!("{name}.{ext}")), data)?;
        }
    }
    Ok(())
}
