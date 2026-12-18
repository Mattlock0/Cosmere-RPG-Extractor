# Combine both extraction workflows in cosmere-rpg-extractor

Ship one Rust application with one reusable library so statblock and module extraction use the same symbol dictionary, normalization rules and sourcebook data. Keep the two parsers independent inside the library so either workflow can run on its own and module extraction can call statblock extraction directly. This replaces the proposed separate executables and requires migrating the existing statblock entry points.

The native CLI is the only frontend. Retire the browser build and deployment entirely so the application has one filesystem-based extraction workflow to maintain.
