use anyhow::{Result, ensure};
use clap::{Args, Parser, Subcommand};
use cosmere_extractor::{
    modules::validate::validate,
    modules::{config::*, layout::*, *},
    shared::pdf::lines,
    statblocks::{Format, range, stats},
};
use hayro_syntax::{Pdf, object::Dict};
use std::{collections::BTreeSet, fs, path::PathBuf, sync::Arc};

#[derive(Parser)]
#[command(
    version,
    about = "Extract Cosmere RPG adventures and adversaries locally"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Export adversaries from a known book or PDF page range.
    Statblocks(Stats),
    /// Generate an Obsidian library.
    Module(Module),
    /// Print positioned text and native image inventory.
    Inspect(Input),
    /// Check wiki targets and local headings.
    Validate {
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        vault_root: Option<PathBuf>,
        #[arg(long)]
        strict: bool,
    },
    /// Read diagnostics and save interactive overrides to YAML.
    Review {
        #[arg(long)]
        report: PathBuf,
        #[arg(long)]
        config: PathBuf,
    },
}
#[derive(Args)]
struct Input {
    #[arg(long, short = 'i')]
    pdf: PathBuf,
    #[arg(long, short)]
    pages: Option<String>,
}
#[derive(Args)]
struct Stats {
    #[command(flatten)]
    input: Input,
    #[arg(long, short, default_value = "statblocks")]
    out_dir: PathBuf,
    #[arg(long, short, value_enum, default_value = "obsidian-inline")]
    format: Format,
}
#[derive(Args)]
struct Module {
    #[command(flatten)]
    input: Input,
    #[arg(long, short)]
    out_dir: Option<PathBuf>,
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long)]
    profile: Option<String>,
    #[arg(long, conflicts_with = "pages")]
    chapter: Option<u32>,
    /// Explicitly request statblocks (already enabled for supported books).
    #[arg(long, conflicts_with = "no_statblocks")]
    extract_statblocks: bool,
    /// Reuse existing adversary notes instead of regenerating them.
    #[arg(long, alias = "no-extract-statblocks")]
    no_statblocks: bool,
    #[arg(long)]
    statblocks_dir: Option<PathBuf>,
    #[arg(long)]
    report_dir: Option<PathBuf>,
    #[arg(long)]
    strict: bool,
}
fn load(input: &Input) -> Result<(Pdf, String)> {
    let pdf =
        Pdf::new(Arc::new(fs::read(&input.pdf)?)).map_err(|e| anyhow::anyhow!("PDF: {e:?}"))?;
    let title = String::from_utf8_lossy(pdf.metadata().title.as_deref().unwrap_or_default())
        .replace('\0', "");
    let name = input.pdf.file_stem().unwrap_or_default().to_string_lossy();
    let mut id = detect(&title);
    if id == "cosmere" {
        id = detect(&name)
    }
    Ok((pdf, id.into()))
}
fn repo() -> Option<PathBuf> {
    for p in [std::env::current_dir().ok(), std::env::current_exe().ok()]
        .into_iter()
        .flatten()
    {
        for d in p.ancestors() {
            if d.join("tools/cosmere-extractor/Cargo.toml").is_file() {
                return Some(d.join("reports/cosmere-extractor"));
            }
        }
    }
    None
}
fn run(m: Module) -> Result<()> {
    let (pdf, id) = load(&m.input)?;
    let profile = m.profile.as_deref().unwrap_or(&id);
    let mut s = settings(profile, m.config.as_deref())?;
    let len = pdf.pages().len() as u32;
    let mut warnings = vec![];
    if s.title.is_empty() {
        s.title = m
            .input
            .pdf
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    if s.expected_pages > 0 && len != s.expected_pages {
        warnings.push(format!(
            "Edition mismatch: expected {} pages, found {len}",
            s.expected_pages
        ))
    }
    let out = m
        .out_dir
        .or(s.output.modules.clone())
        .unwrap_or_else(|| "modules".into());
    let stats_dir = m
        .statblocks_dir
        .or(s.references.get("adversaries").cloned())
        .unwrap_or_else(|| "statblocks".into());
    s.references.insert("adversaries".into(), stats_dir.clone());
    if !m.no_statblocks {
        let spec = match s.adversaries.as_slice() {
            [start, end] => Some(format!("{start}-{end}")),
            [] => [profile, id.as_str()]
                .into_iter()
                .find(|v| matches!(*v, "stonewalkers" | "stormlight-worldguide"))
                .map(str::to_owned),
            pages => Some(
                pages
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            ),
        };
        if let Some(spec) = spec {
            stats(&pdf, &spec, &stats_dir, Format::ObsidianInline)?;
        } else {
            ensure!(
                !m.extract_statblocks,
                "No adversary pages configured for {profile}"
            );
        }
    }
    let selected = m
        .input
        .pages
        .as_deref()
        .map(|v| range(v, len as usize))
        .transpose()?;
    let end = if s.end == 0 { len } else { s.end.min(len) };
    ensure!(s.start <= end, "Empty extraction range");
    fs::create_dir_all(&out)?;
    let mut pages = vec![];
    for p in s.start..=end {
        let mut ls = lines(&pdf, p)?;
        let (w, h) = pdf.pages()[p as usize - 1].base_dimensions();
        order(&mut ls, p, &s, w.into(), h.into(), &mut warnings);
        pages.push((p, ls));
    }
    let mut starts = vec![0];
    if s.collection {
        for (j, (_, ls)) in pages.iter().enumerate().skip(1) {
            if ls.iter().any(|l| l.size == 23.) {
                starts.push(j)
            }
        }
    }
    starts.push(pages.len());
    let catalog = art::candidates(&pdf);
    let mut report = format!("# {} extraction\n\n", s.title);
    let mut written = 0;
    let mut module_dirs = BTreeSet::new();
    let adventures: Vec<_> = starts
        .iter()
        .skip(1)
        .filter_map(|&j| pages.get(j))
        .filter_map(|(_, lines)| lines.iter().find(|l| l.size == 23.))
        .map(|l| l.text.clone())
        .collect();
    let mut roots = BTreeSet::new();
    for pair in starts.windows(2) {
        let chunk = &pages[pair[0]..pair[1]];
        let title = if s.collection {
            chunk[0]
                .1
                .iter()
                .find(|l| l.size == 23.)
                .map(|l| l.text.as_str())
                .filter(|t| *t != "Introduction")
                .unwrap_or(&s.title)
        } else {
            &s.title
        };
        ensure!(
            module_dirs.insert(safe(title).to_lowercase()),
            "Duplicate module directory for {title}"
        );
        let mut notes = build(title, chunk, &s);
        if s.collection {
            if title == s.title {
                notes[0].related_modules = adventures.clone()
            } else if pages[0].1.iter().any(|l| l.text == "Introduction") {
                notes[0].related_modules = vec![s.title.clone()]
            }
        }
        let sel: Vec<_> = notes
            .iter()
            .map(|n| {
                m.chapter
                    .is_none_or(|ch| n.ch == ch && matches!(n.kind, "scene" | "chapter"))
                    && selected.as_ref().is_none_or(|v| {
                        !matches!(n.kind, "module" | "chapter" | "introduction" | "appendix")
                            && v.iter().any(|p| *p >= n.start && *p <= n.end)
                    })
            })
            .collect();
        if !sel.iter().any(|v| *v) {
            continue;
        }
        let art = art::export(&catalog, chunk, &mut notes, &s, &out, &sel, &mut warnings)?;
        obsidian::render(&out, &mut notes, &art, &s, &sel, &mut warnings)?;
        let n = sel.iter().filter(|v| **v).count();
        written += n;
        report += &format!("## {title}\n\n{n} selected notes, {} assets\n\n", art.len());
        for (i, n) in notes.iter().enumerate() {
            if sel[i] {
                report += &format!("- {} {} (PDF {}–{})\n", n.kind, n.name, n.start, n.end)
            }
        }
        if m.chapter.is_none() && selected.is_none() {
            roots.insert(out.join(safe(if s.collection { &s.title } else { title })));
        }
    }
    ensure!(written > 0, "No matching chapter or pages");
    for root in roots {
        warnings.extend(validate(
            &root,
            s.obsidian.vault_root.as_deref().unwrap_or(&out),
        )?)
    }
    warnings.sort();
    warnings.dedup();
    report += "\n## Review\n\n";
    for w in &warnings {
        report += &format!("- {w}\n")
    }
    println!("{written} selected notes, {} warnings", warnings.len());
    if let Some(dir) = m.report_dir.or_else(repo) {
        fs::create_dir_all(&dir)?;
        ensure!(
            !dir.canonicalize()?.starts_with(out.canonicalize()?),
            "Report directory must be outside module output"
        );
        let path = dir.join(format!("{}.md", safe(&s.title)));
        fs::write(&path, &report)?;
        println!("{}", path.display());
        if profile == "cosmere" {
            fs::write(
                path.with_extension("suggested.yaml"),
                format!(
                    "extends: cosmere\ntitle: {:?}\nexpected_pages: {len}\nstart: {}\nend: {end}\n",
                    s.title, s.start
                ),
            )?
        }
    } else {
        println!("{report}")
    }
    ensure!(!m.strict || warnings.is_empty(), "Strict validation failed");
    Ok(())
}
fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Statblocks(a) => {
            let (pdf, id) = load(&a.input)?;
            stats(
                &pdf,
                a.input.pages.as_deref().unwrap_or(&id),
                &a.out_dir,
                a.format,
            )
        }
        Command::Module(m) => run(m),
        Command::Inspect(a) => {
            let (pdf, id) = load(&a)?;
            let tagged = pdf
                .xref()
                .get::<Dict>(pdf.xref().root_id())
                .is_some_and(|d| d.contains_key(b"StructTreeRoot".as_slice()));
            println!("Profile {id}, {} pages, tagged {tagged}", pdf.pages().len());
            let pages = if let Some(p) = a.pages {
                range(&p, pdf.pages().len())?
            } else {
                (1..=pdf.pages().len() as u32).collect()
            };
            for n in pages {
                println!("PDF page {n}");
                for a in assets(&pdf, n) {
                    println!("Image {:?} {:?}", a.obj_id(), dims(&a))
                }
                for l in lines(&pdf, n)? {
                    println!("{:.1} {:.1} {:.1} {}", l.x, l.y, l.size, l.text)
                }
            }
            Ok(())
        }
        Command::Validate {
            out_dir,
            vault_root,
            strict,
        } => {
            let v = validate(&out_dir, vault_root.as_deref().unwrap_or(&out_dir))?;
            for e in &v {
                println!("{e}")
            }
            println!("{} issues", v.len());
            ensure!(!strict || v.is_empty(), "Validation failed");
            Ok(())
        }
        Command::Review { report, config } => {
            let text = fs::read_to_string(report)?;
            println!("{}", text.split("## Review").last().unwrap_or(&text));
            let mut doc: yaml_serde::Value = if config.exists() {
                yaml_serde::from_str(&fs::read_to_string(&config)?)?
            } else {
                yaml_serde::from_str("{}")?
            };
            loop {
                println!(
                    "Enter symbols, aliases or headings followed by key=value (blank to save)"
                );
                let mut line = String::new();
                std::io::stdin().read_line(&mut line)?;
                if line.trim().is_empty() {
                    break;
                }
                if let Some((k, rest)) = line.trim().split_once(' ')
                    && matches!(k, "symbols" | "aliases" | "headings")
                    && let Some((a, b)) = rest.split_once('=')
                {
                    doc[k][a.trim()] = yaml_serde::Value::String(b.trim().into())
                } else {
                    println!("Invalid override")
                }
            }
            fs::write(config, yaml_serde::to_string(&doc)?)?;
            Ok(())
        }
    }
}
