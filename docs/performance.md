# Extraction performance

## Release benchmark

On December 20, 2026, the median time for a full strict extraction on this 16-logical-processor Windows machine fell from **38.18 seconds to 12.22 seconds**. That is a **3.13× speedup** and a **68% reduction** in elapsed time. The original exploratory run took 35.25 seconds. The comparison below uses repeated runs of the saved pre-optimization release executable and the optimized release build.

| Build | Individual wall times (seconds) | Median | Peak working set in one monitored run |
| --- | --- | ---: | ---: |
| Serial baseline | 36.980, 42.919, 38.178 | 38.18 s | 278 MiB |
| Optimized | 11.801, 12.301, 12.131, 12.613 | 12.22 s | 454 MiB |

Each run used the same five local PDFs and a new ignored directory. Timings include process startup, the online errata check, vault PDF copies, generation, reports and built-in validation. They exclude compilation, fixture preparation, file comparisons and separate validation commands. The Windows filesystem cache was allowed to warm. The final run of each build also sampled the process peak working set every 100 ms. The extra readers and concurrent processing cost about 176 MiB in this comparison. For machines with less memory, set `$env:RAYON_NUM_THREADS = '4'` before running the CLI to limit concurrency. A build with `--no-default-features` uses serial processing.

### Where the time went

These examples use one serial run (38.178 s) and one optimized run (12.131 s). CLI stage times round to tenths of a second. They exclude setup between stages, including creation of independent PDF readers, so use whole-process timings for the overall speedup.

| Stage | Serial | Optimized |
| --- | ---: | ---: |
| Handbook page decoding and parsing, 382 pages | 13.9 s | 4.3 s |
| Stonewalkers adversaries and Module page processing | 9.5 s | 1.7 s |
| World Guide adversaries, 79 pages | 4.2 s | 1.1 s |
| Scenarios page reading, 23 pages | 0.8 s | 0.2 s |
| Stonewalkers reference matching and rendering | 3.0 s | 0.3 s |
| Handbook validation loop | 0.6 s | 0.1 s |
| Stonewalkers artwork export | 0.8 s | 1.0 s |

The original exploratory run spent 26.1 of 35.25 seconds in page processing. The first parallel prototype finished in 16.87 seconds, but concurrent access to one PDF reader lost font styling and a Handbook link. Strict validation passed with those differences. The final implementation uses independent readers over shared source bytes and preserves the original order of results.

## Implementation

- Rayon decodes batches of up to eight pages. Each slot has an independent PDF reader. The parser consumes results in request order, including repeated pages. Chapter state, collision resolution, warnings and file writes stay ordered. When a password-protected PDF cannot be reopened, decoding uses the supplied reader.
- The font pass caches family names within each resource scope. Nested forms have separate caches because the same name can refer to a different font. The PDF dependency still initializes its internal font decoder per page.
- Stonewalkers runs plain and positioned extraction from the same glyph and drawing events on 35 overlapping pages. The two layouts have independent spacing and symbol state. The Module reuses those positioned lines and decodes the remaining 132 pages. The cache lasts for the current book. Partial runs still analyze the full book for stable headings, ownership and links.
- Module reference matching scans note bodies in parallel. The existing contextual resolver processes those matches in source order and builds backlinks deterministically.
- The CLI copies PDFs once per destination per command, reducing fresh combined-run PDF writes from about 1.73 GB to 576 MB. Existing same-size files are compared byte by byte before skipping a copy. Validation caches destination paths and heading sets per invocation.
- The errata availability check overlaps local extraction. The CLI waits for it before exiting and reports any warning. The bundled corrections apply independently of the response.

## Fidelity and reproduction

All four optimized runs matched the serial baseline by relative path and SHA-256 for **693 files** each. The comparison covered 618 vault Markdown files, three Markdown reports, 66 PNGs, one JPEG and five copied PDFs. This checks formatted text, links, native image bytes, metadata and diagnostics. It establishes equivalence to the previous extractor. Existing transcription errors in the baseline would also be preserved.

Build each revision with `cargo build --release --locked` and save the executables separately. Run each executable from a fresh ignored staging directory containing the same `copyrighted/` inputs. Time `extract --all --strict` and capture stderr for per-stage timings. Compare the full relative-path inventories and file hashes under each output directory. Check both vault sections independently with `validate --out-dir output/Stormlight/Handbooks --vault-root output --strict` and `validate --out-dir output/Stormlight/Modules --vault-root output --strict`.

## Progress reporting

Extraction now reports timed stages on stderr. Counted work includes completed pages, entries or files. Terminal output refreshes the current bar approximately every 150 ms while work units complete. Redirected output writes periodic progress lines approximately every five seconds, plus stage boundaries. Short or uncounted stages such as opening a PDF report their elapsed time. Library callers remain quiet unless they explicitly enable progress.
