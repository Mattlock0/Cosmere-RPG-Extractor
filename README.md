# cosmere-rpg-extractor

A native Rust CLI and library for extracting Cosmere RPG handbooks, adversaries and adventures into Obsidian. Supply local PDFs. Run these PowerShell commands from the repository root.

## Build and extract

Run `cargo run extract --all` for a full extraction. The [source configuration](sources.yaml) explicitly lists which PDFs each extractor uses, their profiles, statblock page ranges, per-source `out_dir` destinations, `vault_root`, the vault-relative `pdf_dir`, and the optional `report_dir`. Edit that file or pass `--sources path/to/sources.yaml` to use a different assignment. Configured PDFs that are absent locally are skipped by the combined command. Later statblock entries take precedence when filenames overlap. This project's default `dev` profile uses the release optimization level (`opt-level = 3`) while retaining debug symbols and runtime checks. Cargo still places the executable in `target/debug`. The first optimized build takes longer. Plain `cargo test` uses unoptimized builds.

To build and invoke the release executable directly, use these commands.

```powershell
cargo build --release --locked
$extractor = '.\target\release\cosmere-rpg-extractor.exe'

& $extractor statblocks --pdf 'copyrighted/Stormlight World Guide.pdf'
& $extractor handbook --pdf 'copyrighted/Stormlight Handbook.pdf'
& $extractor extract --all
& $extractor module --pdf copyrighted/Stonewalkers.pdf
& $extractor module --pdf 'copyrighted/Stormlight Scenarios.pdf'
& $extractor validate --out-dir output/Stormlight/Modules --vault-root output --strict
```

Extraction shows live progress only in a terminal. The final summary counts distinct files written during the run, including copied PDFs, artwork and review reports, and gives total elapsed time. Registry metadata and unchanged PDFs skipped during copying are excluded. See [extraction performance](docs/performance.md) for benchmark results and fidelity checks. PDF decoding uses up to eight independent readers. Set `$env:RAYON_NUM_THREADS = '4'` to limit parallelism on machines with less memory.

## Official errata

