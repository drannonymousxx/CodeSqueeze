# Release engineering

Phase 14 uses the version in `[workspace.package]` as the release version and the CLI inherits it. Tags must be exactly `v<version>` and build metadata is excluded from distribution filenames. SemVer prerelease versions carry the matching GitHub prerelease flag. The workspace continues to version configuration and SQLite schemas independently. The default Cargo release profile retains its standard optimization and panic behavior. Release packaging adds no cross-compilation or symbol stripping.

## Dry run

Push a release-related change to `main`, or dispatch **Release candidate** with both optional inputs off. The workflow runs the locked workspace gates and dependency review alongside builds on Windows x64, Ubuntu x64 and macOS Arm64. It verifies the host target against the release target. Assembly requires the completed build matrix. The result is an internal candidate while tests run. Use the `release-candidate` workflow artifact after the whole run succeeds.

Installation jobs use a fresh runner, download the assembled artifact and check out only the release harness and manifests. Their product processes run in disposable profiles and checkout directories with a system-only PATH. The fixture covers install, version, paths, doctor, search, ranked context, MCP initialization and malformed input recovery. It registers Codex, Claude Code and Gemini CLI fixtures against the installed path. A deliberately incorrect digest leaves the existing executable and data intact. The lifecycle replaces the current candidate, verifies the existing session, removes the integration and binary, and reinstalls against retained data. There is no earlier published release for a cross-version installation claim.

The package utility fixes archive paths, member order, mode and timestamps. It packages the exact executable named by Cargo and generates SHA-256 for all intended assets. Archive reproducibility is tested from identical bytes. The native linker and build paths can affect binary bytes across machines. The project does not yet claim bit-for-bit binary reproducibility.

Each target has a CycloneDX 1.6 JSON inventory rooted at the locked CLI graph, including normal and build dependencies for that target and excluding dev edges. Its parser checks identity and graph references. Cargo package notices are collected into a separate archive entry. The unsigned in-toto/SLSA-format record binds the archive and executable digests to the source revision, lockfile, matrix target and workflow run. Lockfile text is hashed with LF line endings so checkout settings produce the same digest. Assembly and installation recalculate the digests and verify the scope before executing a binary.

## Distribution boundary

Ordinary builds and installation jobs have read-only repository scope and checkouts discard credentials. Actions are pinned to full official commit SHAs. A manual tag dispatch can enable GitHub attestations if the repository has entitlement. Its dedicated job uses OIDC and verifies the resulting attestations against the repository and release workflow. Private repositories require GitHub Enterprise Cloud for this feature. The current candidate's digest-bound provenance record is unsigned. [GitHub artifact attestation requirements](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations)

The optional draft job requires the version tag, a main-branch ancestor, successful builds and native installation, a complete verified asset set, and a reviewed `LICENSE`. It only creates a GitHub draft. It uses the current changelog for reviewable notes. Draft creation and actual publication remain separate from the private dry run. Windows Authenticode and macOS Developer ID signing and notarization require external credentials. The current pipeline and docs make no OS signing claim.

## Local validation

The Windows and Ubuntu WSL2 packaging repeat produced identical archive bytes for identical executable bytes. Native linker reproducibility across independent builds remains unmeasured. The standalone WSL2 lifecycle passed installation, the three generated host registrations, replacement, uninstall, and the full MCP fixture. A local Windows file-sharing test held the installed executable open, verified that a failed replacement preserved its bytes, then completed the replacement after releasing the handle.

The Cargo manifests, lockfile and Rust sources match the Phase 13 audited baseline. The full offline corpus rerun finished with 308 successes on Windows and 308 on Ubuntu WSL2. Both matched Phase 13 fixture revisions, evidence scores and delivered byte counts. Windows large-checkout context still spends most of its time refreshing the checkout. [Phase 13 performance evidence](../benchmarks/phase13-results.md)
