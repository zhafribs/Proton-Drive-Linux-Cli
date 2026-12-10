# Documentation

Start with the root [README](../README.md). Contributing and security have
their own files: [CONTRIBUTING.md](../CONTRIBUTING.md),
[SECURITY.md](../SECURITY.md), [CODE_OF_CONDUCT.md](../CODE_OF_CONDUCT.md).

## Core

| Doc | What it answers |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | What the crates are, how the GUI, engine and official CLI fit together, where state lives. |
| [SYNC.md](SYNC.md) | How one sync cycle works: scan, plan, push, conflicts, deletes, recovery. |
| [AUTH.md](AUTH.md) | How sign-in, the keyring session, 2FA, locking and session loss work. |
| [UPDATE-TRUST.md](UPDATE-TRUST.md) | Signed updates, key rotation, revocation feeds and reproducible builds. |
| [COMPATIBILITY.md](COMPATIBILITY.md) | The honest Linux/desktop support matrix. |
| [TROUBLESHOOTING.md](TROUBLESHOOTING.md) | Sync stopped or the status is red: the three failure modes. |
| [RELIABILITY.md](RELIABILITY.md) | What CI proves, what needs a real account, what is not proven. |

## Build and packaging

| Doc | What it answers |
|---|---|
| [INSTALL-FROM-SOURCE.md](INSTALL-FROM-SOURCE.md) | Build the AppImage or run from a checkout. |
| [FLATPAK.md](FLATPAK.md) | Flatpak bundle limits and permissions. |
| [LOCALIZATION.md](LOCALIZATION.md) | English and Bahasa Melayu strings. |
| [UPSTREAM.md](UPSTREAM.md) | CLI features that would unlock better sync. |

## Design, performance and roadmap

| Doc | What it answers |
|---|---|
| [design/CLARITY.md](design/CLARITY.md) | The UI design system and rationale. |
| [performance/fast-start-sync.md](performance/fast-start-sync.md) | Fast-start measurements, defaults, rollback. |
| [performance/scan-benchmark.md](performance/scan-benchmark.md) | Local scan baseline. |
| [roadmap/](roadmap/) | Milestones M1–M11, one file each. |
| [rust-port.md](rust-port.md) | Historical record of the Python-to-Rust engine port. |

## Audits and research

| Doc | What it answers |
|---|---|
| [audit/FINAL-REPORT.md](audit/FINAL-REPORT.md) | The full product audit. |
| [audit/FINDINGS.md](audit/FINDINGS.md) | Findings and fixes by release. |
| [audit/THREAT-MODEL.md](audit/THREAT-MODEL.md) | Assets, trust boundaries, threats, residual risks. |
| [audit/LICENSE-REVIEW.md](audit/LICENSE-REVIEW.md) | Licence review (historical; the project is AGPL-3.0-or-later since 3.33.14). |
| [research/](research/) | Upstream architecture and optimisation notes. |
