# Open Source and Contribution Model

## Core
Open-source the genuinely useful core. Do not cripple it solely to force Pro conversion.

## Contribution surfaces
- new language parsers
- new agent adapters
- ranking features
- benchmark tasks
- packaging
- docs
- performance improvements

## Contributor experience
- `CONTRIBUTING.md` with <10 minute dev setup target.
- fixture-based adapter/parser contract tests.
- `good first issue` and `help wanted` labels.
- architecture diagrams and crate ownership docs.
- clear code of conduct and security policy.

## Extension stability
Do not promise plugin ABI stability prematurely. Start with internal Rust traits/contracts; publish a supported extension API only after patterns stabilize.

## Licensing
The open-source project uses the [Apache License 2.0](../LICENSE). Audit dependency compatibility and preserve applicable notices in distributions. Commercial desktop code may live separately if proprietary monetization is pursued.
