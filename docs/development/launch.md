# OSS launch checklist

Phase 15 stays partial until an external developer can install the released binary and use it without maintainer help. This checklist records the private candidate and the remaining public transition.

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
3. [ ] Enable and verify [private vulnerability reporting](#private-vulnerability-reporting) before publishing binaries.
4. [x] Recheck [dependency security](#dependency-security) after the visibility change and review any open alerts.
5. [ ] Create and push the approved `v0.1.0` tag at the exact candidate source revision below. Confirm the remote tag resolves to that commit.
6. [ ] Prepare a GitHub draft with the [release notes](../releases/v0.1.0.md) and the exact verified candidate files. Review the draft and publish only after approval.
7. [ ] Run [anonymous acceptance](#anonymous-acceptance) and attach sanitized results to the Phase 15 record.

The repository About description is optional. A suitable line is “Local repository context for Codex, Claude Code, and Gemini CLI.” Review topics and social preview separately.

## v0.1.0 candidate

Tag target `13a1d79737c929a85d545f3cf7506d886f2b5fa6`. Cargo workspace metadata and the packaged CLI report `0.1.0`. The release workflow accepts exactly `v0.1.0` for that version. The preparation changes on main are documentation and ignore rules. The tag target identifies the source embedded in the tested artifact provenance.

The [Phase 15 evidence-only CI](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49781817723), [licensed source CI](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49784074025), and [licensed release workflow](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49784074174) passed. The licensed run built and installed Windows x64, Ubuntu x64, and macOS Arm64 archives. The earlier [pre-license candidate](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49779861349/artifacts/16988179481) is historical installation evidence.

The [private artifact](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49784074174/artifacts/16991159361) has SHA-256 `1e794b1a26cc4e8443bd91c495646d262a2916b4adc031c338b4724233366486`. Unpack it and attach its 13 top-level files individually, including `SHA256SUMS`. Use Python 3.12 from the source checkout to verify the bundle first.

```sh
python -B scripts/release_package.py verify "CANDIDATE_DIR" --commit 13a1d79737c929a85d545f3cf7506d886f2b5fa6 --require-license
```

The verified candidate can be attached directly after the reporting check and version tag. A manual dispatch from the tag using the draft option in [release engineering](release.md) builds a fresh bundle. If that procedure is used or the existing artifact expires, verify the new bundle from the same approved commit and record its digests before publishing. Use one verified bundle per release.

## Public history review

Gitleaks 8.30.0 found zero matches in both the tracked source at `13a1d79` and the reachable Git history. A separate check searched 403 distinct blobs from 37 commits for credential markers and maintainer-specific paths, and checked historical filenames for env files, credential stores, private keys, certificates, databases, and benchmark exports. It found no matches. Local credential and key-file ignore rules are in place.

Git history contains a personal-provider address in author and committer metadata. That metadata is now publicly readable. The address is omitted from the audit record. The maintainer directed that existing public history be preserved.

## Private vulnerability reporting

Private vulnerability reporting is enabled. The public Advisories page shows **Report a vulnerability**, and following the link while signed out goes to GitHub sign-in. A signed-in check from an account without repository access is pending.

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

**Pending public release.** Use a clean OS profile or disposable machine on a supported target, without Rust. Open GitHub signed out or with a non-collaborator account. Use a fresh host profile if agent verification requires sign-in.

1. Open [CodeSqueeze](https://github.com/drannonymousxx/CodeSqueeze) and follow the README to [GitHub Releases](https://github.com/drannonymousxx/CodeSqueeze/releases).
2. Select `v0.1.0` and download the archive, installer, and `SHA256SUMS`. Match the OS and architecture using the [installation table](../install.md#get-the-archive).
3. Verify the archive and installer digests, install, and confirm `contextsqueeze --version` prints `contextsqueeze 0.1.0`. Run `contextsqueeze paths` and `contextsqueeze doctor`.
4. Follow the [delivery demo](../quickstart.md), index the sample, and confirm search finds `delivery.py` and `receipt.py`. Retrieve the `quote_delivery_fee` excerpt with a byte range and a 512-byte budget.
5. Follow one agent guide from the [documentation index](../README.md). Run detection, dry-run, setup, and doctor. Connect the host and check that an MCP `context` call returns the demo source with provenance.
6. Locate [uninstall and retained data](../install.md#upgrade-rollback-and-remove) and remove the disposable registration and installation as documented.
7. Locate [SECURITY.md](../../SECURITY.md) and the reporting instructions. Use the separate account check above to verify the actual form.
8. Record the platform, tag, archive checksum, host version and observed results. Remove local paths, config contents, and account details from the report.

## Website handoff

A future website can link to these canonical resources. The website source belongs in a separate private `contextsqueeze-web` repository. GitHub Releases remains the binary distribution source and the OSS project can be used directly from GitHub.

| Destination | Canonical location |
|---|---|
| Project and downloads | [Repository](https://github.com/drannonymousxx/CodeSqueeze) · [Releases](https://github.com/drannonymousxx/CodeSqueeze/releases) |
| Installation and supported platforms | [Installation guide and platform table](../install.md#get-the-archive) |
| First use and agents | [Quick start](../quickstart.md) · [Documentation index](../README.md) |
| Evidence and reporting | [Benchmark methodology](../benchmarks/README.md) · [Security policy](../../SECURITY.md) · [Contributor guide](../../CONTRIBUTING.md) |

Website creation and deployment, Phase 16 work based on real feedback, and optional package-manager publication, signing, or platform expansion are separate milestones. Phase 17 requires evidence of traction and its own decision.
