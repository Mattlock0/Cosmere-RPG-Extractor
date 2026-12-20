use anyhow::{Result, ensure};
use clap::{Args, Parser, Subcommand};
use cosmere_rpg_extractor::handbook::{self, Lookup, Selection};
use cosmere_rpg_extractor::{
    modules::validate::validate,
    modules::{config::*, layout::*, *},
    shared::pdf::lines,
    statblocks::{Format, range, stats_for_source},
};
use hayro_syntax::{Pdf, object::Dict};
use std::{collections::BTreeSet, fs, path::PathBuf, sync::Arc};

#[derive(Parser)]
#[command(
    version,
    after_help = "Official Cosmere RPG corrections: https://www.cosmererpg.com/errata",
    about = "Extract Cosmere RPG handbooks, adventures and adversaries locally"
)]
struct Cli {
    /// Reuse local, disposable Handbook metadata across extraction runs.
    #[arg(long, global = true)]
    registry: bool,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Export adversaries from a known book or PDF page range.
    Statblocks(Stats),
    /// Generate an Obsidian library.
    Module(Module),
    /// Extract a rules reference into an Obsidian vault.
    Handbook(Handbook),
    /// Extract supported books in dependency order.
    Extract {
        #[arg(long, required = true)]
        all: bool,
        #[arg(long)]
        strict: bool,
    },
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
    #[arg(long, short, default_value = "output/statblocks")]
    out_dir: PathBuf,
    #[arg(long, short, value_enum, default_value = "obsidian-inline")]
    format: Format,
}
#[derive(Args)]
struct Handbook {
    #[command(flatten)]
    input: Input,
    #[arg(long, short, default_value = "output/Handbooks")]
    out_dir: PathBuf,
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long, default_value = "stormlight-handbook")]
    profile: String,
    #[arg(long, conflicts_with = "pages")]
    chapter: Option<u32>,
    #[arg(long)]
    strict: bool,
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
            if d.join("Cargo.toml").is_file()
                && d.join("src/cli.rs").is_file()
                && d.join("src/lib.rs").is_file()
            {
                return Some(PathBuf::from("output/reports"));
            }
        }
    }
    None
}
// Copy only from the user's copyrighted input directory, keeping PDF links
// resolvable when the generated output directory is opened as an Obsidian vault.
fn copy_sourcebooks(vault: &std::path::Path) -> Result<()> {
    let source = std::path::Path::new("copyrighted");
    if !source.is_dir() {
        return Ok(());
    }
    let target = vault.join("copyrighted");
    fs::create_dir_all(&target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        {
            let dest = target.join(entry.file_name());
            if entry.path().canonicalize().ok() != dest.canonicalize().ok() {
                fs::copy(entry.path(), dest)?;
            }
        }
    }
    Ok(())
}
fn book(m: Handbook, index: &mut Lookup, registry: bool) -> Result<()> {
    fs::create_dir_all(&m.out_dir)?;
    if m.out_dir == PathBuf::from("output/Handbooks") {
        copy_sourcebooks(PathBuf::from("output").as_path())?;
    }
    let (pdf, _) = load(&m.input)?;
    let s = settings(&m.profile, m.config.as_deref())?;
    let pages = m
        .input
        .pages
        .as_deref()
        .map(|p| range(p, pdf.pages().len()))
        .transpose()?;
    let mut warnings = vec![];
    if registry {
        index.forget(&s.title);
    }
    index.review.clear();
    let count = handbook::extract(
        &pdf,
        &m.input.pdf,
        &s,
        &m.out_dir,
        Selection {
            pages,
            chapter: m.chapter,
        },
        index,
        &mut warnings,
    )?;
    if registry && m.input.pages.is_none() && m.chapter.is_none() {
        index.save(&m.out_dir, &s.title)?;
    }
    warnings.sort();
    warnings.dedup();
    println!("{}: {count} notes, {} warnings", s.title, warnings.len());
    if let Some(dir) = repo() {
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join(format!("{}.md", safe(&s.title))),
            format!(
                "# {} extraction\n\n{count} notes\n\n{}\n\n## Review\n\n{}",
                s.title,
                cosmere_rpg_extractor::errata::reference(),
                warnings
                    .iter()
                    .chain(&index.review)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        )?;
    } else {
        for warning in warnings.iter().chain(&index.review) {
            eprintln!("{warning}");
        }
    }
    ensure!(!m.strict || warnings.is_empty(), "Strict validation failed");
    Ok(())
}
fn combined(strict: bool, registry: bool) -> Result<()> {
    let mut index = if registry {
        Lookup::load("output/Handbooks".as_ref())?
    } else {
        Lookup::default()
    };
    let mut count = 0;
    let mut files = fs::read_dir("copyrighted")?
        .map(|e| e.map(|x| x.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    files.sort();
    for file in &files {
        if file
            .file_name()
            .is_some_and(|x| x.eq_ignore_ascii_case("Stormlight Handbook.pdf"))
        {
            book(
                Handbook {
                    input: Input {
                        pdf: file.clone(),
                        pages: None,
                    },
                    out_dir: "output/Handbooks".into(),
                    config: None,
                    profile: "stormlight-handbook".into(),
                    chapter: None,
                    strict,
                },
                &mut index,
                registry,
            )?;
            count += 1;
        }
    }
    for file in files {
        if file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
            && matches!(
                detect(&file.to_string_lossy()),
                "stonewalkers" | "stormlight-scenarios"
            )
        {
            run(
                Module {
                    input: Input {
                        pdf: file,
                        pages: None,
                    },
                    out_dir: None,
                    config: None,
                    profile: None,
                    chapter: None,
                    extract_statblocks: false,
                    no_statblocks: false,
                    statblocks_dir: None,
                    report_dir: None,
                    strict,
                },
                Some(&index),
                registry,
            )?;
            count += 1;
        }
    }
    ensure!(count > 0, "No supported books found");
    Ok(())
}
fn run(m: Module, index: Option<&Lookup>, registry: bool) -> Result<()> {
    let (pdf, id) = load(&m.input)?;
    let profile = m.profile.as_deref().unwrap_or(&id);
    let mut s = settings(profile, m.config.as_deref())?;
    let len = pdf.pages().len() as u32;
    let mut warnings = vec![];
    let scanned;
    let index = if let Some(index) = index {
        index
    } else {
        let root = s
            .references
            .remove("handbooks")
            .unwrap_or_else(|| "output/Handbooks".into());
        scanned = if registry {
            Lookup::load(&root)?
        } else {
            Lookup::scan(&root)?
        };
        &scanned
    };
    let setting = if s.setting.is_empty() {
        "Stormlight"
    } else {
        &s.setting
    };
    (s.rules, s.conflicts) = index.candidates(setting);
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
        .unwrap_or_else(|| "output/modules".into());
    let stats_dir = m
        .statblocks_dir
        .or(s.references.get("adversaries").cloned())
        .unwrap_or_else(|| out.join(safe(&s.title)).join("Adversaries"));
    // Resolve links from the output vault, including adversaries from earlier books.
    if s.obsidian.vault_root.is_none() {
        let vault = out.parent().unwrap_or(&out);
        fs::create_dir_all(vault)?;
        s.obsidian.vault_root = Some(vault.to_path_buf());
    }
    if let Some(vault) = &s.obsidian.vault_root {
        copy_sourcebooks(vault)?;
    }
    s.references.insert("adversaries".into(), stats_dir.clone());
    // A collection can refer to creatures in Stonewalkers. Give that book its
    // own copy so links remain within the collection's adversary directory.
    if profile == "stormlight-scenarios" && !m.no_statblocks {
        let guide = PathBuf::from("copyrighted/Stormlight World Guide.pdf");
        if guide.is_file() {
            let input = Input {
                pdf: guide,
                pages: None,
            };
            let (pdf, _) = load(&input)?;
            stats_for_source(
                &pdf,
                "stormlight-worldguide",
                &stats_dir,
                Format::ObsidianInline,
                "stormlight-worldguide",
            )?;
        }
        let source = out.join("Stonewalkers").join("Adversaries");
        if !source.is_dir() {
            let book = PathBuf::from("copyrighted/Stonewalkers.pdf");
            if book.is_file() {
                let input = Input {
                    pdf: book,
                    pages: None,
                };
                let (pdf, _) = load(&input)?;
                stats_for_source(
                    &pdf,
                    "stonewalkers",
                    &source,
                    Format::ObsidianInline,
                    "stonewalkers",
                )?;
            }
        }
        if source.is_dir() {
            fs::create_dir_all(&stats_dir)?;
            for entry in fs::read_dir(source)? {
                let entry = entry?;
                if entry.file_type()?.is_file() {
                    fs::copy(entry.path(), stats_dir.join(entry.file_name()))?;
                }
            }
        }
    }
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
            stats_for_source(&pdf, &spec, &stats_dir, Format::ObsidianInline, profile)?;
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
    let mut report = format!(
        "# {} extraction\n\n{}\n\n",
        s.title,
        cosmere_rpg_extractor::errata::reference()
    );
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
        cosmere_rpg_extractor::errata::adventure(&s.title, &mut notes);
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
    let cli = Cli::parse();
    if matches!(
        &cli.command,
        Command::Handbook(_)
            | Command::Extract { .. }
            | Command::Module(_)
            | Command::Statblocks(_)
    ) {
        use cosmere_rpg_extractor::errata_site::{self, URL, VERSION};
        eprintln!("Official errata {VERSION} · {URL}");
        if let Err(reason) = errata_site::check() {
            eprintln!("warning: {reason}. Continuing with bundled errata {VERSION}.");
        }
    }
    let registry = cli.registry;
    match cli.command {
        Command::Statblocks(a) => {
            let (pdf, id) = load(&a.input)?;
            stats_for_source(
                &pdf,
                a.input.pages.as_deref().unwrap_or(&id),
                &a.out_dir,
                a.format,
                &id,
            )
        }
        Command::Module(m) => run(m, None, registry),
        Command::Handbook(m) => {
            let mut index = if registry {
                Lookup::load(&m.out_dir)?
            } else {
                Lookup::default()
            };
            book(m, &mut index, registry)
        }
        Command::Extract { all: _, strict } => combined(strict, registry),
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
