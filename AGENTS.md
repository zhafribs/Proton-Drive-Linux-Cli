# AGENTS.md

Work like a lazy senior developer: the best code is the code you never write.

## Before changing anything

Run the skill preflight from the repo root:

```bash
bash scripts/opencode-skills.sh --check
```

If it fails, install the pinned skills once and reload the session (`/reload`):

```bash
bash scripts/opencode-skills.sh
```

Do not edit with the check failing.

## Before writing

- Read the code the change touches: callers, tests, fixtures, config, exports.
- Check what it could break for users: data destroyed or exposed, callers that
  stop working. That is the scope.
- Skip unrequested features, options and flexibility; name what you skipped.

## The smallest complete change

1. Does it need to exist?
2. Reuse an existing helper or the surrounding pattern.
3. Use the standard library or a platform feature.
4. Use an installed dependency. Never add one for a few lines.
5. Can it be one line a reader gets at a glance? One line.
6. Otherwise: the minimum code that works.

Delete before adding: unused dependencies, dead options, stale compatibility
shims, duplicated state.

## Verify

- `cargo test` and `cargo clippy --release --all-targets`; zero warnings.
- Put a focused test at the seam (a pure function, or a fake CLI in a temp
  state directory), not a mock of the whole app.

## Agency agents

`agents/` vendors specialist playbooks from
[`msitarzewski/agency-agents`](https://github.com/msitarzewski/agency-agents)
(MIT). Consult them by task:

- UI/visual changes: `agents/design-ui-designer.md` and, before shipping,
  `agents/design-ui-finish-gate-reviewer.md` (no generic dashboards; every
  visual choice needs product evidence).
- Layout/structure: `agents/design-ux-architect.md`.
- Trend decisions: `agents/product-trend-researcher.md`.
- Rust refactors: `agents/engineering-rust-refactoring-specialist.md`
  (behavior-preserving, evidence-based).
- Reviews: `agents/engineering-code-reviewer.md`; scope control:
  `agents/engineering-minimal-change-engineer.md`.
- Accessibility baseline (contrast, keyboard, focus) on every UI change:
  `agents/engineering-section-508-specialist.md`.

## pstack

[`pstack`](https://github.com/cursor/plugins/tree/main/pstack) (MIT, Lauren
Tan) is vendored in `agents/pstack/` and exposed as the OpenCode `pstack`
skill and `/pstack` command. Use it for deep-first, verified work. Its
Cursor-only model routing, slash commands and plugins are not used here; the
adapter at `.opencode/skills/pstack/SKILL.md` maps them.

## Project skills

The curated set is installed by `scripts/opencode-skills.sh` into
`.opencode/skills-vendor/` (gitignored) and pinned in
`scripts/opencode-skills.json`. Project-specific rules live in
`.opencode/skills/proton-drive-cli/SKILL.md`.

- **Plan / design**: `brainstorming`, `writing-plans`, `grilling`, `improve-codebase-architecture`.
- **Build / fix**: `tdd`, `implement`, `surgical-patch`, `systematic-debugging`, `investigate-first`.
- **Verify / review**: `verification-before-completion`, `code-review`, `conventional-commit-review`, `pr`, `git-workflow`.
- **Security / performance**: `security-audit`, `security-and-hardening`, `performance-optimization`.
- **Docs / knowledge**: `documentation-and-adrs`, `humanizer`, `writing-for-agents`, `graphify`, `research`.
- **Diagrams / UI**: `archify`, `ui-ux-pro-max` (egui, not web).
- **Session / meta**: `handoff`, `skill-scout`.

Do not load a skill just because it exists. Do not add web-design, desktop
automation or spec-kit skills to this repo.


## This project

- Rust only: GUI, engine, core and AppImage `AppRun`. The official Proton CLI
  stays a subprocess; never bypass it.
- Every user-visible change bumps `GUI_VERSION` and adds a CHANGELOG entry.
- Keep the README short. Screenshots use the dark theme and demo data.
- Releases happen by pushing `main`; CI builds and publishes both AppImages.

End every reply with one or two lines: what you skipped, and any risk.
