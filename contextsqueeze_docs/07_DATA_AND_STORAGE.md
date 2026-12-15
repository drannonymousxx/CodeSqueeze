# Data and Storage

## Local data root
Use platform-standard application data directories, not hard-coded `~/.contextsqueeze` everywhere. Expose the resolved path via `contextsqueeze paths`.

## Database domains
- schema metadata/migrations
- projects/repositories
- files/content fingerprints
- symbols
- symbol/file edges
- FTS documents
- git metadata/cache
- sessions
- retrieval events
- provenance
- benchmark runs

## Content policy
Avoid duplicating entire repositories into SQLite unless measurements justify it. Store metadata, searchable chunks and necessary cached representations. Source of truth remains the repository.

## Incremental indexing
Fingerprint files using metadata + content hash strategy. Only changed/deleted/new files are reparsed. Git status can accelerate candidate discovery but must not be the only mechanism.

## Retention
Session/retrieval history must be bounded by configurable age/size. Provide `contextsqueeze gc` and `contextsqueeze clean`.

## Migrations
Forward migrations are mandatory. Never silently destroy an incompatible DB. Backup/transaction before risky migrations. Schema version included in diagnostics.

## Concurrency
Support multiple agent processes safely. Define DB locking, writer serialization and read behavior explicitly; test concurrent access.
