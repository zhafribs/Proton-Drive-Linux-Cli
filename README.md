# Proton Drive for Linux — AppImage, deb, RPM, Flatpak + Arch

![Latest release](https://img.shields.io/github/v/release/zhafribs/Proton-Drive-Linux-Cli)
![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-6d4aff)
![Rust only](https://img.shields.io/badge/Rust-only-000?logo=rust)
![Arch: x86_64 + aarch64](https://img.shields.io/badge/arch-x86__64%20%2B%20aarch64-lightgrey)
![Proton Drive CLI: 0.9.0](https://img.shields.io/badge/Proton%20Drive%20CLI-0.9.0-6D4AFF)
![Languages: English + Bahasa Melayu](https://img.shields.io/badge/languages-English%20%2B%20Bahasa%20Melayu-4B8BBE)

**An unofficial Proton Drive desktop app for Linux** — two-way folder sync, a
cloud file manager, tray, notifications and in-app updates, built on Proton's
**official, unmodified Drive CLI**.

The GUI, sync engine and AppImage launcher are **Rust**; the bundled CLI is
Proton's own Rust binary. Nothing is bundled twice: the AppImage and Flatpak
carry the whole app, the .deb and RPM install that tested AppImage, and the
Arch package installs the native payload — no Python, no Qt, no AUR.

> Unofficial. Not affiliated with, endorsed, sponsored or supported by Proton
> AG. "Proton Drive" is a trademark of Proton AG.

**[Download the latest AppImage, .deb, RPM, Flatpak or Arch package →](https://github.com/zhafribs/Proton-Drive-Linux-Cli/releases/latest)**

Every published build stays on the releases page; older releases are never
pruned automatically.

## Quick start

1. Choose the **x86_64** or **aarch64** AppImage, then make it executable:
   ```bash
   chmod +x ProtonDrive-CLI-*-x86_64.AppImage
   ```
   On Debian or Ubuntu you can install the matching `.deb` instead:
   ```bash
   sudo apt install ./proton-drive_*_amd64.deb
   ```
   On Fedora or openSUSE, install the matching RPM:
   ```bash
   sudo dnf install ./proton-drive-*-1.x86_64.rpm   # Fedora
   sudo zypper install ./proton-drive-*-1.x86_64.rpm # openSUSE
   ```
   Or install the x86_64 Flatpak:
   ```bash
   flatpak install --user ./proton-drive_*_x86_64.flatpak
   flatpak run io.github.zhafribs.protondrivecli
   ```
   On Arch Linux, install the native x86_64 package (no AppImage, no FUSE):
   ```bash
   sudo pacman -U ./proton-drive-*-x86_64.pkg.tar.zst
   ```
   Its in-app update button installs the next package through polkit; without
   a polkit agent it shows the `sudo pacman -U` command instead.
2. Run it and click **Sign in** in the bottom-left account pill — Proton's CLI
   opens a terminal for 2FA.
3. **Settings → pick your sync folder → Save.** The app installs a systemd
   *user* service; from then on `~/ProtonDrive` mirrors your Drive.

The AppImages work on x86_64 and aarch64 Linux with **glibc ≥ 2.28** and FUSE,
with or without a systemd user session. The .deb, RPM, Flatpak and Arch
package are systemd desktop installs. The RPM, Flatpak and Arch package are x86_64
only. See
[docs/FLATPAK.md](docs/FLATPAK.md). If an AppImage won't start:
install `libfuse2` / `fuse2` / `fuse-libs`, or run with
`APPIMAGE_EXTRACT_AND_RUN=1`.

## Screenshots

| Home | My files |
|:---:|:---:|
| ![Home](docs/screenshots/home-3.33.0.png) | ![My files](docs/screenshots/files-3.33.0.png) |

| Settings | Photos |
|:---:|:---:|
| ![Settings](docs/screenshots/settings-3.33.0.png) | ![Photos](docs/screenshots/photos-3.33.0.png) |

**English and Bahasa Melayu are built in.** The same Home screen in Malay:

| Home in Bahasa Melayu | About |
|:---:|:---:|
| ![Home in Malay](docs/screenshots/home-ms-3.33.0.png) | ![About](docs/screenshots/about-3.33.0.png) |

*Dark theme shown. Light, dark and system themes are built in, with five
interface-size presets plus a custom 50%-200% slider.*

**Reliability:** a 60-cycle churn soak, update rollback/fault matrix and an
opt-in real-account E2E live in [docs/RELIABILITY.md](docs/RELIABILITY.md).

## If sync stops

Run the windowless report on the machine that is stuck:

```bash
./ProtonDrive-CLI-*-x86_64.AppImage --diagnose > proton-diagnose.txt
```

It distinguishes a network/proxy failure from an expired session and includes
the last engine log lines. See
[docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) for the three failure
modes and what actually fixes each one.

## Features

- **Folder sync** — `~/ProtonDrive` mirrors `/my-files` both ways: local edits
  upload within seconds (inotify), cloud changes arrive in about a second from
  Proton's event stream, and renames/moves are followed server-side without
  re-uploading. The check interval (**Instant** = 30 s; **Off** = manual) and
  a 3 s size fingerprint are fallbacks if the event listener cannot start.
- **Conflict guard** — both-sides edits keep both copies; more than 25
  conflicts in one cycle are held for review instead of copying the whole
  library. See [docs/SYNC.md](docs/SYNC.md).
- **My files** — upload files/folders (or drag-and-drop them in), download,
  rename, move, multi-select, search, sortable columns, back/forward,
  breadcrumbs and a restorable **Trash**.
- **Photos** — the account's photo timeline as a **day-grouped tile grid with
  real thumbnails** (PNG and JPEG decoded in-process, downscaled and cached),
  with the day label pinned while you scroll. **Sync photos** checks Proton
  Photos on its own; select tiles to **Download all** (missing copies only) or
  **Delete** (moves
  to the Proton photos trash and moves the local copy to
  `<photo folder>/.proton-photos-trash`). A tile says whether a
  photo is missing, still downloading, a different copy, or has a duplicate
  name instead of showing a silent blank. **Two-way sync with `~/ProtonPhotos`**:
  new files upload, new cloud photos download, and deletions travel both ways —
  a local delete trashes the cloud copy, a cloud trash moves the local file to
  the photo trash —
  but only for photos the engine has already seen in sync, with an
  unmounted-folder guard and a 25-deletions cap per cycle. Nothing is
  overwritten: a name whose size differs on both sides keeps both copies, and a
  0-byte file left by an interrupted download is replaced from a verified copy.
  `PROTON_SYNC_PHOTOS=0` (or `PROTON_SYNC_PHOTOS_DELETES=0` for deletions only)
  and `PROTON_SYNC_PHOTOS_LOCAL` are settable in Settings → Photos.
- **Home** — one plain-language status orb with pause (15 min, 1 h, until
  resumed), file count and disk usage in the sidebar, a live transfer progress
  bar and queue, and the activity feed (uploads, downloads, removals,
  conflicts) with search and a raw log tab.
- **Settings** — selective sync, never-sync patterns, instant upload, check
  intervals, notifications, light/dark/system theme, interface size, tray,
  start-at-login, menu install and **in-app updates** (SHA-256 verified).
- **First run and language** — a one-time setup wizard; English or Bahasa
  Melayu across every page, dialog and menu. See
  [docs/LOCALIZATION.md](docs/LOCALIZATION.md).
- **Portable sync** — the systemd user unit is used when available; without
  it the GUI supervises the engine, restarts it after a crash and adopts the
  running process after a GUI restart.
- **Recovery** — a **Recovery** page lists local trash with restore/permanent
  delete, groups engine-created conflict copies with keep-current /
  use-conflict-copy / keep-both actions, and keeps checksum-verified
  `state.json` snapshots. A read-only recovery check is shown in
  About → Diagnostics.
- **Tray + notifications** — a status dot tells you the state at a glance:
  green when synced, cyan while syncing or signing in, blue while the engine
  starts, magenta on the welcome screen, amber when paused or your session
  expired, grey when the engine is stopped, red on error. Hovering names the
  exact state. Click it to reopen the window (it floats on Hyprland). Closing
  the window keeps syncing in the background.
- **Account** — the bottom-left pill shows your email and live status; sign in
  or sign out from its menu.

**Safety built in:** deletes follow both ways but **only to trash** (never
permanent); large batches wait for your explicit approval, an empty-side wipe
guard blocks sick scans, and conflicts keep both versions. Cloud deletions go
to the desktop trash; file deletions go to
`~/.local/state/proton-sync/trash`, and photo deletions go to
`<photo folder>/.proton-photos-trash`. One app-wide lock protects the CLI's
keyring session.

## Use the CLI directly

The upstream CLI is untouched — arguments pass straight through:

```bash
./ProtonDrive-CLI-*-x86_64.AppImage --help
./ProtonDrive-CLI-*-x86_64.AppImage auth login
./ProtonDrive-CLI-*-x86_64.AppImage filesystem list /my-files
```

Put it on your `PATH` as `proton-drive` with `./install-command.sh`.

## NixOS / Nix

This repository is a flake. It builds the GUI, the Rust sync engine and
bundles Proton's official CLI (checksum-verified in `nix/sources.nix`).
No AppImage or FUSE is involved.

### Home Manager (app + background sync)

```nix
{
  inputs.proton-drive.url = "github:zhafribs/Proton-Drive-Linux-Cli";
  inputs.proton-drive.inputs.nixpkgs.follows = "nixpkgs";

  # in your home-manager configuration:
  imports = [ inputs.proton-drive.homeManagerModules.default ];
  programs.proton-drive.enable = true;
}
```

This installs the app and a `proton-sync.service` user unit running
`proton-engine`, which is what the GUI's Start/Stop and "start at login"
controls use. Sync folder defaults to `~/ProtonDrive`.

### NixOS (system-wide package)

```nix
{
  inputs.proton-drive.url = "github:zhafribs/Proton-Drive-Linux-Cli";
  inputs.proton-drive.inputs.nixpkgs.follows = "nixpkgs";

  # in a NixOS module:
  imports = [ inputs.proton-drive.nixosModules.default ];
  services.proton-drive.enable = true;
}
```

Or just add the package:

```nix
environment.systemPackages = [ inputs.proton-drive.packages.${pkgs.system}.default ];
```

### Updating

```bash
nix flake update proton-drive
sudo nixos-rebuild switch   # or home-manager switch
```

A GUI update is a new commit; Proton CLI updates only require
`./nix/update.sh` (run automatically by CI when `upstream.lock` changes).

## Build from source

Install Rust with [rustup](https://rustup.rs/), then `wget` and
`rsvg-convert` (optional: `desktop-file-validate`, `appstreamcli`):

```bash
./build.sh                    # x86_64 and aarch64 AppImages
./scripts/build-deb.sh all    # matching .deb packages
./scripts/build-rpm.sh all    # matching RPM packages
./scripts/build-flatpak.sh    # x86_64 Flatpak bundle
./scripts/build-pkg.sh        # native x86_64 Arch package
```

`build.sh` downloads and **SHA-512-verifies** Proton's CLI, builds the Rust
GUI, sync engine and `AppRun` launcher, and packages the AppImage. No binaries
are committed. Full guide:
[docs/INSTALL-FROM-SOURCE.md](docs/INSTALL-FROM-SOURCE.md).

## Project layout

```
gui/                 egui desktop app: Home, My files, Settings, tray, updater
crates/core/         shared config / state / health / snapshot types
crates/engine/       two-way Rust sync engine
crates/apprun/       Rust AppImage entry point
build.sh             download -> verify -> build -> package -> validate
scripts/build-deb.sh install the tested AppImage as a Debian package
scripts/build-rpm.sh install the tested AppImage as an RPM
scripts/build-pkg.sh install the tested payload as a native Arch package
scripts/build-flatpak.sh ship the tested AppImage in a Flatpak sandbox
upstream.lock        Proton CLI version + SHA-512s (written by check-upstream.sh)
scripts/             upstream check, release notes, licence texts, dev install
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, build/test commands and the
change rules, [SECURITY.md](SECURITY.md) to report a vulnerability privately,
and [docs/README.md](docs/README.md) for the documentation index.

## License

This project's own code is **AGPL-3.0-or-later** — see [`LICENSE`](LICENSE) and
[`NOTICE`](NOTICE). The bundled Proton CLI is a separate **MIT, © Proton AG**
program run as a subprocess; its notice ships in every AppImage. Third-party
crate licences are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)
and inside the AppImage. No Qt, PyQt6, CPython or GPL-only components.
