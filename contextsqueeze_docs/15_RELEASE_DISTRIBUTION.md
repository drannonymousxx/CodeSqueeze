# Release and Distribution

## Release channels
- nightly/dev: optional after CI maturity
- beta/pre-release
- stable

## Artifacts
Publish native binaries for supported platforms with SHA-256 checksums. Add signing/notarization as distribution matures.

## Versioning
Semantic Versioning. Pre-1.0 may change APIs but migrations/config compatibility still require care.

## CI release pipeline
format -> lint -> unit -> integration -> security/license -> build matrix -> E2E smoke -> package -> checksum/SBOM -> release.

## Package managers
Prioritize friction reduction: Homebrew, winget/Scoop as appropriate, cargo install only if UX is acceptable, Linux packages after demand. Never make package-manager availability block direct binary installation.

## Updates
Do not introduce an always-running cloud updater in V1. Provide explicit version checks or package-manager updates; any automatic updater must be secure and signed.
