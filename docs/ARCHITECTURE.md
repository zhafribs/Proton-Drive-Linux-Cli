# Architecture

Proton Drive for Linux is a native Rust desktop shell around Proton's official
`proton-drive` CLI. The GUI, the background sync engine and the AppImage
launcher are this repository's code. Proton's CLI is the only component that
talks to Proton: it owns authentication, encryption, transfers and the remote
tree.

The word "engine" below means this repository's `proton-engine`, not Proton's
CLI.

## Why the boundary exists

Reimplementing Proton's protocol, crypto or token refresh would be a second
client to keep correct against a moving API. Instead:

- the CLI is a subprocess with a stable command surface;
- the app reads the CLI's keyring session only for the read-only event stream
  and account quota;
- every transfer, listing, rename, trash and login goes through the CLI;
- the app never writes a session token to a file or a log.

That boundary is an account-safety decision, not a temporary shortcut.

## Components

```text
┌───────────────────────────── gui (eframe/egui) ─────────────────────────────┐
│ Home · My files · Photos · Settings · Activity · Recovery · Cloud · About   │
│ tray · notifications · updater · systemd user service control               │
└───────────────┬───────────────────────────────┬─────────────────────────────┘
                │ files: state/health/snapshot  │ CLI calls (browsing, identity)
                │ wake / audit-request          │
┌───────────────▼───────────────┐      ┌────────▼────────────────────────────┐
│ crates/engine (proton-engine) │      │ official proton-drive CLI           │
│ scan · plan · execute · loop  │─────►│ auth · crypto · transfers · trash   │
│ events · quota · photos       │      └────────┬────────────────────────────┘
└───────────────┬───────────────┘               │ HTTPS
                │ shared files                  ▼
        ~/.local/state/proton-sync/        Proton Drive API
```

All CLI calls — GUI, engine and sign-in — are serialized by `cli.lock` (the
GUI falls back after 60 s rather than freeze). Two CLI processes refreshing
the keyring at the same time can lose the session; the lock is why the engine
probes the session once before starting parallel workers. See
[`AUTH.md`](AUTH.md).

### `crates/core` — shared schema

Owns the types both sides parse, so the GUI and engine cannot drift:

| Module | Purpose |
|---|---|
| `conf.rs` | `~/.config/proton-sync.conf` parser and defaults |
| `state.rs` | per-path sync fingerprints (`state.json`) |
| `snapshot.rs` | cached remote tree (`remote-snapshot.json`) |
| `health.rs` | engine telemetry (`health.json`) and error classification |
| `state_snapshot.rs` | rotating state backups before risky operations |
| `delete_approval.rs` | digest of a reviewed mass-delete |
| `local_trash.rs` | local trash manifest and restore |
| `conflict.rs` | conflict cache and acknowledgement |
| `time.rs` | journal/state timestamp parsing |

### `crates/engine` — sync engine

| Module | Purpose |
|---|---|
| `loop_.rs` | process lock, scheduler, one cycle, event/wake wiring |
| `cli.rs` | CLI argv wrapper, timeout, shared lock |
| `scan.rs` | local tree and remote tree scans |
| `filter.rs` | selective sync, exclude globs, names that never sync |
| `plan.rs` | pure `(remote, local, state) -> actions` planner |
| `execute.rs` | runs actions through the CLI, batches, staging |
| `state_update.rs` | pure state update after a cycle |
| `firstsync.rs` | overlapped first download |
| `events.rs` | Proton event stream, read-only keyring session |
| `push.rs` | `fs size` fingerprint fallback |
| `photos.rs` | two-way `/photos` ↔ `~/ProtonPhotos` sync |
| `quota.rs` | read-only storage quota |
| `policy.rs` | RAM-aware worker limits |
| `health.rs` | `health.json` writes |
| `action.rs` | action enum and audit holds |

The planner is deliberately pure and tested against fixtures; see
[`SYNC.md`](SYNC.md) for the decision order.

### `crates/apprun` — AppImage entry point

A small Rust binary that routes `AppRun`:

