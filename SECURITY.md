# Security policy

This is an unofficial Linux client for Proton Drive. It invokes Proton's
official `proton-drive` CLI as a subprocess; it does not reimplement Proton's
cryptography or protocol.

## Supported versions

| Version | Supported |
|---|---|
| latest `3.33.x` release | Yes |
| older `3.x` releases | No |
| `2.x` and older | No |

Security fixes target the latest release. Older AppImages stay downloadable
but are not patched; upgrade to the latest release.

## Report a vulnerability

Do **not** open a public issue, discussion or pull request for a vulnerability.

Use GitHub's private vulnerability reporting:

<https://github.com/zhafribs/Proton-Drive-Linux-Cli/security/advisories/new>

Or email **zhafrisbs@proton.me** with `SECURITY` in the subject.

Include:

- what is affected (GUI, engine, launcher, updater, packaging, CI);
- the version or commit, and the platform (x86_64/aarch64, distro);
- reproduction steps, a proof of concept, and the impact;
- whether the issue needs a real Proton account or only local files;
- any logs with tokens, cookies or personal paths removed.

Never send a Proton password, session token or keyring secret.

## What we commit to

- Acknowledge a report within **3 days**.
- Give a triage decision and rough timeline within **7 days**.
- Ship a fix or mitigation within **90 days** of a confirmed report, sooner for
  active exploitation.
- Tell you when the fix ships, and credit you if you want.

This is a volunteer project; these are targets, not a paid support contract.

## Scope

In scope:

- the egui GUI, the Rust sync engine and the AppImage `AppRun` launcher;
- local state, config, snapshot, trash and delete-approval handling;
- the updater: release check, signed manifest, signature and revocation checks,
  staged install and rollback;
- packaging: AppImage, deb, Flatpak, Arch, Nix, systemd unit and desktop files;
- this repository's CI and release workflows.

Out of scope:

- **Proton's service and the official CLI binary.** Report those to Proton
  (<https://proton.me/support/report-a-bug>). We will still bump the pinned CLI
  when Proton ships a fix.
- Your desktop environment, kernel, FUSE, Flatpak runtime or distro packages.
- Third-party Rust crates. Report upstream; tell us so we can update the lock.
- A compromised local account: malware running as you can read the sync folder
  and state directory.

## Security invariants

The code is expected to keep these; a change that breaks one is a security
bug, not a style issue.

1. The Proton session token is never written to a file or a log.
2. A destructive batch is staged in the local trash or approved by digest.
3. A downloaded update is not executed until the signed manifest and SHA-256
   match and the staged `--smoke` boot succeeds.
4. Only the release job has `contents: write`; the signing secret is exposed
   only to the signing step.
5. State, config and lock paths are resolved once and shared by the GUI and
   the engine; cloud names are validated before they touch the filesystem.

The full threat model and residual risks are in
[`docs/audit/THREAT-MODEL.md`](docs/audit/THREAT-MODEL.md).

## Secrets and update signing

- The update signing private key lives in the GitHub `UPDATE_SIGNING_KEY`
  secret and an offline backup; it is never in the repository or a normal CI
  log.
- The successor key is offline. It signs the key-revocation feed, so a stolen
  release key can be rejected by already-installed builds.
- Revocation feeds fail closed: a missing, malformed or badly signed feed
  blocks the update.
- Rotation and revocation procedures are in
  [`docs/UPDATE-TRUST.md`](docs/UPDATE-TRUST.md).

## Local data

| Path | Contains |
|---|---|
| `~/.config/proton-sync.conf` | config; may contain proxy credentials; mode `0600` |
| `~/.local/state/proton-sync/` | state, snapshots, health, journal, approvals, trash |
| `~/ProtonDrive` | synced files (path configurable) |
| OS keyring | Proton session; read by the official CLI |

## Disclosure

We coordinate disclosure with the reporter. Once a fix is available we publish
a GitHub security advisory and a CHANGELOG entry, and credit the reporter
unless they prefer to stay anonymous. This project is AGPL-3.0-or-later; the
fix and its tests are public in this repository.
