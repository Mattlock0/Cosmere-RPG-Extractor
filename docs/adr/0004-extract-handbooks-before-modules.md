# Extract Handbooks before Module sourcebooks

In a combined run, extract Handbooks first so Modules can link directly to available Rule Entries without a second pass over adventure notes. Keep standalone Module extraction usable with existing Handbook notes and fall back to known PDF destinations when notes are unavailable.

Keep reference lookups in memory by default. Multiple Handbooks can be processed in separate runs, so allow an explicit local registry for that session. Store only generated lookup metadata, exclude it from version control, and allow the user to discard it without affecting the vault. Standalone extraction can reconstruct links from the notes themselves.
