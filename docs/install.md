# Install ContextSqueeze

The release workflow produces a versioned binary and notices archive for each target. The current private repository uses GitHub Actions release-candidate artifacts for validation. Public release assets and package channels require a reviewed project license and an explicit publication decision.

| Platform tested by the release workflow | Target | Archive | Default program location |
|---|---|---|---|
| Windows Server 2025 x64 runner | `x86_64-pc-windows-msvc` | ZIP | `%LOCALAPPDATA%\Programs\ContextSqueeze\bin\contextsqueeze.exe` |
| Ubuntu 24.04 x64 runner | `x86_64-unknown-linux-gnu` | TAR.GZ | `~/.local/bin/contextsqueeze` |
| macOS 15 Apple Silicon runner | `aarch64-apple-darwin` | TAR.GZ | `~/.local/bin/contextsqueeze` |

The Linux release requires glibc 2.39 and the usual libgcc runtime. Verification uses Ubuntu 24.04. Earlier glibc releases, musl distributions, Intel macOS and other architectures remain unverified. Choose an archive matching the OS and CPU. macOS installation and smoke checks run in a native Apple Silicon shell.

## Verify and install

Download the exact platform archive, the installer for your platform and `SHA256SUMS` from the same reviewed GitHub release or workflow run. Use the digest beside the exact filename. Verify the installer before running it. SHA-256 verifies file integrity against a trusted manifest. The private candidate carries no signed authenticity guarantee.

On Windows the default installer works with the built-in Windows PowerShell from an ordinary user account.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\install.ps1
Get-FileHash -Algorithm SHA256 -LiteralPath .\contextsqueeze-0.1.0-x86_64-pc-windows-msvc.zip
# Compare both hashes against SHA256SUMS first.
.\install.ps1 -Archive .\contextsqueeze-0.1.0-x86_64-pc-windows-msvc.zip -Sha256 '<archive-sha256>'
$cs = Join-Path $env:LOCALAPPDATA 'Programs\ContextSqueeze\bin\contextsqueeze.exe'
& $cs --version
& $cs paths
& $cs doctor
```

If your policy restricts scripts, use the verified ZIP and Windows Explorer to extract the executable into the same program directory. Follow the policy set by your administrator. Windows Authenticode signing remains unavailable for the candidate. If the Windows loader reports a missing `VCRUNTIME140.dll`, install Microsoft's supported x64 Visual C++ v14 runtime. [Microsoft runtime downloads](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist/)

On Ubuntu replace the archive name with the macOS filename when installing on Apple Silicon. Use `shasum -a 256` on macOS in place of `sha256sum`.

```sh
sha256sum install.sh contextsqueeze-0.1.0-x86_64-unknown-linux-gnu.tar.gz
# Compare both hashes against SHA256SUMS first.
sh install.sh contextsqueeze-0.1.0-x86_64-unknown-linux-gnu.tar.gz '<archive-sha256>'
"$HOME/.local/bin/contextsqueeze" --version
"$HOME/.local/bin/contextsqueeze" paths
"$HOME/.local/bin/contextsqueeze" doctor
```

The macOS binary has no Developer ID signature or notarization. Machine security policy can prevent execution of a downloaded candidate. The installers reread the checksum of a staged archive, install only the executable, and leave PATH configuration to the user. The archive carries third-party notices and the project license when one is present. Retain those files with any authorized redistribution. Installation and core operation use the OS tools and packaged binary and require no language toolchain.

## Upgrade, rollback and remove

Stop active ContextSqueeze clients before an upgrade, especially on Windows. Download and verify the replacement release. Re-run the installer against the same destination with `-Replace` on Windows. On Unix pass the explicit destination followed by `--replace`, for example `sh install.sh ARCHIVE SHA256 "$HOME/.local/bin" --replace`. Use a directory that you control. The installer stages and verifies the candidate before publishing it. A bad checksum leaves the installed version in place. The Windows installer retains any prior executable it cannot safely restore and prints its recovery path. Close clients and inspect any leftover install lock before removing it after an interrupted operation.

Keep the previous verified archive if you need to restore the executable. A downgrade is safe only when the older binary supports the persistent schema and configuration in use. Back up application state before crossing a schema version. The binary rejects incompatible index identities or future schemas.

Run `contextsqueeze uninstall codex`, `contextsqueeze uninstall claude`, or `contextsqueeze uninstall gemini` for each managed host integration you want to remove. Then delete the installed executable. Indexes, sessions, configuration, and adapter recovery data remain in the locations shown by `paths` and the host integration guides. Reinstalling at the same path lets existing configurations resolve the executable again.

Updates are explicit downloads and replacements. The runtime adds no update checks or telemetry. The candidate also generates a Homebrew formula pinned to the Apple Silicon archive and its digest. Tap publication remains pending. Direct ZIP and tarball installation is the primary path. The workspace crates are private to the build.

For the workflow, digest-bound source record and dependency inventory, see [release engineering](development/release.md).
