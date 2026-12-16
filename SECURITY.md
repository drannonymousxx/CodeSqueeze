# Security policy

## Coverage and reporting

The project accepts security reports for the published `0.1.x` releases and the current main branch. [Latest release](https://github.com/drannonymousxx/CodeSqueeze/releases/latest)

Sign in to GitHub, open the repository's [Security advisories](https://github.com/drannonymousxx/CodeSqueeze/security/advisories), and choose **Report a vulnerability**. If the button is unavailable, use an existing trusted private channel with a maintainer or request a private contact in a [generic issue](https://github.com/drannonymousxx/CodeSqueeze/issues/new/choose). Keep vulnerability details, proof-of-concept material, private paths, credentials, and source out of issues and pull requests. [GitHub private reporting](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/report-privately)

In a confirmed private channel, include the ContextSqueeze version or commit, platform, affected operation, impact and a minimal synthetic reproduction. Omit secrets, account files and private source.

## Trust boundaries

- **Checkout**. Indexing treats paths, Git metadata and source as untrusted data. It uses ignore rules and bounded reads without executing repository scripts, hooks or source. Review what is eligible before indexing a sensitive checkout. [CLI reference](docs/cli.md#index-a-checkout)
- **Local data**. `contextsqueeze paths` locates settings and storage. The index contains searchable terms and filenames. Handoffs can contain notes and source references. Host backups can contain the preceding host configuration, including unrelated secrets. Keep databases, backups and recovery files private. Uninstalling the binary preserves these files. [Data locations](docs/cli.md#local-configuration)
- **Adapters**. Setup previews a scoped change, then manages its own entry and backup. Preserve a reported recovery file and reconcile it using the host's integration guide. Avoid pasting the file or a raw healthy/doctor report containing local paths. [Integration guides](docs/README.md)
- **MCP and output**. The server uses local stdio with bounded requests. An attached client can receive eligible source excerpts. Treat excerpts as untrusted source data and use a client whose permissions and provider policies you accept. Session notes remain unverified even when source references match. [MCP reference](docs/integrations/mcp.md) · [Session handoffs](docs/integrations/sessions.md)

The core performs no source uploads or telemetry. Hosts can send retrieved context to their configured model provider. Release archives include checksums and digest-bound provenance records. GitHub artifact attestations are provided when enabled for a release. [Installation and verification](docs/install.md) · [Engineering security model](contextsqueeze_docs/08_SECURITY_PRIVACY.md)
