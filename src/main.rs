use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::error::Error;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const ISSUES_DIR: &str = "issues";
const EPIC_FILE: &str = "EPIC.md";
const DEFAULT_SKILLS_DIR: &str = ".codex/skills";
const AIT_SKILL_NAME: &str = "ai-issue-tracker";
const ISSUE_STATUSES: &[&str] = &[
    "todo",
    "ready",
    "in_progress",
    "blocked",
    "review",
    "done",
    "wont_do",
];
const EPIC_STATUSES: &[&str] = &["planned", "active", "done", "archived"];
const CLOSED_STATUSES: &[&str] = &["done", "wont_do"];

type AitResult<T> = Result<T, AitError>;

fn main() {
    if let Err(err) = run(
        env::args().skip(1).collect(),
        env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    ) {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run(args: Vec<String>, root: PathBuf) -> AitResult<()> {
    let Some(command) = args.first().map(String::as_str) else {
        print_help();
        return Ok(());
    };

    match command {
        "help" | "-h" | "--help" => {
            print_help();
            Ok(())
        }
        "epic" => run_epic(&args[1..], &root),
        "issue" => run_issue(&args[1..], &root),
        "skill" => run_skill(&args[1..], &root),
        "next" => cmd_next(&root),
        "validate" => cmd_validate(&root),
        "graph" => cmd_graph(&root),
        other => Err(AitError::Message(format!("unknown command '{other}'"))),
    }
}

fn run_skill(args: &[String], root: &Path) -> AitResult<()> {
    match args.first().map(String::as_str) {
        Some("init") => {
            let options = parse_skill_init_options(&args[1..], root)?;
            cmd_skill_init(&options)
        }
        _ => Err(AitError::Message(
            "usage: ait skill init [--path <skills-dir>] [--force]".to_string(),
        )),
    }
}

fn run_epic(args: &[String], root: &Path) -> AitResult<()> {
    match args.first().map(String::as_str) {
        Some("create") => {
            let create_args = parse_epic_create_tail(&args[1..])?;
            cmd_epic_create(root, &create_args)
        }
        Some("list") => cmd_epic_list(root),
        Some("show") => {
            let id = require_arg(args, 1, "epic show <epic>")?;
            cmd_epic_show(root, id)
        }
        _ => Err(AitError::Message(
            "usage: ait epic <create|list|show>".to_string(),
        )),
    }
}

fn run_issue(args: &[String], root: &Path) -> AitResult<()> {
    match args.first().map(String::as_str) {
        Some("create") => {
            let epic = require_arg(
                args,
                1,
                "issue create <epic> <title> --summary <text> --acceptance <text> [--depends <issue-id> ...]",
            )?;
            let create_args = parse_issue_create_tail(&args[2..])?;
            cmd_issue_create(root, epic, &create_args)
        }
        Some("list") => {
            let epic = optional_flag_value(args, "--epic")?;
            cmd_issue_list(root, epic.as_deref())
        }
        Some("show") => {
            let id = require_arg(args, 1, "issue show <issue-id>")?;
            cmd_issue_show(root, id)
        }
        Some("status") => {
            let id = require_arg(args, 1, "issue status <issue-id> <status>")?;
            let status = require_arg(args, 2, "issue status <issue-id> <status>")?;
            cmd_issue_status(root, id, status)
        }
        Some("depend") => {
            let id = require_arg(args, 1, "issue depend <issue-id> <dependency-id>")?;
            let dependency = require_arg(args, 2, "issue depend <issue-id> <dependency-id>")?;
            cmd_issue_depend(root, id, dependency)
        }
        _ => Err(AitError::Message(
            "usage: ait issue <create|list|show|status|depend>".to_string(),
        )),
    }
}

fn cmd_epic_create(root: &Path, args: &EpicCreateArgs) -> AitResult<()> {
    let id = slugify(&args.title)?;
    let dir = root.join(ISSUES_DIR).join(&id);
    let path = dir.join(EPIC_FILE);
    if path.exists() {
        return Err(AitError::Message(format!("epic '{id}' already exists")));
    }

    fs::create_dir_all(&dir)?;
    let body = format!(
        "---\nid: {id}\ntitle: {}\nstatus: active\n---\n\n# {}\n\n## Summary\n\n{}\n\n## Goals\n\n- \n",
        clean_scalar(&args.title),
        args.title,
        args.summary
    );
    fs::write(&path, body)?;
    println!("created epic {id}");
    Ok(())
}

fn cmd_epic_list(root: &Path) -> AitResult<()> {
    let store = Store::load(root)?;
    if store.epics.is_empty() {
        println!("no epics");
        return Ok(());
    }

    println!("{:<24} {:<10} title", "epic", "status");
    for epic in store.epics.values() {
        println!("{:<24} {:<10} {}", epic.id, epic.status, epic.title);
    }
    Ok(())
}

fn cmd_epic_show(root: &Path, id: &str) -> AitResult<()> {
    let path = root.join(ISSUES_DIR).join(id).join(EPIC_FILE);
    if !path.exists() {
        return Err(AitError::Message(format!("epic '{id}' not found")));
    }
    print!("{}", fs::read_to_string(path)?);
    Ok(())
}

fn cmd_issue_create(root: &Path, epic_id: &str, args: &IssueCreateArgs) -> AitResult<()> {
    let store = Store::load(root)?;
    if !store.epics.contains_key(epic_id) {
        return Err(AitError::Message(format!("epic '{epic_id}' not found")));
    }

    let slug = slugify(&args.title)?;
    let next_number = store
        .issues
        .values()
        .filter(|issue| issue.epic == epic_id)
        .map(|issue| issue.number)
        .max()
        .unwrap_or(0)
        + 1;
    let filename = format!("{next_number:03}-{slug}.md");
    let id = format!("{epic_id}/{next_number:03}-{slug}");
    let path = root.join(ISSUES_DIR).join(epic_id).join(filename);
    if path.exists() {
        return Err(AitError::Message(format!("issue '{id}' already exists")));
    }
    for dependency in &args.depends_on {
        if dependency == &id {
            return Err(AitError::Message(
                "an issue cannot depend on itself".to_string(),
            ));
        }
        if !store.issues.contains_key(dependency) {
            return Err(AitError::Message(format!(
                "dependency '{dependency}' not found"
            )));
        }
    }

    let frontmatter = issue_frontmatter(
        &id,
        epic_id,
        next_number,
        &args.title,
        "todo",
        &args.depends_on,
    );
    let body = format!(
        "{frontmatter}\n# {}\n\n## Summary\n\n{}\n\n## Acceptance Criteria\n\n{}\n\n## Notes\n\n",
        args.title,
        args.summary,
        format_acceptance_criteria(&args.acceptance)
    );
    fs::write(&path, body)?;
    println!("created issue {id}");
    Ok(())
}

fn cmd_issue_list(root: &Path, epic_filter: Option<&str>) -> AitResult<()> {
    let store = Store::load(root)?;
    let mut issues: Vec<&Issue> = store.issues.values().collect();
    issues.sort_by(|a, b| a.id.cmp(&b.id));
    issues.retain(|issue| epic_filter.map(|epic| issue.epic == epic).unwrap_or(true));

    if issues.is_empty() {
        println!("no issues");
        return Ok(());
    }

    println!("{:<40} {:<12} {:<4} title", "issue", "status", "deps");
    for issue in issues {
        println!(
            "{:<40} {:<12} {:<4} {}",
            issue.id,
            issue.status,
            issue.depends_on.len(),
            issue.title
        );
    }
    Ok(())
}

fn cmd_issue_show(root: &Path, id: &str) -> AitResult<()> {
    let store = Store::load(root)?;
    let issue = store
        .issues
        .get(id)
        .ok_or_else(|| AitError::Message(format!("issue '{id}' not found")))?;
    print!("{}", fs::read_to_string(&issue.path)?);
    Ok(())
}

fn cmd_issue_status(root: &Path, id: &str, status: &str) -> AitResult<()> {
    if !ISSUE_STATUSES.contains(&status) {
        return Err(AitError::Message(format!(
            "invalid issue status '{status}'. valid statuses: {}",
            ISSUE_STATUSES.join(", ")
        )));
    }

    let store = Store::load(root)?;
    let issue = store
        .issues
        .get(id)
        .ok_or_else(|| AitError::Message(format!("issue '{id}' not found")))?;
    update_frontmatter_field(&issue.path, "status", status)?;
    println!("updated {id} status to {status}");
    Ok(())
}

fn cmd_issue_depend(root: &Path, id: &str, dependency: &str) -> AitResult<()> {
    if id == dependency {
        return Err(AitError::Message(
            "an issue cannot depend on itself".to_string(),
        ));
    }

    let store = Store::load(root)?;
    let issue = store
        .issues
        .get(id)
        .ok_or_else(|| AitError::Message(format!("issue '{id}' not found")))?;
    if !store.issues.contains_key(dependency) {
        return Err(AitError::Message(format!(
            "dependency '{dependency}' not found"
        )));
    }

    let mut dependencies = issue.depends_on.clone();
    if !dependencies.iter().any(|dep| dep == dependency) {
        dependencies.push(dependency.to_string());
        update_frontmatter_list(&issue.path, "depends_on", &dependencies)?;
    }
    println!("added dependency {id} -> {dependency}");
    Ok(())
}

fn cmd_skill_init(options: &SkillInitOptions) -> AitResult<()> {
    let skill_dir = options.skills_dir.join(AIT_SKILL_NAME);
    let skill_file = skill_dir.join("SKILL.md");
    let agents_dir = skill_dir.join("agents");
    let openai_yaml = agents_dir.join("openai.yaml");

    fs::create_dir_all(&agents_dir)?;
    write_generated_file(&skill_file, skill_markdown(), options.force)?;
    write_generated_file(&openai_yaml, skill_openai_yaml(), options.force)?;

    println!("installed skill {}", skill_dir.display());
    Ok(())
}

fn cmd_next(root: &Path) -> AitResult<()> {
    let store = Store::load(root)?;
    let mut ready = Vec::new();
    for issue in store.issues.values() {
        if CLOSED_STATUSES.contains(&issue.status.as_str()) || issue.status == "blocked" {
            continue;
        }

        let dependencies_done = issue.depends_on.iter().all(|dep| {
            store
                .issues
                .get(dep)
                .map(|dependency| CLOSED_STATUSES.contains(&dependency.status.as_str()))
                .unwrap_or(false)
        });
        if dependencies_done {
            ready.push(issue);
        }
    }

    ready.sort_by(|a, b| a.id.cmp(&b.id));
    if ready.is_empty() {
        println!("no ready issues");
        return Ok(());
    }

    println!("{:<40} {:<12} title", "issue", "status");
    for issue in ready {
        println!("{:<40} {:<12} {}", issue.id, issue.status, issue.title);
    }
    Ok(())
}

fn cmd_validate(root: &Path) -> AitResult<()> {
    let store = Store::load(root)?;
    let diagnostics = validate_store(&store);
    if diagnostics.is_empty() {
        println!("ok");
        Ok(())
    } else {
        for diagnostic in &diagnostics {
            eprintln!("{}: {}", diagnostic.level, diagnostic.message);
        }
        Err(AitError::ValidationFailed(diagnostics.len()))
    }
}

fn cmd_graph(root: &Path) -> AitResult<()> {
    let store = Store::load(root)?;
    println!("graph TD");
    let mut issues: Vec<&Issue> = store.issues.values().collect();
    issues.sort_by(|a, b| a.id.cmp(&b.id));
    for issue in issues {
        println!("  {}[\"{}\"]", mermaid_node_id(&issue.id), issue.id);
        for dependency in &issue.depends_on {
            println!(
                "  {} --> {}",
                mermaid_node_id(dependency),
                mermaid_node_id(&issue.id)
            );
        }
    }
    Ok(())
}

fn issue_frontmatter(
    id: &str,
    epic_id: &str,
    number: u32,
    title: &str,
    status: &str,
    depends_on: &[String],
) -> String {
    let mut out = format!(
        "---\nid: {id}\nepic: {epic_id}\nnumber: {number}\ntitle: {}\nstatus: {status}\n",
        clean_scalar(title)
    );
    out.push_str(&format_list("depends_on", depends_on));
    out.push_str("---\n");
    out
}

fn format_list(key: &str, values: &[String]) -> String {
    if values.is_empty() {
        format!("{key}: []\n")
    } else {
        let mut out = format!("{key}:\n");
        for value in values {
            out.push_str(&format!("  - {}\n", clean_scalar(value)));
        }
        out
    }
}

#[derive(Debug)]
struct EpicCreateArgs {
    title: String,
    summary: String,
}

#[derive(Debug)]
struct IssueCreateArgs {
    title: String,
    summary: String,
    acceptance: String,
    depends_on: Vec<String>,
}

fn parse_epic_create_tail(args: &[String]) -> AitResult<EpicCreateArgs> {
    let mut title_parts = Vec::new();
    let mut summary = None;
    let mut index = 0;

    while index < args.len() {
        let token = args[index].as_str();
        if let Some(inline_value) = flag_value(token, "--summary", "-s") {
            let (value, next_index) =
                collect_flag_text(args, index + 1, "--summary", inline_value)?;
            summary = Some(value);
            index = next_index;
        } else if token.starts_with('-') {
            return Err(AitError::Message(format!(
                "unknown argument '{token}' for epic create"
            )));
        } else {
            title_parts.push(args[index].clone());
            index += 1;
        }
    }

    if title_parts.is_empty() {
        return Err(AitError::Message(
            "usage: ait epic create <title> --summary <text>".to_string(),
        ));
    }

    let Some(summary) = summary else {
        return Err(AitError::Message(
            "missing required --summary <text> for epic create".to_string(),
        ));
    };

    Ok(EpicCreateArgs {
        title: title_parts.join(" "),
        summary,
    })
}

fn parse_issue_create_tail(args: &[String]) -> AitResult<IssueCreateArgs> {
    let mut title_parts = Vec::new();
    let mut summary = None;
    let mut acceptance = None;
    let mut depends_on = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let token = args[index].as_str();
        if let Some(inline_value) = flag_value(token, "--summary", "-s") {
            let (value, next_index) =
                collect_flag_text(args, index + 1, "--summary", inline_value)?;
            summary = Some(value);
            index = next_index;
        } else if let Some(inline_value) = flag_value(token, "--acceptance", "-a") {
            let (value, next_index) =
                collect_flag_text(args, index + 1, "--acceptance", inline_value)?;
            acceptance = Some(value);
            index = next_index;
        } else if let Some(inline_value) = flag_value(token, "--depends", "-d") {
            let (values, next_index) =
                collect_flag_values(args, index + 1, "--depends", inline_value)?;
            for value in values {
                for dependency in value.split(',') {
                    let dependency = dependency.trim();
                    if !dependency.is_empty() {
                        depends_on.push(dependency.to_string());
                    }
                }
            }
            index = next_index;
        } else if token.starts_with('-') {
            return Err(AitError::Message(format!(
                "unknown argument '{token}' for issue create"
            )));
        } else {
            title_parts.push(args[index].clone());
            index += 1;
        }
    }

    if title_parts.is_empty() {
        return Err(AitError::Message(
            "usage: ait issue create <epic> <title> --summary <text> --acceptance <text> [--depends <issue-id> ...]".to_string(),
        ));
    }

    let Some(summary) = summary else {
        return Err(AitError::Message(
            "missing required --summary <text> for issue create".to_string(),
        ));
    };
    let Some(acceptance) = acceptance else {
        return Err(AitError::Message(
            "missing required --acceptance <text> for issue create".to_string(),
        ));
    };

    Ok(IssueCreateArgs {
        title: title_parts.join(" "),
        summary,
        acceptance,
        depends_on,
    })
}

fn flag_value(token: &str, long: &str, short: &str) -> Option<Option<String>> {
    if token == long || token == short {
        return Some(None);
    }

    token
        .strip_prefix(&format!("{long}="))
        .or_else(|| token.strip_prefix(&format!("{short}=")))
        .map(|value| Some(value.to_string()))
}

fn is_create_flag_token(token: &str) -> bool {
    matches!(
        token,
        "--summary" | "-s" | "--acceptance" | "-a" | "--depends" | "-d"
    ) || token.starts_with("--summary=")
        || token.starts_with("-s=")
        || token.starts_with("--acceptance=")
        || token.starts_with("-a=")
        || token.starts_with("--depends=")
        || token.starts_with("-d=")
}

fn collect_flag_text(
    args: &[String],
    start: usize,
    flag: &str,
    inline_value: Option<String>,
) -> AitResult<(String, usize)> {
    let (values, next_index) = collect_flag_values(args, start, flag, inline_value)?;
    Ok((values.join(" "), next_index))
}

fn collect_flag_values(
    args: &[String],
    start: usize,
    flag: &str,
    inline_value: Option<String>,
) -> AitResult<(Vec<String>, usize)> {
    let mut values = Vec::new();
    let mut index = start;

    if let Some(value) = inline_value {
        if value.is_empty() {
            return Err(AitError::Message(format!("{flag} requires a value")));
        }
        values.push(value);
    }

    if values.is_empty() && (start >= args.len() || is_create_flag_token(&args[start])) {
        return Err(AitError::Message(format!("{flag} requires a value")));
    }

    while index < args.len() && !is_create_flag_token(&args[index]) {
        values.push(args[index].clone());
        index += 1;
    }
    Ok((values, index))
}

fn format_acceptance_criteria(acceptance: &str) -> String {
    acceptance
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            if line.starts_with("- ") {
                line.to_string()
            } else {
                format!("- {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug)]
struct SkillInitOptions {
    skills_dir: PathBuf,
    force: bool,
}

fn parse_skill_init_options(args: &[String], root: &Path) -> AitResult<SkillInitOptions> {
    let mut skills_dir = root.join(DEFAULT_SKILLS_DIR);
    let mut force = false;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "--force" | "-f" => {
                force = true;
                index += 1;
            }
            "--path" => {
                index += 1;
                let Some(path) = args.get(index) else {
                    return Err(AitError::Message("--path requires a value".to_string()));
                };
                let path = PathBuf::from(path);
                skills_dir = if path.is_absolute() {
                    path
                } else {
                    root.join(path)
                };
                index += 1;
            }
            other => {
                return Err(AitError::Message(format!(
                    "unknown argument '{other}' for skill init"
                )));
            }
        }
    }

    Ok(SkillInitOptions { skills_dir, force })
}

fn write_generated_file(path: &Path, content: &str, force: bool) -> AitResult<()> {
    if path.exists() {
        let existing = fs::read_to_string(path)?;
        if existing == content {
            return Ok(());
        }
        if !force {
            return Err(AitError::Message(format!(
                "{} already exists and differs; rerun with --force to replace it",
                path.display()
            )));
        }
    }

    fs::write(path, content)?;
    Ok(())
}

fn optional_flag_value(args: &[String], flag: &str) -> AitResult<Option<String>> {
    let mut value = None;
    let mut index = 1;
    while index < args.len() {
        if args[index] == flag {
            index += 1;
            if index >= args.len() {
                return Err(AitError::Message(format!("{flag} requires a value")));
            }
            value = Some(args[index].clone());
        } else {
            return Err(AitError::Message(format!(
                "unknown argument '{}'",
                args[index]
            )));
        }
        index += 1;
    }
    Ok(value)
}

fn require_arg<'a>(args: &'a [String], index: usize, usage: &str) -> AitResult<&'a str> {
    args.get(index)
        .map(String::as_str)
        .ok_or_else(|| AitError::Message(format!("usage: ait {usage}")))
}

