## Agent skills

### Issue tracker

Issues and specs are tracked as local Markdown files under `.scratch/`.
See `docs/agents/issue-tracker.md`.

### Triage labels

Use the five default triage labels in each issue's Status field.
See `docs/agents/triage-labels.md`.

### Domain docs

This is a single-context repository with a root glossary and shared ADRs.
See `docs/agents/domain.md`.

## Cosmere extractor

These conventions apply to the `cosmere-rpg-extractor` code and its generated vaults. Read the extractor README, root glossary and relevant decisions in `docs/adr/0001` through `0004` before changing the workflow. Keep unrelated application work separate.

### Architecture and coding standards

- Maintain one native Rust CLI and library. Share PDF positioning, normalization, glyph interpretation and image handling. Keep Handbook, Module and statblock parsing independently callable. Put edition-specific boundaries, corrections, artwork selections and reviewed exceptions in the book profile. Avoid scattering page numbers, chapter ordinals and title comparisons through shared code.
- Preserve source structure before rendering Markdown. Separate detection, classification, ownership, destination assignment and rendering. Resolve ownership and heading collisions over the full book before filtering pages. A partial run rewrites the whole owning note and must preserve unrelated sections and stable destinations.
- Extract Handbooks before Modules. Keep each Handbook in its own namespace. Consolidating equivalent rules across books is a separate workflow that must preserve provenance and flag mechanical differences. A shared name alone is insufficient evidence.
- Keep IDs internal. Default to an in-memory lookup. With `--registry`, store only disposable lookup metadata per book in the Git-ignored `.cosmere-registry/` directory. Check cached destinations against the vault. Standalone Module extraction must work from filenames, aliases and headings without that cache. Use wikilinks for step dependencies.
- Keep source PDFs, extracted material, artwork, registries, audits and real-book fixtures local and out of Git. Use synthetic examples in tracked tests. Check `git status` and ignore rules before staging. Never commit generated content.

### Obsidian output

- Use plain, linkable filenames. Put activation costs and skill attributes at the start of the body. Check all folders for cost glyphs, including actions classified as sections. Use chapter names under Rules. Omit duplicate H1s, the `title` property, rule IDs, hidden ID comments and repeated section citations. Keep source/page metadata, intentional PDF references and glossary fallbacks.
- Prefer headings inside the owning chapter, step or Path for generic sections. A reference can target a heading. Review short standalone introductions alongside their following subsections before splitting them. Keep independently useful reference notes and group related chapter embeds under a single foldable heading. Avoid duplicating a heading already supplied by the chapter.
- Keep Talents and trees within their Path or Surge, with ancestry talents together. Use one glossary with individually linkable headings. Preserve distinct qualified meanings. Link reviewed matches to existing notes or headings and give unmatched entries their printed page references. Distinguish printed pages from PDF indices.
- Keep simple purchases in the Equipment table. Give described or mechanical Items linked notes and group variants by heading. Preserve price, quantity, traits and descriptions. Escape wikilink pipes in Markdown tables. Render event tracks as interactive Markdown tasks with the correct slot types and counts.
- Match complete phrases before individual words. Use setting, chapter, Path, qualifiers and reviewed preferences to resolve actual references. Keep unresolved text readable and report the source location and candidates. Repeated names in a lookup alone do not constitute a broken link. Avoid arbitrary first matches and partial links inside longer labels.

### PDF fidelity and verification

- Inspect representative rendered pages alongside positioned text, font families, sizes and geometry. Check column shifts, wrapped cells, sidebars, decorative quotations, captions and icons across the edition. Do not infer headings from font size alone. Reuse the symbol dictionary and give non-Unicode mechanics readable labels.
- Compare exported illustrations visually with the PDF, filename and destination. Page decoration can be the largest image. A plate may contain multiple narrow figures or no rule text. For VTT maps preserve native pixels and markings without reconstructing a page. Report missing assets.
- Compare tree strokes with written prerequisites independently. Check shared branches, intervening cards, icon-altered type sizes and label variants. Preserve alternative prerequisites. Follow written mechanics when the sources disagree and document the discrepancy locally. Keep unexpected differences visible.
- Fix the generator and add a regression test for the failure. Run `cargo fmt --check` and `cargo test --release` from the extractor directory. With the local PDFs available, set `$env:COSMERE_TEST_BOOKS = '1'` for the test run. On Windows, finish running the executable before rebuilding it.
- Regenerate into a clean, ignored staging vault with local inputs. Old filenames survive in-place regeneration. Back up prior generated output, preserve personal edits and distinguish the preview from separate vaults. Run `extract --all --strict` and `validate --out-dir <folder> --vault-root <vault> --strict` for Handbooks and Modules before replacing output.
- Audit counts by note type, short sections, missing or repeated headings, table links, assets and cross-book targets. Count distinct referring files separately from chapter embeds. Compare standalone and combined Module links with and without the registry when changing lookup logic. Refresh affected local review links. Strict validation checks structure, so also inspect representative content and report any unresolved fidelity issues.