- no argument → `proton-drive-gui`;
- `__sync-engine` → `proton-engine --loop`;
- `__gui`, `--smoke`, `--diagnose` → the GUI;
- anything else → the bundled official CLI, unchanged.

### `gui` — desktop app

Modules: `main.rs` (window, version), `ui/` (Home, Files, Photos, Settings,
Activity, Recovery, Cloud, About, Audit), `cli.rs` (CLI resolution and calls),
`clilock.rs` (shared lock), `conf.rs`, `health.rs`, `journal.rs` (systemd
journal), `service.rs` (unit, pause, supervisor), `tray.rs`, `notify.rs`,
`release.rs` (update check/verify/install), `prefs.rs`, `paths.rs`,
`desktop.rs`, `portal.rs`, `system_theme.rs`, `i18n.rs`.

The GUI reads `health.json`, `state.json` and the snapshot directly. It does
not run a second sync loop.

## Files and directories

| Path | Owner | Contents |
|---|---|---|
| `~/.config/proton-sync.conf` | user + GUI | sync root, interval, deletes, excludes, proxy; mode `0600` |
| `~/.config/proton-sync/prefs.json` | GUI | theme, language, window preferences |
| `~/.local/state/proton-sync/state.json` | engine | per-path local/remote fingerprints |
| `…/remote-snapshot.json` | engine | cached remote tree for instant GUI and fast start |
| `…/health.json` | engine | status, counts, holds, last cycle |
| `…/cli.lock` | GUI + engine | one CLI process at a time |
| `…/sync.lock` | engine | one engine loop per state directory |
| `…/deletes-approval.json` | GUI → engine | digest approval for a reviewed mass delete |
| `…/trash-manifest.json` | engine | local trash entries and restore metadata |
| `…/conflicts-cache.json`, `conflicts-ack.json` | GUI + engine | conflict visibility |
| `…/photos-state.json` | engine | photos that may be deleted safely |
| `…/quota.json` | engine | last read-only quota snapshot |
| `~/.config/systemd/user/proton-sync.service` | GUI | background engine unit |
| `~/ProtonDrive`, `~/ProtonPhotos` | user | synced folders (configurable) |

Changing the local or remote sync root archives the old state files with an
`.old-<timestamp>` suffix and starts a fresh scan. Explicit sign-out removes
the account's state and cloud caches after `auth logout` succeeds.

## Sync triggers

The engine's first cycle runs immediately. Later cycles run on the earliest of:

1. the configured interval (Settings → check interval; `0` = manual);
2. an inotify event in the sync folder or photo folder;
3. a Proton event-stream event (read-only CLI session);
4. the `fs size` fingerprint watcher when the event stream is unavailable;
5. a manual wake: the GUI writes `wake`; "Run full check now" writes
   `audit-request`, which also forces a full re-list.

The interval is the final fallback. See [`SYNC.md`](SYNC.md).

## Updater and packaging

The updater checks GitHub Releases, verifies an Ed25519-signed `SHA256SUMS`,
checks the AppImage SHA-256, refuses revoked keys/tags, stages a `--smoke`
boot and rolls back on failure. The details and the key rotation/revocation
procedure are in [`UPDATE-TRUST.md`](UPDATE-TRUST.md).

`build.sh` downloads the CLI, verifies Proton's SHA-512 from `upstream.lock`,
builds the three Rust binaries, stages the AppDir and validates it. The deb,
Flatpak and Arch scripts install the tested AppImage or payload; they do not
rebuild the app independently. [`COMPATIBILITY.md`](COMPATIBILITY.md) is the
support matrix, and [`../CONTRIBUTING.md`](../CONTRIBUTING.md) has the build
commands.

## Invariants

1. Proton's CLI stays a subprocess; no direct Proton API writes, no copied
   token, no custom crypto.
2. The GUI and engine only exchange files with documented shapes; a schema
   change needs a migration.
3. A destructive batch is staged or approved; a wipe guard cannot be approved.
4. Cloud names are validated before any filesystem join; symlinks and special
   files stop the cycle.
5. Every CLI call runs under `cli.lock`.
6. An update is not executed before its signature and digest verify.