fn print_help() {
    println!(
        "ait - git-native issue tracker for AI agents\n\n\
Usage:\n  \
ait epic create <title> --summary <text>\n  \
ait epic list\n  \
ait epic show <epic>\n  \
ait issue create <epic> <title> --summary <text> --acceptance <text> [--depends <issue-id> ...]\n  \
ait issue list [--epic <epic>]\n  \
ait issue show <issue-id>\n  \
ait issue status <issue-id> <status>\n  \
ait issue depend <issue-id> <dependency-id>\n  \
ait skill init [--path <skills-dir>] [--force]\n  \
ait next\n  \
ait validate\n  \
ait graph\n\n\
Issue statuses: {}\n\
Epic statuses: {}",
        ISSUE_STATUSES.join(", "),
        EPIC_STATUSES.join(", ")
    );
}

fn skill_markdown() -> &'static str {
    r#"---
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
"#
}

fn skill_openai_yaml() -> &'static str {
    r#"display_name: AI Issue Tracker
short_description: Manage repo-local epics and issues with the ait CLI.
default_prompt: Use the ai-issue-tracker skill to plan, select, update, or validate work with ait.
"#
}

#[derive(Debug, Clone)]
struct Epic {
    id: String,
    title: String,
    status: String,
    path: PathBuf,
}

