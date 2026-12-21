use anyhow::{Result, ensure};
use clap::{Args, Parser, Subcommand};
use cosmere_rpg_extractor::handbook::{self, Lookup, Selection};
use cosmere_rpg_extractor::{
    modules::validate::validate,
    modules::{config::*, layout::*, *},
    shared::pdf::{lines, ordered_pages},
    statblocks::{Format, module_stats, range, stats_for_source},
};
use cosmere_rpg_extractor::{progress, sources::Sources};
use hayro_syntax::{Pdf, object::Dict};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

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
    /// Explicit PDF assignments and page ranges (defaults to sources.yaml).
    #[arg(long, global = true)]
    sources: Option<PathBuf>,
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
    #[arg(long, short)]
    out_dir: Option<PathBuf>,
    #[arg(long, short, value_enum, default_value = "obsidian-inline")]
    format: Format,
}
#[derive(Args)]
struct Handbook {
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
fn load(input: &Input) -> Result<Pdf> {
    Pdf::new(Arc::new(fs::read(&input.pdf)?)).map_err(|e| anyhow::anyhow!("PDF: {e:?}"))
}
fn identical_pdf(source: &std::path::Path, destination: &std::path::Path) -> std::io::Result<bool> {
    use std::io::Read;
    let mut input = fs::File::open(source)?;
    let mut output = fs::File::open(destination)?;
    let mut remaining = input.metadata()?.len();
    if remaining != output.metadata()?.len() {
        return Ok(false);
    }
    let mut left = vec![0; 256 * 1024];
    let mut right = vec![0; left.len()];
    while remaining > 0 {
        let size = remaining.min(left.len() as u64) as usize;
        input.read_exact(&mut left[..size])?;
        output.read_exact(&mut right[..size])?;
        if left[..size] != right[..size] {
            return Ok(false);
        }
        remaining -= size as u64;
    }
    Ok(true)
}

// Copy configured sourcebooks and the explicit standalone input for PDF links.
fn copy_sourcebooks(
    sources: &Sources,
    vault: &Path,
    input: Option<&Path>,
    copied: &mut BTreeSet<PathBuf>,
) -> Result<()> {
    let target = vault.join(&sources.pdf_dir);
    fs::create_dir_all(&target)?;
    if !copied.insert(target.canonicalize()?) {
        return Ok(());
    }
    let files: BTreeSet<_> = sources
        .pdfs()
        .chain(input)
        .filter(|file| file.is_file())
        .collect();
    let mut destinations = BTreeMap::new();
    for source in files {
        let name = source
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("PDF has no filename: {}", source.display()))?;
        let dest = target.join(name);
        let source = source.canonicalize()?;
        if let Some(first) = destinations.insert(dest.clone(), source.clone()) {
            ensure!(
                identical_pdf(&first, &source)?,
                "Conflicting source PDF filenames: {} and {}",
                first.display(),
                source.display()
            );
        }
        if !dest.is_file()
            || (source != dest.canonicalize()? && !identical_pdf(&source, &dest).unwrap_or(false))
        {
            fs::copy(&source, &dest)?;
            progress::written(&dest);
        }
    }
    Ok(())
}

fn configured_vault(out: &Path, vault: &Path) -> Result<()> {
    fs::create_dir_all(vault)?;
    fs::create_dir_all(out)?;
    ensure!(
        out.canonicalize()?.starts_with(vault.canonicalize()?),
        "Output directory {} must be inside the configured vault root {}",
        out.display(),
        vault.display()
    );
    Ok(())
}

fn configured_lookup(sources: &Sources, vault: &Path, registry: bool) -> Result<Lookup> {
    let mut lookup = Lookup::default();
    let roots: BTreeSet<_> = sources
        .handbooks
        .iter()
        .map(|source| source.out_dir.clone())
        .collect();
    let base = vault.canonicalize()?;
    for root in roots {
        if root.is_dir() && root.canonicalize()?.starts_with(&base) {
            let entries = if registry {
                Lookup::load_in(&root, vault)?
            } else {
                Lookup::scan_in(&root, vault)?
            };
            lookup.extend(entries);
        }
    }
    for source in &sources.handbooks {
        lookup.configure(&settings(&source.profile, None)?);
    }
    Ok(lookup)
}

