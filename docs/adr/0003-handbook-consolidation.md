# Keep Handbook extraction separate from consolidation

Each Handbook has its own namespace and remains authoritative for its published wording and mechanics because identically named entries can differ across settings. Extract each book independently and preserve the identity and source of each entry so a later workflow can consolidate common material while retaining links to each book's version.

Generate book-specific Rule Entry identifiers during extraction. Keep them out of Obsidian notes so readers can edit and reorganize notes without maintaining extractor metadata. Use filenames and headings for links. The optional local registry in ADR 0004 preserves source identities for multi-book processing. Regenerate it when source titles or destinations change. A future consolidation workflow may combine identical entries automatically and must flag differences for review.