#[derive(Debug, Clone)]
struct Issue {
    id: String,
    epic: String,
    number: u32,
    title: String,
    status: String,
    depends_on: Vec<String>,
    path: PathBuf,
}

#[derive(Debug)]
struct Store {
    root: PathBuf,
    epics: BTreeMap<String, Epic>,
    issues: BTreeMap<String, Issue>,
    duplicate_issue_ids: BTreeMap<String, Vec<PathBuf>>,
}

impl Store {
    fn load(root: &Path) -> AitResult<Self> {
        let issues_root = root.join(ISSUES_DIR);
        let mut store = Store {
            root: root.to_path_buf(),
            epics: BTreeMap::new(),
            issues: BTreeMap::new(),
            duplicate_issue_ids: BTreeMap::new(),
        };

        if !issues_root.exists() {
            return Ok(store);
        }

        for entry in fs::read_dir(&issues_root)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let epic_dir = entry.path();
            let epic_slug = entry.file_name().to_string_lossy().to_string();
            let epic_path = epic_dir.join(EPIC_FILE);
            if epic_path.exists() {
                let fields = Frontmatter::read(&epic_path)?;
                let id = fields.scalar("id").unwrap_or(epic_slug.clone());
                let title = fields.scalar("title").unwrap_or_else(|| id.clone());
                let status = fields
                    .scalar("status")
                    .unwrap_or_else(|| "active".to_string());
                store.epics.insert(
                    id.clone(),
                    Epic {
                        id,
                        title,
                        status,
                        path: epic_path,
                    },
                );
            }

            for issue_entry in fs::read_dir(&epic_dir)? {
                let issue_entry = issue_entry?;
                let path = issue_entry.path();
                if !is_issue_file(&path) {
                    continue;
                }
                let fields = Frontmatter::read(&path)?;
                let file_stem = path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or_default()
                    .to_string();
                let id = fields
                    .scalar("id")
                    .unwrap_or_else(|| format!("{epic_slug}/{file_stem}"));
                let epic = fields.scalar("epic").unwrap_or(epic_slug.clone());
                let number = fields
                    .scalar("number")
                    .and_then(|number| number.parse::<u32>().ok())
                    .or_else(|| parse_issue_number(&file_stem))
                    .unwrap_or(0);
                let title = fields.scalar("title").unwrap_or_else(|| file_stem.clone());
                let status = fields
                    .scalar("status")
                    .unwrap_or_else(|| "todo".to_string());
                let depends_on = fields.list("depends_on");
                let issue = Issue {
                    id: id.clone(),
                    epic,
                    number,
                    title,
                    status,
                    depends_on,
                    path: path.clone(),
                };
                if let Some(existing_issue) = store.issues.get(&id) {
                    store
                        .duplicate_issue_ids
                        .entry(id)
                        .or_insert_with(|| vec![existing_issue.path.clone()])
                        .push(path);
                } else {
                    store.issues.insert(id, issue);
                }
            }
        }

