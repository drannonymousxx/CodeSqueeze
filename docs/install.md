# Install ContextSqueeze

## Get the archive

Get the archive for your target, its installer, and `SHA256SUMS` from the same [GitHub release](https://github.com/drannonymousxx/CodeSqueeze/releases/latest). The examples below use v0.1.1.

| Platform tested by the release workflow | Target | Archive | Default program location |
|---|---|---|---|
| Windows Server 2025 x64 runner | `x86_64-pc-windows-msvc` | ZIP | `%LOCALAPPDATA%\Programs\ContextSqueeze\bin\contextsqueeze.exe` |
| Ubuntu 24.04 x64 runner | `x86_64-unknown-linux-gnu` | TAR.GZ | `~/.local/bin/contextsqueeze` |
| macOS 15 Apple Silicon runner | `aarch64-apple-darwin` | TAR.GZ | `~/.local/bin/contextsqueeze` |

The Linux release requires glibc 2.39 and the usual libgcc runtime. Verification uses Ubuntu 24.04. Earlier glibc releases, musl distributions, Intel macOS and other architectures remain unverified. Choose an archive matching the OS and CPU. macOS installation and smoke checks run in a native Apple Silicon shell.

## Verify and install

Compute the SHA-256 digests of the archive and installer and compare each against the exact filename in `SHA256SUMS` before running the installer. Stop if either differs. A checksum establishes integrity against a trusted manifest. The bundled provenance records are unsigned. For releases with GitHub attestations, verify an archive with `gh attestation verify ARCHIVE --repo drannonymousxx/CodeSqueeze --signer-workflow drannonymousxx/CodeSqueeze/.github/workflows/release.yml`.

On Windows the default installer works with the built-in Windows PowerShell from an ordinary user account.

Run the installation commands from the directory containing the downloaded archive, installer and checksum file. On Windows, reopen the coding agent after changing PATH. If it was launched from another terminal or desktop session, run `contextsqueeze --version` in that environment before configuring the integration.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\install.ps1
Get-FileHash -Algorithm SHA256 -LiteralPath .\contextsqueeze-0.1.1-x86_64-pc-windows-msvc.zip
# Compare both hashes against SHA256SUMS first.
.\install.ps1 -Archive .\contextsqueeze-0.1.1-x86_64-pc-windows-msvc.zip -Sha256 '<archive-sha256>'
$cs = Join-Path $env:LOCALAPPDATA 'Programs\ContextSqueeze\bin\contextsqueeze.exe'
$env:PATH = "$(Split-Path -Parent $cs);$env:PATH"
contextsqueeze --version
contextsqueeze paths
contextsqueeze doctor
```

If your policy restricts scripts, open the verified ZIP in Windows Explorer and extract it to a new directory, then place `contextsqueeze.exe` in the program directory shown above. For a persistent PATH entry, add that program directory to your user PATH and open a new terminal. Windows Authenticode signing remains unavailable for the candidate. If the Windows loader reports a missing `VCRUNTIME140.dll`, install Microsoft's supported x64 Visual C++ v14 runtime. [Microsoft runtime downloads](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist/)

On Ubuntu replace the archive name with the macOS filename when installing on Apple Silicon. Use `shasum -a 256` on macOS in place of `sha256sum`.

```sh
sha256sum install.sh contextsqueeze-0.1.1-x86_64-unknown-linux-gnu.tar.gz
# Compare both hashes against SHA256SUMS first.
sh install.sh contextsqueeze-0.1.1-x86_64-unknown-linux-gnu.tar.gz '<archive-sha256>'
export PATH="$HOME/.local/bin:$PATH"
contextsqueeze --version
contextsqueeze paths
contextsqueeze doctor
```

To install directly from a verified tarball, extract it into a new directory and copy its `contextsqueeze` executable to `~/.local/bin`. Keep the executable permission. Add the export above to your shell startup file if you want it on PATH in future terminals. The macOS binary has no Developer ID signature or notarization. Machine security policy can prevent execution of a downloaded candidate.

After `contextsqueeze doctor` succeeds, run the [delivery quick start](quickstart.md), then use the guide for [Codex](integrations/codex.md), [Claude Code](integrations/claude.md), or [Gemini CLI](integrations/gemini.md). The base doctor checks the CLI's local environment. The agent-specific doctor also probes the configured MCP server.

The installers recheck the staged archive and install only the executable. Current release archives carry the project's [Apache-2.0 license](../LICENSE) and third-party notices. Retain these files with any redistribution. Installation and core operation require no language toolchain. Once the commands above work, run the [delivery demo](quickstart.md).

## Upgrade, rollback and remove

Stop active ContextSqueeze clients before an upgrade, especially on Windows. Download and verify the replacement release. Re-run the installer against the same destination with `-Replace` on Windows. On Unix pass the explicit destination followed by `--replace`, for example `sh install.sh ARCHIVE SHA256 "$HOME/.local/bin" --replace`. Use a directory that you control. The installer stages and verifies the candidate before publishing it. A bad checksum leaves the installed version in place. The Windows installer retains any prior executable it cannot safely restore and prints its recovery path. Close clients and inspect any leftover install lock before removing it after an interrupted operation.

Keep the previous verified archive if you need to restore the executable. A downgrade is safe only when the older binary supports the persistent schema and configuration in use. Back up application state before crossing a schema version. The binary rejects incompatible index identities or future schemas.

Run `contextsqueeze uninstall codex`, `contextsqueeze uninstall claude`, or `contextsqueeze uninstall gemini` for each managed host integration you want to remove. Then delete the installed executable. Indexes, sessions, configuration, and adapter recovery data remain in the locations shown by `paths` and the host integration guides. Reinstalling at the same path lets existing configurations resolve the executable again.

Updates are explicit downloads and replacements. The runtime adds no update checks or telemetry. The candidate also generates a Homebrew formula pinned to the Apple Silicon archive and its digest. Tap publication remains pending. Direct ZIP and tarball installation is the primary path. The workspace crates are private to the build.

For the workflow, digest-bound source record and dependency inventory, see [release engineering](development/release.md).
