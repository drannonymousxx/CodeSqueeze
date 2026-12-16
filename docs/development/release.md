# Release engineering

## v0.1.1 publication

The [published patch](https://github.com/drannonymousxx/CodeSqueeze/releases/tag/v0.1.1) uses the [verified candidate](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49904253517) at `76dfe343fb665e36d89844b00aa860f06081258b`. All 13 public assets matched the candidate after anonymous download. The package verifier validated the 12 files listed in `SHA256SUMS`, including licenses, SBOMs and provenance. Optional GitHub attestations were skipped, and the bundled provenance remains unsigned. The production website's download links were verified after commit `35535ba63ec3282d5b8bee4ceeb0e6d781795bfe`.

Phase 14 uses the version in `[workspace.package]` as the release version and the CLI inherits it. Tags must be exactly `v<version>` and build metadata is excluded from distribution filenames. SemVer prerelease versions carry the matching GitHub prerelease flag. The workspace continues to version configuration and SQLite schemas independently. The default Cargo release profile retains its standard optimization and panic behavior. Release packaging adds no cross-compilation or symbol stripping.

## Dry run

Push a release-related change to `main`, or dispatch **Release candidate** with both optional inputs off. The workflow runs the locked workspace gates and dependency review alongside builds on Windows x64, Ubuntu x64 and macOS Arm64. It verifies the host target against the release target. Assembly requires the completed build matrix. The result is an internal candidate while tests run. Use the `release-candidate` workflow artifact after the whole run succeeds.

Installation jobs use a fresh runner, download the assembled artifact and check out only the release harness and manifests. Their product processes run in disposable profiles and checkout directories with a system-only PATH. The fixture covers install, version, paths, doctor, search, ranked context, MCP initialization and malformed input recovery. It registers Codex, Claude Code and Gemini CLI fixtures against the installed path. A deliberately incorrect digest leaves the existing executable and data intact. The lifecycle replaces the current candidate, verifies the existing session, removes the integration and binary, and reinstalls against retained data. There is no earlier published release for a cross-version installation claim.

The package utility fixes archive paths, member order, mode and timestamps. It packages the exact executable named by Cargo and generates SHA-256 for all intended assets. Archive reproducibility is tested from identical bytes. The native linker and build paths can affect binary bytes across machines. The project does not yet claim bit-for-bit binary reproducibility.

Each target has a CycloneDX 1.6 JSON inventory rooted at the locked CLI graph, including normal and build dependencies for that target and excluding dev edges. Its parser checks identity and graph references. Cargo package notices are collected into a separate archive entry. The unsigned in-toto/SLSA-format record binds the archive and executable digests to the source revision, lockfile, matrix target and workflow run. Lockfile text is hashed with LF line endings so checkout settings produce the same digest. Assembly and installation recalculate the digests and verify the scope before executing a binary.

The workspace declares Apache-2.0 in Cargo. Current archives include the exact root license and the third-party notices. The SBOM application component and generated Homebrew formula declare the same SPDX identifier. Assembly and native installation require the license and verify these fields. The earlier private Phase 14 and Phase 15 candidates predate this change and remain historical validation evidence. [Project license](../../LICENSE)

## Distribution boundary

Ordinary builds and installation jobs have read-only repository scope and checkouts discard credentials. Actions are pinned to full official commit SHAs. A manual tag dispatch can enable GitHub attestations if the repository has entitlement. Its dedicated job uses OIDC and verifies the resulting attestations against the repository and release workflow. Private repositories require GitHub Enterprise Cloud for this feature. The current candidate's digest-bound provenance record is unsigned. [GitHub artifact attestation requirements](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations)

The optional draft job requires the version tag, a main-branch ancestor, successful builds and native installation, and a complete verified asset set that includes the project license. It only creates a GitHub draft. It uses the current changelog for reviewable notes. Draft creation and actual publication remain separate from the private dry run. Windows Authenticode and macOS Developer ID signing and notarization require external credentials. The current pipeline and docs make no OS signing claim.

## Local validation

The Windows and Ubuntu WSL2 packaging repeat produced identical archive bytes for identical executable bytes. Native linker reproducibility across independent builds remains unmeasured. The standalone WSL2 lifecycle passed installation, the three generated host registrations, replacement, uninstall, and the full MCP fixture. A local Windows file-sharing test held the installed executable open, verified that a failed replacement preserved its bytes, then completed the replacement after releasing the handle.

A separate Windows upgrade fixture used the earlier Phase 12 executable to create an index and handoff, then replaced that exact installed executable with the distinct packaged binary. The existing configuration, index and verified handoff survived. Both builds report workspace version `0.1.0`. Some workstation launches in the nested test path were denied by the local process environment. The native Windows install job completed the full fixture, including its Unicode installation path.

The Cargo manifests, lockfile and Rust sources match the Phase 13 audited baseline. The full offline corpus rerun finished with 308 successes on Windows and 308 on Ubuntu WSL2. Both matched Phase 13 fixture revisions, evidence scores and delivered byte counts. Windows large-checkout context still spends most of its time refreshing the checkout. [Phase 13 performance evidence](../benchmarks/phase13-results.md)

## Native candidate evidence

The [private release run](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49732644866) on `71ec36d` built the three targets below with Rust 1.100.1. Assembly verified 12 assets and produced the [release-candidate artifact](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49732644866/artifacts/16969048128), including `SHA256SUMS`. The installation jobs each rechecked the 12 files and ran against the installed binary.

| Target | Executable bytes | Archive bytes | Installation job |
|---|---:|---:|---|
| `x86_64-pc-windows-msvc` | 11,779,072 | 3,620,385 | [Windows Server 2025 x64](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49732644866/job/153204427418) |
| `x86_64-unknown-linux-gnu` | 13,497,400 | 3,874,239 | [Ubuntu 24.04 x64](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49732644866/job/153204427412) |
| `aarch64-apple-darwin` | 11,926,288 | 3,438,381 | [macOS 15 Arm64](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49732644866/job/153204427416) |

The native installation jobs passed the full MCP release fixture and used isolated profiles for all three adapter registrations. The Windows job held the executable open to verify that a blocked replacement preserved it. The macOS job parsed the generated Homebrew formula as Ruby. Tap installation and publication remain unverified.

The complete release run and the independent [Rust CI run](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49732644922) passed. The release workflow counted 75 Rust tests on Windows, 81 on Ubuntu, and 80 on macOS, plus four packaging tests and an installed-binary acceptance fixture per platform. The workspace advisory and license checks passed. Attestation and draft creation were skipped for this private dry run.

| Installed command | Windows median / p95 | Ubuntu median / p95 | macOS median / p95 |
|---|---:|---:|---:|
| `--version` | 7.86 / 130.76 ms | 0.91 / 1.17 ms | 4.46 / 5.80 ms |
| `paths` | 7.97 / 8.10 ms | 0.85 / 0.86 ms | 4.38 / 4.48 ms |
| `doctor` | 7.97 / 8.18 ms | 0.86 / 0.90 ms | 4.43 / 5.06 ms |

These are five invocations per command on hosted runners. The p95 is the maximum of five samples. The Windows version run includes a startup outlier. The hosted samples and Phase 13 workstation samples come from different machines.
