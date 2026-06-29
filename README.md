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

## Install

From this repository:

```sh
cargo install --path .
```

Then run the CLI as `ait`:

```sh
ait validate
```

## Commands

```sh
cargo run -- epic create "Authentication" --summary "Login, signup, recovery, and sessions."
cargo run -- issue create authentication "Build login form" --summary "Create the login UI and validation." --acceptance "User can enter email and password. Invalid input shows validation errors."
cargo run -- issue list
cargo run -- issue status authentication/001-build-login-form in_progress
cargo run -- issue depend authentication/002-wire-session authentication/001-build-login-form
cargo run -- skill init
cargo run -- next
cargo run -- validate
```

When installed, replace `cargo run --` with `ait`.

For scripted imports or Markdown bullet text, flags also accept attached values:

```sh
ait issue create authentication "Build login form" --summary="Create the login UI." --acceptance="- Email validation works.
- Password validation works."
```

## File Format

Epics live in `issues/<epic>/EPIC.md`.

```md
---
id: authentication
title: Authentication
status: active
---

# Authentication

## Summary

Login, signup, recovery, and sessions.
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

## Summary

Create the login UI and validation.

## Acceptance Criteria

- User can enter email and password.
- Invalid input shows validation errors.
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
