use crate::{modules::Line, shared::pdf};
use crate::{modules::layout::safe, parse_page, parse_pages};
use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use hayro_syntax::Pdf;
use std::{collections::BTreeMap, fs, ops::RangeInclusive, path::Path};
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
    extract_pages(pdf, spec, out, format, source, None).map(|_| ())
}

/// Retain positioned lines only where the Module will read the same pages.
pub fn module_stats(
    pdf: &Pdf,
    spec: &str,
    out: &Path,
    source: &str,
    pages: RangeInclusive<u32>,
) -> Result<BTreeMap<u32, Vec<Line>>> {
    extract_pages(pdf, spec, out, Format::ObsidianInline, source, Some(pages))
}

fn extract_pages(
    pdf: &Pdf,
    spec: &str,
    out: &Path,
    format: Format,
    source: &str,
    module: Option<RangeInclusive<u32>>,
) -> Result<BTreeMap<u32, Vec<Line>>> {
    let pages =
        range(spec, pdf.pages().len()).context("Use --pages for an unknown statblock source")?;
    fs::create_dir_all(out)?;
    let mut positioned = BTreeMap::new();
    for (n, result) in pdf::ordered_pages(pdf, "Extracting adversary pages", pages, |reader, n| {
        if module.as_ref().is_some_and(|range| range.contains(&n)) {
            pdf::lines_and_statblock_text(reader, n).map(|(lines, text)| (Some(lines), text))
        } else if format == Format::Raw {
            pdf::page_text(reader, n).map(|text| (None, text))
        } else {
            pdf::statblock_text(reader, n).map(|text| (None, text))
        }
    }) {
        let (lines, text) = result?;
        if let Some(lines) = lines {
            positioned.insert(n, lines);
        }
        if format == Format::Raw {
            crate::progress::write(out.join(format!("{n}.txt")), text)?;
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
            crate::progress::write(out.join(format!("{name}.{ext}")), data)?;
        }
    }
    Ok(positioned)
}