        Ok(store)
    }
}

#[derive(Debug)]
struct Frontmatter {
    fields: HashMap<String, FieldValue>,
}

#[derive(Debug)]
enum FieldValue {
    Scalar(String),
    List(Vec<String>),
}

impl Frontmatter {
    fn read(path: &Path) -> AitResult<Self> {
        let content = fs::read_to_string(path)?;
        Ok(Self::parse(&content))
    }

    fn parse(content: &str) -> Self {
        let mut fields = HashMap::new();
        let normalized = content.replace("\r\n", "\n");
        if !normalized.starts_with("---\n") {
            return Frontmatter { fields };
        }

        let mut current_list_key: Option<String> = None;
        for line in normalized.lines().skip(1) {
            if line == "---" {
                break;
            }
            if let Some(key) = current_list_key.clone() {
                if let Some(value) = line.trim_start().strip_prefix("- ") {
                    if let Some(FieldValue::List(items)) = fields.get_mut(&key) {
                        items.push(clean_parsed_value(value));
                    }
                    continue;
                }
                current_list_key = None;
            }

            let Some((raw_key, raw_value)) = line.split_once(':') else {
                continue;
            };
            let key = raw_key.trim().to_string();
            let value = raw_value.trim();
            if value.is_empty() {
                fields.insert(key.clone(), FieldValue::List(Vec::new()));
                current_list_key = Some(key);
            } else if value == "[]" {
                fields.insert(key, FieldValue::List(Vec::new()));
            } else {
                fields.insert(key, FieldValue::Scalar(clean_parsed_value(value)));
            }
        }

        Frontmatter { fields }
    }

