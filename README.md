# AI Issue Tracker

`ait` is a small, git-native issue tracker intended for AI agents and humans.
It stores all state in Markdown files under `issues/`.

```text
issues/
  my-epic/
    EPIC.md
    001-first-task.md
    002-second-task.md
```

## Commands

```sh
cargo run -- epic create "Authentication"
cargo run -- issue create authentication "Build login form"
cargo run -- issue list
cargo run -- issue status authentication/001-build-login-form in_progress
cargo run -- issue depend authentication/002-wire-session authentication/001-build-login-form
cargo run -- skill init
cargo run -- next
cargo run -- validate
```

After installing the binary, replace `cargo run --` with `ait`.

## File Format

Epics live in `issues/<epic>/EPIC.md`.

```md
---
id: authentication
title: Authentication
status: active
---

# Authentication
```

Issues live in `issues/<epic>/<number>-<slug>.md`.

```md
---
id: authentication/001-build-login-form
epic: authentication
number: 1
title: Build login form
status: todo
depends_on: []
---

# Build login form
```

Dependencies are issue IDs, for example `authentication/001-build-login-form`.

## Codex Skill

Install a repo-local Codex skill that teaches agents to use `ait`:

```sh
cargo run -- skill init
```

By default this writes `.codex/skills/ai-issue-tracker/SKILL.md` and
`.codex/skills/ai-issue-tracker/agents/openai.yaml`.

Use `--force` to replace an existing generated skill, or `--path <skills-dir>`
to install into another skills directory.
