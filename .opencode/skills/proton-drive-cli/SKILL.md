---
name: proton-drive-cli
description: Use for any task in the Proton Drive Linux CLI/GUI repo: sync engine, egui GUI, packaging, release trust, and OpenCode skills. Enforces Ponytail and the project's verification workflow.
---

# Proton Drive CLI project skill

Unofficial Linux desktop app built on Proton's official Drive CLI. Rust
workspace: `crates/core` (state, conflict, snapshot), `crates/engine` (scan,
plan, push, loop), `gui` (egui), `crates/apprun` (AppImage launcher).

## Before changing anything

Run from the repo root:

```bash
bash scripts/opencode-skills.sh --check
```

If it fails, install the pinned skills once and reload the session (`/reload`):

```bash
bash scripts/opencode-skills.sh
```

Read `AGENTS.md`. The official Proton CLI stays a subprocess; never reimplement
its auth, encryption or transfers.

## Always

- Ponytail mode: the smallest complete change, no unrequested options.
- Load the relevant skill before acting:
  - Plan / design: `brainstorming`, `writing-plans`, `grilling`, `improve-codebase-architecture`
  - Bug: `systematic-debugging`, `investigate-first`
  - Implement: `tdd`, `implement`, `surgical-patch`
  - Verify: `verification-before-completion`
  - Review / ship: `code-review`, `conventional-commit-review`, `pr`, `git-workflow`
  - Security: `security-audit`, `security-and-hardening`
  - Performance: `performance-optimization`
  - Docs: `documentation-and-adrs`, `humanizer`, `writing-for-agents`
  - Architecture / diagrams: `graphify`, `archify`
  - UI: `ui-ux-pro-max` (egui, not web)
  - Session: `handoff`, `skill-scout`
- Every user-visible change bumps `GUI_VERSION` in `gui/src/main.rs` and adds a
  CHANGELOG entry.
- Never weaken the delete approval, path-safety or update-signing checks to make
  a test pass.

## Verify

```bash
cargo test --workspace --all-targets
cargo clippy --release --workspace --all-targets -- -D warnings
```

Packaging or release changes also run the matching `scripts/check-*.sh`.
Report what was verified and what was not.