    fn scalar(&self, key: &str) -> Option<String> {
        match self.fields.get(key) {
            Some(FieldValue::Scalar(value)) => Some(value.clone()),
            _ => None,
        }
    }

    fn list(&self, key: &str) -> Vec<String> {
        match self.fields.get(key) {
            Some(FieldValue::List(values)) => values.clone(),
            Some(FieldValue::Scalar(value)) if value == "[]" => Vec::new(),
            Some(FieldValue::Scalar(value)) => vec![value.clone()],
            None => Vec::new(),
        }
    }
}

fn update_frontmatter_field(path: &Path, key: &str, value: &str) -> AitResult<()> {
    let content = fs::read_to_string(path)?;
    let (frontmatter, body) = split_frontmatter(&content)?;
    let mut lines = Vec::new();
    let mut replaced = false;
    for line in frontmatter.lines() {
        if line.starts_with(&format!("{key}:")) {
            lines.push(format!("{key}: {}", clean_scalar(value)));
            replaced = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !replaced {
        lines.push(format!("{key}: {}", clean_scalar(value)));
    }
    fs::write(path, format!("---\n{}\n---{}", lines.join("\n"), body))?;
    Ok(())
}

fn update_frontmatter_list(path: &Path, key: &str, values: &[String]) -> AitResult<()> {
    let content = fs::read_to_string(path)?;
    let (frontmatter, body) = split_frontmatter(&content)?;
    let mut lines = Vec::new();
    let mut index = 0;
    let source: Vec<&str> = frontmatter.lines().collect();
    let mut replaced = false;

    while index < source.len() {
        let line = source[index];
        if line.starts_with(&format!("{key}:")) {
            lines.push(format_list(key, values).trim_end().to_string());
            replaced = true;
            index += 1;
            while index < source.len() && source[index].trim_start().starts_with("- ") {
                index += 1;
            }
            continue;
        }
        lines.push(line.to_string());
        index += 1;
    }

    if !replaced {
        lines.push(format_list(key, values).trim_end().to_string());
    }

    fs::write(path, format!("---\n{}\n---{}", lines.join("\n"), body))?;
    Ok(())
}

fn split_frontmatter(content: &str) -> AitResult<(String, String)> {
    let normalized = content.replace("\r\n", "\n");
    if !normalized.starts_with("---\n") {
        return Err(AitError::Message("file has no frontmatter".to_string()));
    }
    let rest = &normalized[4..];
    let Some(end) = rest.find("\n---") else {
        return Err(AitError::Message("frontmatter is not closed".to_string()));
    };
    let frontmatter = rest[..end].to_string();
    let body_start = end + "\n---".len();
    let body = rest[body_start..].to_string();
    Ok((frontmatter, body))
}

fn validate_store(store: &Store) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();

    for (id, paths) in &store.duplicate_issue_ids {
        diagnostics.push(Diagnostic::error(format!(
            "duplicate issue id '{id}' in {}",
            paths
                .iter()
                .map(|path| display_path(&store.root, path))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }

    for epic in store.epics.values() {
        let folder_name = epic
            .path
            .parent()
            .and_then(Path::file_name)
            .and_then(OsStr::to_str)
            .unwrap_or_default();
        if epic.id != folder_name {
            diagnostics.push(Diagnostic::error(format!(
                "epic id '{}' does not match folder '{}'",
                epic.id, folder_name
            )));
        }
        if !EPIC_STATUSES.contains(&epic.status.as_str()) {
            diagnostics.push(Diagnostic::error(format!(
                "epic '{}' has invalid status '{}'",
                epic.id, epic.status
            )));
        }
    }

    for issue in store.issues.values() {
        if !store.epics.contains_key(&issue.epic) {
            diagnostics.push(Diagnostic::error(format!(
                "issue '{}' references missing epic '{}'",
                issue.id, issue.epic
            )));
        }

        if !ISSUE_STATUSES.contains(&issue.status.as_str()) {
            diagnostics.push(Diagnostic::error(format!(
                "issue '{}' has invalid status '{}'",
                issue.id, issue.status
            )));
        }

        let file_stem = issue
            .path
            .file_stem()
            .and_then(OsStr::to_str)
            .unwrap_or_default();
        let expected_id = format!("{}/{}", issue.epic, file_stem);
        if issue.id != expected_id {
            diagnostics.push(Diagnostic::error(format!(
                "issue '{}' id does not match path-derived id '{}'",
                issue.id, expected_id
            )));
        }

        let expected_number = parse_issue_number(file_stem).unwrap_or(0);
        if issue.number != expected_number {
            diagnostics.push(Diagnostic::error(format!(
                "issue '{}' number {} does not match filename number {}",
                issue.id, issue.number, expected_number
            )));
        }

        let parent_epic = issue
            .path
            .parent()
            .and_then(Path::file_name)
            .and_then(OsStr::to_str)
            .unwrap_or_default();
        if issue.epic != parent_epic {
            diagnostics.push(Diagnostic::error(format!(
                "issue '{}' epic '{}' does not match folder '{}'",
                issue.id, issue.epic, parent_epic
            )));
        }

        let mut seen_deps = HashSet::new();
        for dependency in &issue.depends_on {
            if dependency == &issue.id {
                diagnostics.push(Diagnostic::error(format!(
                    "issue '{}' depends on itself",
                    issue.id
                )));
            }
            if !seen_deps.insert(dependency) {
                diagnostics.push(Diagnostic::error(format!(
                    "issue '{}' repeats dependency '{}'",
                    issue.id, dependency
                )));
            }
            if !store.issues.contains_key(dependency) {
                diagnostics.push(Diagnostic::error(format!(
                    "issue '{}' depends on missing issue '{}'",
                    issue.id, dependency
                )));
            }
        }
    }

    diagnostics.extend(find_cycles(store));
    diagnostics
}

fn find_cycles(store: &Store) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut visited = BTreeSet::new();
    let mut visiting = BTreeSet::new();
    let mut stack = Vec::new();

    for id in store.issues.keys() {
        visit_for_cycles(
            id,
            store,
            &mut visited,
            &mut visiting,
            &mut stack,
            &mut diagnostics,
        );
    }
    diagnostics
}

fn visit_for_cycles(
    id: &str,
    store: &Store,
    visited: &mut BTreeSet<String>,
    visiting: &mut BTreeSet<String>,
    stack: &mut Vec<String>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if visited.contains(id) {
        return;
    }
    if visiting.contains(id) {
        if let Some(position) = stack.iter().position(|entry| entry == id) {
            let mut cycle = stack[position..].to_vec();
            cycle.push(id.to_string());
            diagnostics.push(Diagnostic::error(format!(
                "dependency cycle detected: {}",
                cycle.join(" -> ")
            )));
        }
        return;
    }

    let Some(issue) = store.issues.get(id) else {
        return;
    };
    visiting.insert(id.to_string());
    stack.push(id.to_string());
    for dependency in &issue.depends_on {
        visit_for_cycles(dependency, store, visited, visiting, stack, diagnostics);
    }
    stack.pop();
    visiting.remove(id);
    visited.insert(id.to_string());
}

fn is_issue_file(path: &Path) -> bool {
    path.extension() == Some(OsStr::new("md")) && path.file_name() != Some(OsStr::new(EPIC_FILE))
}

fn parse_issue_number(file_stem: &str) -> Option<u32> {
    file_stem
        .split_once('-')
        .and_then(|(number, _)| number.parse::<u32>().ok())
}

fn slugify(input: &str) -> AitResult<String> {
    let mut slug = String::new();
    let mut previous_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            previous_dash = false;
        } else if !previous_dash {
            slug.push('-');
            previous_dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        Err(AitError::Message(format!(
            "could not create slug from '{input}'"
        )))
    } else {
        Ok(slug)
    }
}

fn clean_scalar(value: &str) -> String {
    value.replace('\n', " ").trim().to_string()
}

fn clean_parsed_value(value: &str) -> String {
    value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string()
}

fn display_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn mermaid_node_id(id: &str) -> String {
    let mut out = String::from("n_");
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out
}

#[derive(Debug)]
struct Diagnostic {
    level: DiagnosticLevel,
    message: String,
}

impl Diagnostic {
    fn error(message: String) -> Self {
        Self {
            level: DiagnosticLevel::Error,
            message,
        }
    }
}

#[derive(Debug)]
enum DiagnosticLevel {
    Error,
}

impl fmt::Display for DiagnosticLevel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiagnosticLevel::Error => write!(formatter, "error"),
        }
    }
}

