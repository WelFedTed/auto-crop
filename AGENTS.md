# Instructions for AI coding agents

This file is for any AI coding agent working in this repository. [CLAUDE.md](CLAUDE.md) carries the same rules for Claude Code; keep them in sync.

**Status: early development (pre-alpha); Windows builds are released (0.0.10, 2026-12-07), macOS and Linux are frozen (B23). The ROADMAP.md progress table is the state of the work. Do only what the owner asks.** Read [PLAN.md](PLAN.md), the [decision log](docs/plan/00-decision-log.md) (authoritative) and [ROADMAP.md](ROADMAP.md) before changing anything.

## Ticking rule (ROADMAP.md)

- Tick a box (`- [x]`) **only in the commit that implements and verifies the item** (tests or measurements pass).
- **Never tick a GATE item by inference**; link measured evidence.
- **Never renumber or delete an ID.** Retired items disappear; their IDs are never reused. Append new items with the next free ID.
- Run `cargo xtask roadmap-check` (once it exists) before committing.

## Other rules

- **No GitHub Actions** (B24): the workflows are disabled. Never run, re-run, re-enable or add one without the owner's word. Run the checks locally ([docs/dev/local-checks.md](docs/dev/local-checks.md)) before pushing, and say what was not checked.
- Decisions B1-B24 and assumptions A-1..A-12 in the decision log are binding. Raise disagreements with the owner; do not override silently.
- No AGPL, GPL or non-commercial dependencies or weights. No telemetry, no network by default.
- Sign off commits (`git commit -s`), Conventional Commits, push to `main` (the owner's workflow).
- Disclose AI assistance as described in [CONTRIBUTING.md](CONTRIBUTING.md).