fn book(
    m: Handbook,
    sources: &Sources,
    index: Option<&mut Lookup>,
    registry: bool,
    copied: &mut BTreeSet<PathBuf>,
) -> Result<()> {
    let source = sources.handbook(&m.input.pdf);
    let out = m
        .out_dir
        .or_else(|| source.map(|source| source.out_dir.clone()))
        .ok_or_else(|| {
            anyhow::anyhow!("Configure this Handbook in sources.yaml or supply --out-dir")
        })?;
    let pdf = load(&m.input)?;
    let profile = m
        .profile
        .as_deref()
        .or_else(|| source.map(|source| source.profile.as_str()))
        .unwrap_or("cosmere");
    let mut s = settings(profile, m.config.as_deref())?;
    let vault = s
        .obsidian
        .vault_root
        .clone()
        .unwrap_or_else(|| sources.vault_root.clone());
    configured_vault(&out, &vault)?;
    s.obsidian.vault_root = Some(vault.clone());
    s.obsidian.pdf_dir = Some(sources.pdf_dir.clone());
    copy_sourcebooks(sources, &vault, Some(&m.input.pdf), copied)?;
    let mut local;
    let index = if let Some(index) = index {
        index
    } else {
        local = if registry {
            Lookup::load_in(&out, &vault)?
        } else {
            Lookup::default()
        };
        &mut local
    };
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
        &out,
        Selection {
            pages,
            chapter: m.chapter,
        },
        index,
        &mut warnings,
    )?;
    if registry && m.input.pages.is_none() && m.chapter.is_none() {
        index.save(&out, &s.title)?;
    }
    warnings.sort();
    warnings.dedup();
    println!("{}: {count} notes, {} warnings", s.title, warnings.len());
    if let Some(dir) = &sources.report_dir {
        fs::create_dir_all(&dir)?;
        progress::write(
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
fn combined(sources: &Sources, strict: bool, registry: bool) -> Result<()> {
    fs::create_dir_all(&sources.vault_root)?;
    let mut index = if registry {
        configured_lookup(sources, &sources.vault_root, true)?
    } else {
        Lookup::default()
    };
    let mut copied = BTreeSet::new();
    let mut count = 0;
    for source in &sources.handbooks {
        if !source.pdf.is_file() {
            continue;
        }
        book(
            Handbook {
                input: Input {
                    pdf: source.pdf.clone(),
                    pages: None,
                },
                out_dir: Some(source.out_dir.clone()),
                config: None,
                profile: Some(source.profile.clone()),
                chapter: None,
                strict,
            },
            sources,
            Some(&mut index),
            registry,
            &mut copied,
        )?;
        count += 1;
    }
    let mut cached = BTreeMap::new();
    for source in &sources.statblocks {
        if !source.pdf.is_file() {
            continue;
        }
        let input = Input {
            pdf: source.pdf.clone(),
            pages: None,
        };
        let pdf = load(&input)?;
        if let Some(module) = sources.modules.iter().find(|m| m.pdf == source.pdf) {
            let s = settings(&module.profile, None)?;
            let len = pdf.pages().len() as u32;
            let end = if s.end == 0 { len } else { s.end.min(len) };
            let lines = module_stats(
                &pdf,
                &source.pages,
                &source.out_dir,
                &source.profile,
                s.start..=end,
            )?;
            cached.insert(source.pdf.clone(), lines);
        } else {
            stats_for_source(
                &pdf,
                &source.pages,
                &source.out_dir,
                Format::ObsidianInline,
                &source.profile,
            )?;
        }
        copy_sourcebooks(sources, &sources.vault_root, None, &mut copied)?;
        count += 1;
    }
    // All shared destinations must exist before any Module links are rendered.
    for source in &sources.modules {
        if !source.pdf.is_file() {
            continue;
        }
        run(
            Module {
                input: Input {
                    pdf: source.pdf.clone(),
                    pages: None,
                },
                out_dir: Some(source.out_dir.clone()),
                config: None,
                profile: Some(source.profile.clone()),
                chapter: None,
                extract_statblocks: false,
                no_statblocks: true,
                statblocks_dir: Some(source.statblocks_dir.clone()),
                report_dir: None,
                strict,
            },
            sources,
            Some(&index),
            registry,
            &mut copied,
            cached.remove(&source.pdf).unwrap_or_default(),
        )?;
        count += 1;
    }
    ensure!(count > 0, "No configured source files found");
    Ok(())
}
fn module_statblock_spec(s: &Settings) -> Option<String> {
    match s.adversaries.as_slice() {
        [start, end] => Some(format!("{start}-{end}")),
        [] => None,
        pages => Some(
            pages
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(","),
        ),
    }
}

fn run(
    m: Module,
    sources: &Sources,
    index: Option<&Lookup>,
    registry: bool,
    copied: &mut BTreeSet<PathBuf>,
    mut cached: BTreeMap<u32, Vec<Line>>,
) -> Result<()> {
    let pdf = load(&m.input)?;
    let module = sources.module(&m.input.pdf);
    let profile = m
        .profile
        .as_deref()
        .or_else(|| module.map(|source| source.profile.as_str()))
        .unwrap_or("cosmere");
    let mut s = settings(profile, m.config.as_deref())?;
    let len = pdf.pages().len() as u32;
    let mut warnings = vec![];
    let out = m
        .out_dir
        .or(s.output.modules.clone())
        .or_else(|| module.map(|source| source.out_dir.clone()))
        .ok_or_else(|| {
            anyhow::anyhow!("Configure this Module in sources.yaml or supply --out-dir")
        })?;
    let vault = s
        .obsidian
        .vault_root
        .clone()
        .unwrap_or_else(|| sources.vault_root.clone());
    configured_vault(&out, &vault)?;
    s.obsidian.vault_root = Some(vault.clone());
    s.obsidian.pdf_dir = Some(sources.pdf_dir.clone());
    let scanned;
    let index = if let Some(index) = index {
        index
    } else {
        scanned = if let Some(root) = s.references.remove("handbooks") {
            if registry {
                Lookup::load_in(&root, &vault)?
            } else {
                Lookup::scan_in(&root, &vault)?
            }
        } else {
            configured_lookup(sources, &vault, registry)?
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
    let stats_dir = m
        .statblocks_dir
        .or(s.references.get("adversaries").cloned())
        .or_else(|| module.map(|source| source.statblocks_dir.clone()));
    copy_sourcebooks(sources, &vault, Some(&m.input.pdf), copied)?;
    if let Some(dir) = &stats_dir {
        s.references.insert("adversaries".into(), dir.clone());
    }
    let end = if s.end == 0 { len } else { s.end.min(len) };
    ensure!(s.start <= end, "Empty extraction range");
    if !m.no_statblocks {
        let own = sources.statblock(&m.input.pdf);
        let configured = own.map(|source| source.pages.clone());
        let spec = if m.config.is_some() || m.profile.is_some() {
            module_statblock_spec(&s).or(configured)
        } else {
            configured.or_else(|| module_statblock_spec(&s))
        };
        let mut extracted = false;
        let destination = || {
            stats_dir.as_deref().ok_or_else(|| {
                anyhow::anyhow!(
                    "Configure statblocks_dir in sources.yaml or supply --statblocks-dir"
                )
            })
        };
        if own.is_none()
            && let Some(spec) = &spec
        {
            cached = module_stats(&pdf, spec, destination()?, profile, s.start..=end)?;
            extracted = true;
        }
        // Follow the same precedence as combined extraction, including the Module's own statblocks.
        for source in &sources.statblocks {
            if own.is_some_and(|own| own.pdf == source.pdf) {
                if let Some(spec) = &spec {
                    cached =
                        module_stats(&pdf, spec, destination()?, &source.profile, s.start..=end)?;
                    extracted = true;
                }
            } else if module.is_some_and(|module| module.statblocks.contains(&source.profile))
                && source.pdf.is_file()
            {
                let input = Input {
                    pdf: source.pdf.clone(),
                    pages: None,
                };
                let pdf = load(&input)?;
                stats_for_source(
                    &pdf,
                    &source.pages,
                    destination()?,
                    Format::ObsidianInline,
                    &source.profile,
                )?;
                extracted = true;
            }
        }
        ensure!(
            !m.extract_statblocks || extracted,
            "No adversary pages configured for {profile}"
        );
    }
    let selected = m
        .input
        .pages
        .as_deref()
        .map(|v| range(v, len as usize))
        .transpose()?;
    let mut pages = vec![];
    let missing: Vec<_> = (s.start..=end)
        .filter(|p| !cached.contains_key(p))
        .collect();
    let text_pdf = cosmere_rpg_extractor::shared::pdf::text_copy(&pdf, &s.text_only_pages)?;
    for (p, result) in ordered_pages(
        text_pdf.as_ref().unwrap_or(&pdf),
        "Reading Module pages",
        missing,
        lines,
    ) {
        cached.insert(p, result?);
    }
    for (p, mut ls) in cached {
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
        warnings.extend(validate(&root, &vault)?)
    }
    warnings.sort();
    warnings.dedup();
    report += "\n## Review\n\n";
    for w in &warnings {
        report += &format!("- {w}\n")
    }
    println!("{written} selected notes, {} warnings", warnings.len());
    if let Some(dir) = m.report_dir.or_else(|| sources.report_dir.clone()) {
        fs::create_dir_all(&dir)?;
        ensure!(
            !dir.canonicalize()?.starts_with(out.canonicalize()?),
            "Report directory must be outside module output"
        );
        let path = dir.join(format!("{}.md", safe(&s.title)));
        progress::write(&path, &report)?;
        println!("{}", path.display());
        if profile == "cosmere" {
            progress::write(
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
    use cosmere_rpg_extractor::errata_site::{self, URL, VERSION};
    let started = std::time::Instant::now();
    let check = if matches!(
        &cli.command,
        Command::Handbook(_)
            | Command::Extract { .. }
            | Command::Module(_)
            | Command::Statblocks(_)
    ) {
        progress::enable();
        eprintln!("Checking official errata {VERSION} · {URL}");
        Some(std::thread::spawn(errata_site::check))
    } else {
        None
    };
    let result = execute(cli);
    if let Some(check) = check {
        if !check.is_finished() {
            eprintln!("Waiting for official errata check");
        }
        if let Err(reason) = check.join().unwrap_or(Err("errata check failed")) {
            eprintln!("warning: {reason}. Continuing with bundled errata {VERSION}.");
        }
        println!(
            "Wrote {} files in {:.2}s",
            progress::finish(),
            started.elapsed().as_secs_f64()
        );
    }
    result
}

fn execute(cli: Cli) -> Result<()> {
    let registry = cli.registry;
    let sources = Sources::load(cli.sources.as_deref())?;
    match cli.command {
        Command::Statblocks(a) => {
            let pdf = load(&a.input)?;
            let source = sources.statblock(&a.input.pdf);
            let preset = a
                .input
                .pages
                .as_deref()
                .and_then(|pages| sources.preset(pages));
            let spec = preset
                .map(|source| source.pages.as_str())
                .or(a.input.pages.as_deref())
                .or_else(|| source.map(|source| source.pages.as_str()))
                .ok_or_else(|| {
                    anyhow::anyhow!("Use --pages for an unconfigured statblock source")
                })?;
            let profile = source
                .or(preset)
                .map_or("cosmere", |source| source.profile.as_str());
            let out = a
                .out_dir
                .or_else(|| source.or(preset).map(|source| source.out_dir.clone()))
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "Configure this statblock source in sources.yaml or supply --out-dir"
                    )
                })?;
            stats_for_source(&pdf, spec, &out, a.format, profile)
        }
        Command::Module(m) => run(
            m,
            &sources,
            None,
            registry,
            &mut BTreeSet::new(),
            BTreeMap::new(),
        ),
        Command::Handbook(m) => book(m, &sources, None, registry, &mut BTreeSet::new()),
        Command::Extract { all: _, strict } => combined(&sources, strict, registry),
        Command::Inspect(a) => {
            let pdf = load(&a)?;
            let tagged = pdf
                .xref()
                .get::<Dict>(pdf.xref().root_id())
                .is_some_and(|d| d.contains_key(b"StructTreeRoot".as_slice()));
            println!("{} pages, tagged {tagged}", pdf.pages().len());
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
            let v = validate(
                &out_dir,
                vault_root.as_deref().unwrap_or(&sources.vault_root),
            )?;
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
