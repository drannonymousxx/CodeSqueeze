# OSS launch checklist

## Engineering

- [x] README, demo, and documentation entry points.
- [x] Installation, troubleshooting, cleanup, and agent quick starts.
- [x] Contribution guide, security disclosure policy, issue forms, and starter tasks.
- [x] Public-facing benchmark methodology and reproducible commands.
- [x] Checked 152 relative links and anchors, two issue forms, tracker configuration, the PR template, and release workflow YAML.
- [x] Fresh-user procedure passed against the private candidate on all three supported targets.
- [x] Native CI and the Phase 15 release candidate passed.

## Maintainer actions

- [ ] Approve a project license, confirm copyright and redistribution obligations, and include the approved root `LICENSE` in a regenerated candidate.
- [ ] Authorize public repository visibility and the first release. Approve the version/tag and review the exact candidate.
- [ ] Confirm a private vulnerability reporting route and verify the external reporter view. If using GitHub, enable private reporting when the repository becomes public.
- [ ] Decide whether OS signing/notarization or signed attestations are required for the first release and arrange credentials or entitlement if needed.
- [ ] Approve package-manager publishing separately if wanted. Direct verified archives already have an installation path.
- [ ] If a website is authorized later, decide the domain, separate private repository and deployment. The release remains independent.

## License decision

The repository has no approved project license. Dependency notices and a green license allowlist do not grant redistribution rights for ContextSqueeze itself. Keep the candidate private pending the maintainer's decision and release authorization.

| Option | What it would mean for this project |
|---|---|
| [MIT](https://choosealicense.com/licenses/mit/) | Permissive redistribution with attribution and license notices. The text has no express patent grant. |
| [Apache-2.0](https://choosealicense.com/licenses/apache-2.0/) | Permissive redistribution with an express contributor patent grant and notice and modification obligations. |
| [MPL-2.0](https://choosealicense.com/licenses/mpl-2.0/) | File-level copyleft for distributed covered source and modifications, with room for separately licensed larger works. |

After approval, review compatibility and notices against the locked dependencies, record the chosen terms, and verify the actual release archives carry those terms.

## Fresh-user acceptance

Start with the [README](../../README.md) and only the access an authorized candidate tester needs. Use a fresh OS user profile or disposable VM and a copy of the sample project. Follow [installation](../install.md) through selecting the target, verifying the archive and installer against `SHA256SUMS`, and installing the packaged executable. Run `--version`, `paths` and `doctor` from the sample directory. Follow the [delivery demo](../quickstart.md) and verify the stated search paths, definition, and source byte range.

Follow one or more agent guides from that checkout. Run detect, dry-run, setup and doctor. Confirm the registered command launches the installed binary, discovers the tools and returns the demo source over MCP. Then locate the troubleshooting section and follow the guide for removing the registration and executable. Confirm the index and handoff policy described in the removal instructions. Restore a managed registration only if you intend to undo its most recent change.

The native installation fixture exercises the CLI and the installed MCP server from the registered launch descriptors. It uses synthetic hosts and no model credentials. A collaborator can additionally run the host-side check described in each guide. The candidate path requires repository access. Anonymous download and independent usability review are separate from the clean-profile test.

To repeat the automated checks from a source checkout, use Python 3.12 and replace `CANDIDATE_DIR`, `TARGET`, and `SOURCE_SHA` with the unpacked bundle path, [platform target](../install.md), and full commit SHA from the candidate run:

```sh
python -B scripts/release_package.py verify "CANDIDATE_DIR" --commit SOURCE_SHA
python -B scripts/release_install_smoke.py "CANDIDATE_DIR" --target TARGET --version 0.1.0 --commit SOURCE_SHA
```

The native install jobs verified all 12 listed assets and tested installation, index/search/inspect/context, exact MCP source ranges, all three generated adapters, rollback, replacement, uninstall and reinstall. [Windows x64](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49779861349/job/153363062713) · [Ubuntu x64](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49779861349/job/153363062648) · [macOS Arm64](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49779861349/job/153363062768)

The candidate run on `2319211` also passed the full locked workspace matrix, release protocol and adapter regressions, offline benchmark checks, and dependency advisory and license checks. [Validated private candidate](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49779861349/artifacts/16988179481)

## Canonical resources

The CodeSqueeze repository is the product, docs, contribution, security and benchmark home. [GitHub Releases](https://github.com/drannonymousxx/CodeSqueeze/releases) is the authoritative binary distribution path. A future website may link to the [documentation index](../README.md), [installation guide](../install.md), [benchmark methodology](../benchmarks/README.md) and releases. Website source and deployment would live in the separate private `contextsqueeze-web` repository. That site would have no binary publishing credentials or role in the release pipeline. CodeSqueeze usage and distribution remain available independently of the site.