#[derive(Debug)]
enum AitError {
    Io(io::Error),
    Message(String),
    ValidationFailed(usize),
}

impl fmt::Display for AitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AitError::Io(err) => write!(formatter, "{err}"),
            AitError::Message(message) => write!(formatter, "{message}"),
            AitError::ValidationFailed(count) => {
                write!(formatter, "validation failed with {count} error(s)")
            }
        }
    }
}

impl Error for AitError {}

impl From<io::Error> for AitError {
    fn from(value: io::Error) -> Self {
        AitError::Io(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn slugify_normalizes_titles() {
        assert_eq!(slugify("Login Form!").unwrap(), "login-form");
        assert_eq!(slugify("  API: Session v2  ").unwrap(), "api-session-v2");
    }

    #[test]
    fn creates_epic_and_issue() {
        let root = temp_root("creates_epic_and_issue");
        create_epic(&root, "Authentication");
        create_issue(
            &root,
            "authentication",
            "Login Form",
            "Build the form.",
            "Form works.",
        );

        let issue_path = root.join("issues/authentication/001-login-form.md");
        let issue = fs::read_to_string(issue_path).unwrap();
        assert!(issue.contains("id: authentication/001-login-form"));
        assert!(issue.contains("status: todo"));
        assert!(issue.contains("Build the form."));
        assert!(issue.contains("- Form works."));
        assert!(validate_store(&Store::load(&root).unwrap()).is_empty());

        remove_temp_root(root);
    }

    #[test]
    fn create_requires_epic_summary_and_issue_details() {
        let root = temp_root("create_requires_epic_summary_and_issue_details");
        let epic_err = run(
            vec!["epic".into(), "create".into(), "Authentication".into()],
            root.clone(),
        )
        .unwrap_err();
        assert!(epic_err.to_string().contains("missing required --summary"));

        create_epic(&root, "Authentication");

        let summary_err = run(
            vec![
                "issue".into(),
                "create".into(),
                "authentication".into(),
                "Login".into(),
            ],
            root.clone(),
        )
        .unwrap_err();
        assert!(summary_err
            .to_string()
            .contains("missing required --summary"));

        let acceptance_err = run(
            vec![
                "issue".into(),
                "create".into(),
                "authentication".into(),
                "Login".into(),
                "--summary".into(),
                "Build".into(),
                "login".into(),
            ],
            root.clone(),
        )
        .unwrap_err();
        assert!(acceptance_err
            .to_string()
            .contains("missing required --acceptance"));

        remove_temp_root(root);
    }

    #[test]
    fn create_accepts_inline_flags_and_markdown_bullet_values() {
        let root = temp_root("create_accepts_inline_flags_and_markdown_bullet_values");
        run(
            vec![
                "epic".into(),
                "create".into(),
                "Migration".into(),
                "--summary=Move".into(),
                "old".into(),
                "issues".into(),
                "into".into(),
                "ait.".into(),
            ],
            root.clone(),
        )
        .unwrap();
        run(
            vec![
                "issue".into(),
                "create".into(),
                "migration".into(),
                "Import old issues".into(),
                "--summary=Convert".into(),
                "legacy".into(),
                "Markdown".into(),
                "issues.".into(),
                "--acceptance=- Existing bullet survives\n- Second bullet survives".into(),
            ],
            root.clone(),
        )
        .unwrap();
        run(
            vec![
                "issue".into(),
                "create".into(),
                "migration".into(),
                "Validate imported issues".into(),
                "--summary".into(),
                "- Summary can begin with a Markdown bullet".into(),
                "--acceptance".into(),
                "- Acceptance can begin with a Markdown bullet".into(),
                "--depends=migration/001-import-old-issues".into(),
            ],
            root.clone(),
        )
        .unwrap();

        let first =
            fs::read_to_string(root.join("issues/migration/001-import-old-issues.md")).unwrap();
        assert!(first.contains("- Existing bullet survives"));
        assert!(first.contains("- Second bullet survives"));

        let store = Store::load(&root).unwrap();
        let second = store
            .issues
            .get("migration/002-validate-imported-issues")
            .unwrap();
        assert_eq!(second.depends_on, vec!["migration/001-import-old-issues"]);
        assert!(validate_store(&store).is_empty());

        remove_temp_root(root);
    }

    #[test]
    fn create_rejects_missing_dependency() {
        let root = temp_root("create_rejects_missing_dependency");
        create_epic(&root, "Core");
        let err = run(
            vec![
                "issue".into(),
                "create".into(),
                "core".into(),
                "Second".into(),
                "--summary".into(),
                "Do".into(),
                "second".into(),
                "--acceptance".into(),
                "Second".into(),
                "works".into(),
                "--depends".into(),
                "core/999-missing".into(),
            ],
            root.clone(),
        )
        .unwrap_err();

        assert!(err
            .to_string()
            .contains("dependency 'core/999-missing' not found"));

        remove_temp_root(root);
    }

    #[test]
    fn next_excludes_open_dependency() {
        let root = temp_root("next_excludes_open_dependency");
        create_epic(&root, "Core");
        create_issue(&root, "core", "First", "Do first.", "First works.");
        run(
            vec![
                "issue".into(),
                "create".into(),
                "core".into(),
                "Second".into(),
                "--summary".into(),
                "Do".into(),
                "second.".into(),
                "--acceptance".into(),
                "Second".into(),
                "works.".into(),
                "--depends".into(),
                "core/001-first".into(),
            ],
            root.clone(),
        )
        .unwrap();

        let store = Store::load(&root).unwrap();
        let second = store.issues.get("core/002-second").unwrap();
        assert_eq!(second.depends_on, vec!["core/001-first"]);

        remove_temp_root(root);
    }

    #[test]
    fn skill_init_installs_repo_local_skill() {
        let root = temp_root("skill_init_installs_repo_local_skill");
        run(vec!["skill".into(), "init".into()], root.clone()).unwrap();
        run(vec!["skill".into(), "init".into()], root.clone()).unwrap();

        let skill_path = root.join(".codex/skills/ai-issue-tracker/SKILL.md");
        let metadata_path = root.join(".codex/skills/ai-issue-tracker/agents/openai.yaml");
        let skill = fs::read_to_string(skill_path).unwrap();
        let metadata = fs::read_to_string(metadata_path).unwrap();

        assert!(skill.contains("name: ai-issue-tracker"));
        assert!(skill.contains("Run `ait validate`"));
        assert!(metadata.contains("display_name: AI Issue Tracker"));

        remove_temp_root(root);
    }

    #[test]
    fn skill_init_refuses_to_overwrite_changes_without_force() {
        let root = temp_root("skill_init_refuses_to_overwrite_changes_without_force");
        run(vec!["skill".into(), "init".into()], root.clone()).unwrap();
        let skill_path = root.join(".codex/skills/ai-issue-tracker/SKILL.md");
        fs::write(&skill_path, "local edit\n").unwrap();

        let err = run(vec!["skill".into(), "init".into()], root.clone()).unwrap_err();
        assert!(err.to_string().contains("rerun with --force"));

        run(
            vec!["skill".into(), "init".into(), "--force".into()],
            root.clone(),
        )
        .unwrap();
        assert_eq!(fs::read_to_string(skill_path).unwrap(), skill_markdown());

        remove_temp_root(root);
    }

    fn temp_root(name: &str) -> PathBuf {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = env::temp_dir().join(format!("ait-test-{name}-{}-{now}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn remove_temp_root(root: PathBuf) {
        fs::remove_dir_all(root).unwrap();
    }

    fn create_epic(root: &Path, title: &str) {
        run(
            vec![
                "epic".into(),
                "create".into(),
                title.into(),
                "--summary".into(),
                format!("Summary for {title}."),
            ],
            root.to_path_buf(),
        )
        .unwrap();
    }

    fn create_issue(root: &Path, epic: &str, title: &str, summary: &str, acceptance: &str) {
        run(
            vec![
                "issue".into(),
                "create".into(),
                epic.into(),
                title.into(),
                "--summary".into(),
                summary.into(),
                "--acceptance".into(),
                acceptance.into(),
            ],
            root.to_path_buf(),
        )
        .unwrap();
    }
}
