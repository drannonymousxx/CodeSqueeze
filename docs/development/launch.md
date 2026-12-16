# OSS launch checklist

Phase 15 closes when a first-time user can install the published release and retrieve repository context using a supported coding agent. This checklist records the public release and acceptance evidence.

## Engineering completed

- [x] Apache-2.0 is applied in source and release metadata.
- [x] Installation, the delivery demo, and all three agent guides have clean-profile acceptance on supported targets.
- [x] Candidate checksums, SBOMs, provenance, notices, installers, and archives passed verification.
- [x] The [v0.1.0 release notes](../releases/v0.1.0.md), contribution and security policies, community templates, and benchmark methodology are prepared.
- [x] Three open [starter issues](starter-tasks.md) have newcomer labels and testable acceptance criteria.
- [x] Redacted secret scans and the dependency-security settings check completed on the private repository.
- [x] The [anonymous acceptance procedure](#anonymous-acceptance) is ready.

## Maintainer and post-public actions

1. [x] Reconfirm the candidate revision and [commit metadata](#public-history-review). The maintainer authorized publication after the release checks pass and directed that existing history be preserved.
2. [x] Verify public repository visibility and signed-out access to the README and license. GitHub identifies the repository license as Apache-2.0.
3. [x] Enable and verify [private vulnerability reporting](#private-vulnerability-reporting) before publishing binaries.
4. [x] Recheck [dependency security](#dependency-security) after the visibility change and review any open alerts.
5. [x] Create and verify the `v0.1.0` tag at the exact candidate revision below.
6. [x] Publish [v0.1.0](https://github.com/drannonymousxx/CodeSqueeze/releases/tag/v0.1.0) with the [release notes](../releases/v0.1.0.md) and all 13 verified candidate files.
7. [x] Complete [anonymous acceptance](#anonymous-acceptance) and record the result in [Phase 15 status](STATUS.md#phase-15--pass).

The repository About description is optional. A suitable line is “Local repository context for Codex, Claude Code, and Gemini CLI.” Review topics and social preview separately.

## v0.1.0 release

Tag target `13a1d79737c929a85d545f3cf7506d886f2b5fa6`. Cargo workspace metadata and the packaged CLI report `0.1.0`. The release workflow accepts exactly `v0.1.0` for that version. The preparation changes on main are documentation and ignore rules. The tag target identifies the source embedded in the tested artifact provenance.

The [Phase 15 evidence-only CI](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49781817723), [licensed source CI](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49784074025), and [licensed release workflow](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49784074174) passed. The licensed run built and installed Windows x64, Ubuntu x64, and macOS Arm64 archives. The earlier [pre-license candidate](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49779861349/artifacts/16988179481) is historical installation evidence.

The [workflow candidate ZIP](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49784074174/artifacts/16991159361) has SHA-256 `1e794b1a26cc4e8443bd91c495646d262a2916b4adc031c338b4724233366486`. Its 13 top-level files, including `SHA256SUMS`, were attached individually. To reproduce package verification, run the following from the source checkout against a directory containing the downloaded release assets.

```sh
python -B scripts/release_package.py verify "RELEASE_ASSET_DIR" --commit 13a1d79737c929a85d545f3cf7506d886f2b5fa6 --require-license
```

GitHub's uploaded digests matched all 13 files before publication. All 13 were then downloaded without authentication and matched the candidate SHA-256 hashes. The package verifier also validated the 12 manifest-listed files, license, SBOMs and unsigned provenance from the public downloads.

## Public history review

Gitleaks 8.30.0 found zero matches in both the tracked source at `13a1d79` and the reachable Git history. A separate check searched 403 distinct blobs from 37 commits for credential markers and maintainer-specific paths, and checked historical filenames for env files, credential stores, private keys, certificates, databases, and benchmark exports. It found no matches. Local credential and key-file ignore rules are in place.

Git history contains a personal-provider address in author and committer metadata. That metadata is now publicly readable. The address is omitted from the audit record. The maintainer directed that existing public history be preserved.

## Private vulnerability reporting

Private vulnerability reporting is enabled. The public Advisories page shows **Report a vulnerability** and prompts signed-out users to sign in. The maintainer confirmed that the form opened from a signed-in non-collaborator account before the release was tagged.

1. Under **Settings → Advanced Security** (or **Code security**), enable **Private vulnerability reporting** and reload the page to confirm the setting remained enabled.
2. From a separate GitHub account with no maintainer or collaborator access, open **Security → Advisories** and choose **Report a vulnerability**.
3. Verify that the private report form opens. Leave it without submitting a test report.
4. Confirm that [SECURITY.md](../../SECURITY.md) takes reporters to the verified flow and remove its private-candidate status wording once verification is complete. [GitHub setup instructions](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configure-for-a-repository)

## Dependency security

The workspace uses a checked-in Cargo lockfile and a locked advisory and license review in CI. Dependabot security updates can open reviewable PRs using the repository settings alone. Scheduled version updates are deferred, so this repository has no `dependabot.yml`. Review security PRs and keep auto-merge disabled. [GitHub Dependabot configuration](https://docs.github.com/en/code-security/concepts/supply-chain-security/about-the-dependabot-yml-file)

While the repository was private, the GitHub API confirmed an active dependency graph with 129 Cargo entries, enabled Dependabot alerts with zero open alerts, and enabled, unpaused Dependabot security updates. Auto-merge was disabled.

After the repository became public, GitHub returned a Dependency Graph SBOM with 135 package records. Dependabot alerts were enabled with zero open alerts, security updates were enabled and unpaused, and auto-merge was disabled. GitHub secret scanning and push protection were enabled. The first open secret-alert query returned zero results.

After making the repository public, open **Settings → Advanced Security**, and confirm **Dependency graph**, **Dependabot alerts**, and **Dependabot security updates** are enabled and updates are unpaused. Open **Insights → Dependency graph** to confirm dependencies are listed, and **Security → Dependabot** to review current alerts.

## Anonymous acceptance

The production site served direct links for all three archives and the checksum manifest. All GitHub asset downloads and checksum checks passed without authentication. On Linux x64 under WSL, the anonymously downloaded bundle passed an isolated install using a system-only PATH, CLI version, paths, doctor, delivery demo, and real stdio MCP calls using the registrations generated by all three adapters. The full fixture also passed rollback, replacement and reinstall. On Windows, the public ZIP passed installer and delivery demo checks. The installed Codex, Claude Code and Gemini CLI hosts discovered the tools and made real MCP calls in disposable profiles. Use a clean OS profile or disposable machine on a supported target, without Rust, to reproduce the steps below.

1. Open [CodeSqueeze](https://github.com/drannonymousxx/CodeSqueeze) and follow the README to [GitHub Releases](https://github.com/drannonymousxx/CodeSqueeze/releases).
2. Select `v0.1.0` and download the archive, installer, and `SHA256SUMS`. Match the OS and architecture using the [installation table](../install.md#get-the-archive).
3. Verify the archive and installer digests, install, and confirm `contextsqueeze --version` prints `contextsqueeze 0.1.0`. Run `contextsqueeze paths` and `contextsqueeze doctor`.
4. Follow the [delivery demo](../quickstart.md), index the sample, and confirm search finds `delivery.py` and `receipt.py`. Retrieve the `quote_delivery_fee` excerpt with a byte range and a 512-byte budget.
5. Follow one agent guide from the [documentation index](../README.md). Run detection, dry-run, setup, and doctor. Connect the host and check that an MCP `context` call returns the demo source with provenance.
6. Locate [uninstall and retained data](../install.md#upgrade-rollback-and-remove) and remove the disposable registration and installation as documented.
7. Locate [SECURITY.md](../../SECURITY.md) and the reporting instructions. Use the separate account check above to verify the actual form.
8. Record the platform, tag, archive checksum, host version and observed results. Remove local paths, config contents, and account details from the report.

## Website handoff

The [production website](https://contextsqueeze.vercel.app/) is public. Its source remains in the separate private `contextsqueeze-web` repository. GitHub Releases remains the binary distribution source. Website commit `244670a` links directly to the three platform archives and `SHA256SUMS`.

| Destination | Canonical location |
|---|---|
| Project and downloads | [Repository](https://github.com/drannonymousxx/CodeSqueeze) · [Releases](https://github.com/drannonymousxx/CodeSqueeze/releases) |
| Installation and supported platforms | [Installation guide and platform table](../install.md#get-the-archive) |
| First use and agents | [Quick start](../quickstart.md) · [Documentation index](../README.md) |
| Evidence and reporting | [Benchmark methodology](../benchmarks/README.md) · [Security policy](../../SECURITY.md) · [Contributor guide](../../CONTRIBUTING.md) |

Phase 16 work based on real feedback and optional package-manager publication, signing, or platform expansion are separate milestones. Phase 17 requires evidence of traction and its own decision.