The extractor uses the [publisher’s Cosmere RPG errata](https://www.cosmererpg.com/errata). Cargo builds and CLI extraction runs check the page with system curl, with a seven-second timeout. An unavailable site, missing curl or unrecognized publisher revision produces a warning even in strict mode. No PDF, note or registry data leaves the computer.

The bundled v1.03 corrections cover the Stormlight Handbook, Stonewalkers, Stormlight Scenarios and supported adversary statblocks. Extraction applies reviewed corrections locally before rendering links, talent trees and statblocks. The source PDFs, original page embeds and raw text exports remain unchanged. The website check never installs new rules. When a revision changes, review the new entries against the affected books and update the matching rules and tests in `src/errata.rs` before changing the version in `src/errata_site.rs`.

## Handbook notes

Place PDFs in `copyrighted/` and run `extract --all` from the project folder to process the supported Handbook before Stonewalkers and Stormlight Scenarios. The standalone `handbook` command accepts `--chapter`, `--pages`, `--profile`, `--config`, `--strict` and `--out-dir`. Start with a full run into a clean destination. Back up an older extraction before switching layouts because regeneration leaves obsolete files in place.

Open `output/Stormlight/Handbooks/Stormlight Handbook/Stormlight Handbook.md`. Each Path or Surge note contains its talent tree and individual talent headings. Ancestry talents share a separate note. Generic sections stay inside their chapter, step or path by default. Referenced sections get their own note unless the profile sets their heading to `inline`. Use `standalone` to keep an unreferenced section separate.

`Chapters/Glossary and Index.md` links directly to corresponding notes and headings, including titles with action costs or qualifying text. Other entries link to printed page references in the source PDF. An explicitly labeled index page is the fallback when the book gives no rule page.

`Rules/Items/Equipment.md` keeps ordinary purchases in a single table. Rows with descriptions link to individual Item notes. Weapons, armor and fabrials also have linked notes. Variants share an item file with one heading per table row. Actions and skills use plain filenames with the activation or attribute in the body.

The extractor reads each rectangle in `table_regions` independently. Coordinates are PDF points from the top left. Set column cuts just before each column after the first. Use `source_panels` for connected graphics whose relationships require the original page. Optional `card_columns` preserve the searchable text of boxed clues alongside the diagram. Keep the source PDF in the configured `pdf_dir` within the vault for diagrams and worked sheets.

To include the local Handbook in the release tests, set `$env:COSMERE_TEST_BOOKS='1'` and run `cargo test --release --locked` from the repository root with the PDF in `copyrighted/`. After extracting, check the generated tables and diagrams against their source pages. Strict validation detects broken destinations and empty tables but cannot verify the meaning of every link.

The Handbook profile maps illustrations by PDF page and image object number to a filename and target rule. Check both against a rendered page when adding an edition. For event cards with drawn slots, specify the verified count in `event_slots`.

Rule IDs stay in memory by default. A standalone Module run reads filenames, aliases and Markdown headings from the configured Handbook output directories or the `references.handbooks` directory. Character creation dependencies are wikilinks. A page selection regenerates the complete file containing each selected heading.

For a local multi-book session, pass --registry to handbook, extract --all or module. Full Handbook runs write one replaceable YAML file per source in output/Stormlight/Handbooks/.cosmere-registry/. It holds IDs, names, settings, types and destinations, with no rule bodies. Subsequent runs with the flag load the files and check destinations against the vault. Partial runs leave the cache unchanged. The directory is ignored by Git. Delete it after the session to discard all cached IDs. Keep extracted notes and reports local too.

Repeated names are resolved at the point of use. Setting, preferred rule targets and nearby qualifiers distinguish overlapping names. Unresolved references stay plain and appear in the report. Tree diagrams use the written prerequisites. Reviewed differences between the printed diagram and the text appear in the local extraction report.

Cargo downloads dependencies on the first build. Extraction itself runs offline. The old standalone executable has been retired. To migrate a statblock command, replace its executable with `cosmere-extractor statblocks` and keep the original flags.

The default statblock format is `obsidian-inline`. Other formats are `obsidian-frontmatter`, `yaml` and `raw`. Use `--pages stonewalkers` (136–170), `--pages stormlight-worldguide` (191–269) or a physical PDF range such as `--pages 136-138,140`. The source configuration also defines the `advanced-adversaries` and `stormlight-handbook` presets. Standalone commands use the configured entry for an exact PDF filename; use `--pages`, `--profile`, or `--out-dir` for explicit overrides. An unconfigured source needs an explicit `--out-dir`, and any applicable profile or page range. For rendered statistics import the [Cosmere RPG Adversary layout](resources/Cosmere-RPG-Adversary.json) into Fantasy Statblocks. Adventure notes use native Obsidian features.

Mistborn statblocks are configured independently of adventure and Handbook extraction. Run `statblocks --pdf` for `Mistborn Legacy.pdf`, `Mistborn Handbook.pdf` (animal companions), and `Mistborn World Guide.pdf`, in that order. Their shared destination is `output/Mistborn/Adversaries`, with the World Guide taking precedence for matching filenames. The adversary layout combines Surge Skills and Metallic Art Skills under Invested Skills, preserving rank and metal qualifiers. New notes use `invested_skills`; the layout also reads the older `surge_skills` and `metallic_art_skills` fields. The character layout includes both types under Invested Skills when entered in `skill_ranks` or `skill_modifiers`.

[Mistborn Scenarios](profiles/mistborn-scenarios.yaml) includes six independent Modules and a shared introduction. Run `cosmere-rpg-extractor module --pdf "copyrighted/Mistborn Scenarios.pdf" --strict` and open `output/Mistborn/Modules/Mistborn Scenarios/Mistborn Scenarios.md`. Map galleries link to the original PDF for labels and scale. The profile records the investigation diagram connections and the page that needs raster streams excluded during text decoding.

Mistborn Legacy is supported as a single nine-chapter Module with appendix notes, setting-specific adversary references, native map artwork, and source-page handouts. Run `cosmere-rpg-extractor module --pdf "copyrighted/Mistborn Legacy.pdf" --strict` from the repository root. Open `output/Mistborn/Modules/Mistborn Legacy/Mistborn Legacy.md` in the configured vault. Physical PDF pages, independently selected map objects, event tracks, and Handbook fallbacks are configured in [the Mistborn Legacy profile](profiles/mistborn-legacy.yaml).

## Output

Run from the directory containing `sources.yaml` and the configured PDF inputs. Italic book titles link to available books or module notes. Bold adversaries and bold italic items use matching statblocks, with Handbook page references for configured equipment without a note. Stonewalkers uses book-specific table columns and Mermaid diagrams for the chapter overview and the battle. Event cards become checklists.

Start with `output/Stormlight/Modules/Stonewalkers/Stonewalkers.md`. For a collection, the book folder contains its introduction and a subfolder per adventure. For example, `Stormlight/Modules/Stormlight Scenarios/Stormlight Scenarios.md` links to seven adventures. Open `output/` as the vault root. The Handbooks, Modules and Adversaries directories are all under `Stormlight/`. Set `out_dir` for each source and `vault_root` in `sources.yaml` to choose other destinations, including another setting namespace. The extractor copies configured PDFs and explicit standalone inputs into `pdf_dir`, relative to `vault_root`. The standalone `statblocks` command uses the source’s `out_dir`. Standalone Module runs use their configured `statblocks_dir` and extract their configured dependencies in the same priority order as a combined run. Use `--out-dir` or `--statblocks-dir` to specify a different destination. Handbook and Module output and references must be inside the selected vault.

Generated paths are overwritten on every run. Store GM notes separately. Obsolete files remain on disk. Module extraction regenerates adversary statblocks by default for books with a known or configured adversary range. Use `--statblocks-dir` to choose a destination or `--no-statblocks` to reuse existing notes. The previous `--extract-statblocks` flag remains supported.

Import the [Cosmere RPG Item layout](resources/Cosmere-RPG-Item.json) into Fantasy Statblocks for item notes. The inline block includes the description and any named unique traits, along with their introductory and closing text. Missing prices and weights display as an em dash. Conditional fields appear only when supplied by the book.

Illustrations with a PDF soft mask are exported as PNGs with the source transparency. Unmasked JPEG illustrations retain the original JPEG stream. Other supported images and maps use lossless PNGs at native dimensions. Review images before sharing them. A module gets galleries only for the asset types it contains. Modules without assets have no Assets folder.

## Profiles and overrides

Built-in profiles live in [profiles](profiles). Rebuild after changing embedded data. For local changes, use `--config cosmere.local.yaml` with any subset of the following keys. Paths are relative to the working directory unless absolute.

```yaml
output:
  modules: D:/Vault/Modules
references:
  adversaries: D:/Vault/Adversaries
  items: D:/Vault/Items
  conditions: D:/Vault/Conditions
obsidian:
  vault_root: D:/Vault
  embed_statblocks: true
  scene_contents_threshold: 3
symbols:
  '#OPPORTUNITY#': '[Opportunity]'
aliases:
  bandits: Bandit
page_columns:
  23: 2
headings:
  Shelter From the Storm: scene
maps:
  '1.2': [Shelter From the Storm, Bandit Ambush]
```

CLI flags override personal settings, which override the selected profile and base Cosmere YAML. Use `--profile path/to/book.yaml` for a custom profile extending `cosmere`. Unknown books use the common layout and generate a suggested YAML file alongside their report. A book with a different edition or a different layout may require adjustments.

Page keys are physical PDF pages starting at one. The offset converts those to printed page numbers. Heading roles include `chapter`, `scene`, `ignore` and `section`. Use `corrections` for page-specific text replacements, `images` for explicit `map:Name`, `handout:Name`, `portrait:Name` or `skip` entries, and `image_index` for a zero-based choice among candidate rasters sorted by descending area. Inspect the result when tuning profiles. The shared symbol dictionary is in [data/icon_map.yaml](data/icon_map.yaml).

## Inspection and diagnostics

```powershell
& $extractor inspect --pdf copyrighted/Stonewalkers.pdf --pages 23,32
& $extractor module --pdf copyrighted/Stonewalkers.pdf --chapter 1
& $extractor module --pdf copyrighted/Stonewalkers.pdf --pages 23-26
& $extractor review --report output/reports/Stonewalkers.md --config cosmere.local.yaml
& $extractor module --pdf copyrighted/Stonewalkers.pdf --config cosmere.local.yaml --strict
```

Partial runs regenerate matching complete scene notes and required maps. Start with a full run for complete navigation. Chapter selection includes the chapter note. Physical page selection skips aggregate indexes. Both modes analyze the book to resolve links.

Reports are written to `report_dir` from `sources.yaml`. Use `--report-dir` to choose another directory outside the module output. Omit `report_dir` or set it to `null` to print diagnostics in the terminal. `validate` uses the configured `vault_root` unless you pass `--vault-root`. Review accepts lines such as `symbols U+E001=Special` or `aliases scouts=Scout`. A blank line saves the YAML file. Rerun extraction to apply it.

Strict mode returns failure for reported warnings. Validation checks files, heading destinations and duplicate scene image embeds. It cannot certify transcription accuracy, semantic link matches, typography, table grouping or image suitability. Unknown vector artwork can be indistinguishable from decorations. Image-only PDFs require a separate OCR workflow.

## Tests

```powershell
cargo test --release --locked
$env:COSMERE_TEST_BOOKS = '1'
cargo test --release --locked --test extraction
```

Synthetic tests need no sourcebooks. The second command enables local adventure checks when the PDFs exist under `copyrighted/`. The original opt-in statblock snapshot harness remains in `src/test_copyrighted.rs`. Keep PDFs, extracted content, local snapshots and personal vault settings out of version control.

