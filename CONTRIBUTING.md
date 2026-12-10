# Contributing

Thanks for helping. This is an unofficial Linux client for Proton Drive, not
affiliated with Proton AG.

## Ground rules

- The project is **AGPL-3.0-or-later**. By contributing you agree your work is
  licensed under the same terms. There is no CLA.
- Be decent. The [Code of Conduct](CODE_OF_CONDUCT.md) applies.
- **Never reimplement Proton's protocol.** The official `proton-drive` CLI stays
  a subprocess. Replacing it with direct API calls, a copied token, or a custom
  crypto implementation is out of scope.
- Never weaken the delete approval, path-safety or update-signing checks to
  make a test pass.
- Smallest complete change. Do not add an option, abstraction or dependency
  nobody asked for; name what you skipped.

## Setup

Rust is pinned by `rust-toolchain.toml` (1.99.1, with clippy):

```bash
rustup toolchain install
```

Install the native GUI and build tools. Debian/Ubuntu:

```bash
sudo apt install build-essential pkg-config libgl1-mesa-dev libx11-dev \
  libxcursor-dev libxi-dev libxkbcommon-dev libxrandr-dev \
  libwayland-dev libsecret-1-dev wget librsvg2-bin file \
  desktop-file-utils appstream
```

Fedora and Arch need the equivalent packages (`gcc`, `make`, `pkg-config`,
Mesa/X11/Wayland headers, `libsecret`, `wget`, `librsvg2-tools`/`librsvg`,
`desktop-file-utils`, `appstream`).

If you use OpenCode, the repo has a preflight; see [AGENTS.md](AGENTS.md):

```bash
bash scripts/opencode-skills.sh --check
```

## Build and test

```bash
cargo test --workspace --all-targets
cargo clippy --release --workspace --all-targets -- -D warnings
cargo build --release -p proton-drive-gui -p proton-engine -p proton-drive-apprun
```

The workspace target directory is pinned to `gui/target/` by
`.cargo/config.toml`; `build.sh` and CI rely on that path.

Full packages:

```bash
./build.sh                    # x86_64 + aarch64 AppImages
./scripts/build-deb.sh all    # matching .deb packages
./scripts/build-flatpak.sh    # x86_64 Flatpak
./scripts/build-pkg.sh        # native x86_64 Arch package
```

`build.sh` downloads Proton's CLI and verifies the SHA-512 from
`upstream.lock` before packaging. A local build without zig inherits the host
glibc and is **not** a release artifact.

## Project layout

| Path | What it is |
|---|---|
| `gui/` | egui desktop app: Home, My files, Photos, Settings, tray, updater |
| `crates/core/` | shared config, state, health, snapshot and time types |
| `crates/engine/` | two-way sync engine: scan, plan, push, loop, recovery |
| `crates/apprun/` | AppImage entry point; routes GUI, engine or Proton CLI |
| `build.sh` | download → verify → build → package → validate AppImage |
| `scripts/` | packaging, release trust, upstream check, benchmarks |
| `nix/` | flake package, NixOS and Home Manager modules |
| `docs/` | architecture, sync, updater, compatibility, audits |

## Rules for changes

- **User-visible change:** bump `GUI_VERSION` in `gui/src/main.rs` and add a
  CHANGELOG section. The release check requires the top section to match the
  version and contain at least one bullet.
- **State compatibility:** the GUI parses `state.json`, `remote-snapshot.json`,
  `health.json` and the journal directly. A shape change needs a migration or a
  compatibility read, not just a new struct.
- **Safety:** deletion needs trash staging or a digest approval. Cloud names
  are validated before they touch the filesystem. Symlinks and special files
  stop the cycle instead of looking like deletions.
- **Dependencies:** use the standard library or an installed crate. A new
  dependency needs a reason the code cannot show.
- **UI:** dark theme screenshots with demo data, keyboard operation, AccessKit
  names, and contrast that meets the existing accessibility checks.
- **Docs:** if behaviour changes, update the doc that describes it:
  [ARCHITECTURE.md](docs/ARCHITECTURE.md), [SYNC.md](docs/SYNC.md),
  [UPDATE-TRUST.md](docs/UPDATE-TRUST.md), [COMPATIBILITY.md](docs/COMPATIBILITY.md),
  [TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).
- **Skills:** `.opencode/skills-vendor/` is installed, not committed. Do not
  commit the vendor clones.

## Packaging rules

- One script per format; do not fold a new distro into `build.sh`.
- Verify every downloaded binary against a published checksum; never commit
  Proton's CLI.
- Release builds use `REQUIRE_GLIBC_FLOOR=1` and cargo-zigbuild at glibc 2.28.
- Run `./scripts/check-release.sh` after a build; it checks the changelog,
  version, metadata, AppImage/deb names and signatures.
- `./scripts/repro-check.sh` must produce byte-identical AppImages for the same
  `SOURCE_DATE_EPOCH`.

## Commit and pull request

Use Conventional Commits, for example:

```text
fix(sync): keep a local file when an upload fails
feat(settings): add a worker ceiling
docs(architecture): describe the engine loop
```

The PR body should say:

- **Summary:** what changed and why.
- **Testing:** commands run and their result; name what you did not run.
- **Risk:** data loss, compatibility, packaging or update-trust impact.

Keep one concern per PR. Include a screenshot for a UI change. Do not mix a
dependency bump, a refactor and a behaviour change in one review.

## Upstream CLI updates

`upstream.lock` is generated by `scripts/check-upstream.sh`; never edit it by
hand. CI runs the check on a schedule. When the CLI version changes, rebuild,
run the tests, and update any doc that names the version.

## Security

Do not report vulnerabilities in a public issue. See [SECURITY.md](SECURITY.md).

## Docs

- [Architecture](docs/ARCHITECTURE.md)
- [Sync engine](docs/SYNC.md)
- [Authentication and sessions](docs/AUTH.md)
- [Update trust](docs/UPDATE-TRUST.md)
- [Linux compatibility](docs/COMPATIBILITY.md)
- [Troubleshooting](docs/TROUBLESHOOTING.md)
- [Reliability evidence](docs/RELIABILITY.md)
- [Docs index](docs/README.md)
