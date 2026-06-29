---
name: ai-issue-tracker
description: Use when planning, creating, selecting, updating, or validating repo-local work items managed by the `ait` CLI. This skill is for AI agents working in repositories that store epics and issues as Markdown under `issues/`, with dependencies expressed as epic/issue IDs.
---

# AI Issue Tracker

Use the `ait` CLI as the source of truth for repo-local planning. Prefer commands over manual file edits so issue IDs, numbering, dependencies, and statuses stay consistent.

## Core Workflow

When asked to plan work:

1. Run `ait epic list` to inspect existing epics.
2. Create a focused epic with `ait epic create <title> --summary <text>` when no suitable epic exists.
3. Create small issues with `ait issue create <epic> <title> --summary <text> --acceptance <text>`.
4. Add dependencies with `--depends <issue-id>` during creation or `ait issue depend <issue-id> <dependency-id>` afterward.
5. Run `ait validate` before handing work back.

When asked to choose work:

1. Run `ait next` to find issues whose dependencies are satisfied.
2. Use `ait issue show <issue-id>` before implementation.
3. Mark the chosen issue with `ait issue status <issue-id> in_progress`.

When finishing work:

1. Update relevant issue notes only when useful for future agents.
2. Mark completed work with `ait issue status <issue-id> done`, or `review` when human review is still needed.
3. Run `ait validate`.

## Command Reference

Use `ait help` for the latest command list when uncertain.

```sh
ait epic create <title> --summary <text>
ait epic list
ait epic show <epic>
ait issue create <epic> <title> --summary <text> --acceptance <text> [--depends <issue-id> ...]
ait issue list [--epic <epic>]
ait issue show <issue-id>
ait issue status <issue-id> <status>
ait issue depend <issue-id> <dependency-id>
ait skill init [--path <skills-dir>] [--force]
ait next
ait validate
ait graph
```

Use `ait next` to select dependency-ready work. Use `ait graph` only when a dependency diagram is useful.

## Rules

- Do not manually renumber issue files.
- Do not invent dependency IDs; dependencies must point to existing issues.
- Keep issues small enough to be a clear unit of work.
- Use statuses supported by `ait`: `todo`, `ready`, `in_progress`, `blocked`, `review`, `done`, `wont_do`.
- Treat `issues/` Markdown files as reviewable project state that should be committed with related planning changes.
