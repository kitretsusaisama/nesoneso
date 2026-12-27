//! The command catalogue: one row per command, the single authority for
//! `implementation_status`, synopsis, flags and exit codes.
//!
//! Three consumers read this table:
//!
//! * `src/main.rs` stamps the status onto every emitted document, so a command
//!   cannot quietly claim to be implemented by returning a document;
//! * `tests/cli_tests.rs` asserts the table covers every clap subcommand and that
//!   every status is drawn from the documented vocabulary;
//! * `CLI-REFERENCE.md` is generated from it and a test asserts the checked-in
//!   file still matches, so the documented statuses cannot drift from the code.
//!
//! Keeping the status here rather than in each handler is deliberate. The
//! previous code had no status at all and 28 commands emitted hardcoded JSON
//! indistinguishable from a measurement; a reader had no way to tell.

use crate::status::ImplementationStatus;

/// One command row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    /// The exact invocation spelling, including colons and spaces.
    pub name: &'static str,
    /// One line: what it is for.
    pub summary: &'static str,
    /// Synopsis with placeholders.
    pub synopsis: &'static str,
    /// Flags this command accepts beyond the global ones, comma-separated.
    pub flags: &'static str,
    /// What it really does today.
    pub status: ImplementationStatus,
}

impl CommandSpec {
    /// The exit code this command returns on success, derived from its status.
    ///
    /// A `STATIC_DEMO` or `NOT_IMPLEMENTED` command does not return `0`: its
    /// output is not an answer, and a script must not treat it as one.
    pub fn success_exit(&self) -> u8 {
        match self.status {
            ImplementationStatus::NotImplemented | ImplementationStatus::StaticDemo => {
                crate::exit::NOT_IMPLEMENTED_OR_NOT_FOUND
            }
            _ => crate::exit::OK,
        }
    }

    /// Every exit code this command can actually return, sorted.
    ///
    /// `2` (usage) is always possible because clap rejects a bad flag before the
    /// handler runs. The remaining codes follow the handler's diagnostics: a
    /// command that refuses unsafe destinations can exit `4`, one that reads or
    /// verifies files can exit `3`/`6`, and most runtime commands exit `5` when a
    /// prerequisite (config, database, manifest) is absent.
    pub fn possible_exits(&self) -> Vec<u8> {
        let mut codes = vec![self.success_exit(), crate::exit::USAGE];
        match self.name {
            "dev" | "extension:list" => {}
            "about" | "doctor" => codes.push(crate::exit::DEPENDENCY_MISSING),
            "explain" | "release:inspect" => {
                codes.push(crate::exit::NOT_IMPLEMENTED_OR_NOT_FOUND)
            }
            "config:show" | "check" => codes.extend([
                crate::exit::NOT_IMPLEMENTED_OR_NOT_FOUND,
                crate::exit::DEPENDENCY_MISSING,
            ]),
            "release verify" => codes.extend([
                crate::exit::NOT_IMPLEMENTED_OR_NOT_FOUND,
                crate::exit::VERIFICATION_FAILED,
            ]),
            "extension:inspect" | "extension:permissions" => codes.extend([
                crate::exit::NOT_IMPLEMENTED_OR_NOT_FOUND,
                crate::exit::REFUSED,
            ]),
            "new" => codes.extend([crate::exit::REFUSED, crate::exit::DEPENDENCY_MISSING]),
            name if name.starts_with("make:") => {
                codes.extend([crate::exit::REFUSED, crate::exit::DEPENDENCY_MISSING])
            }
            _ => codes.extend([
                crate::exit::NOT_IMPLEMENTED_OR_NOT_FOUND,
                crate::exit::DEPENDENCY_MISSING,
            ]),
        }
        codes.sort_unstable();
        codes.dedup();
        codes
    }
}

/// Global flags every command accepts. Documented once, in the reference.
pub const GLOBAL_FLAGS: &[(&str, &str)] = &[
    ("--json", "Emit machine-readable JSON (the default)"),
    ("--no-interaction", "Never prompt; fail instead of asking"),
    ("--dry-run", "Plan only; write zero bytes"),
    ("--help", "Print help and exit 0"),
    ("--version", "Print the CLI version and exit 0"),
];

/// The documented exit codes.
pub const EXIT_CODES: &[(u8, &str, &str)] = &[
    (0, "OK", "The command completed and measured what it reported."),
    (2, "USAGE", "Bad command line: unknown command, missing argument, bad flag."),
    (
        3,
        "NOT_IMPLEMENTED_OR_NOT_FOUND",
        "Recognised command with no behaviour behind it, or the named thing does not exist.",
    ),
    (
        4,
        "REFUSED",
        "Refused to act: unsafe name, destination escaping the parent, or a non-empty destination without --force.",
    ),
    (
        5,
        "DEPENDENCY_MISSING",
        "A prerequisite is absent or malformed: toolchain, wasm target, application.toml, EGHIL_DATABASE_URL, EGHIL_SECRET_APP_KEY.",
    ),
    (
        6,
        "VERIFICATION_FAILED",
        "Verification ran and failed: signature, digest, or trust root.",
    ),
];

/// Every command, in the order the help groups them.
///
/// "Measured" means the command reads something real from disk or from the
/// toolchain and reports it. "Static demo" means the body is a fixed example.
pub const COMMANDS: &[CommandSpec] = &[
    // ---- project creation -------------------------------------------------
    CommandSpec {
        name: "new",
        summary: "Create a new EGHIL application from a starter profile.",
        synopsis: "eghil new <name> [--profile <p>] [--starter <s@channel>] [--standalone] [--deps-root <dir>] [--force] [--dry-run]",
        flags: "--profile, --starter, --standalone, --deps-root, --force, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    // ---- code generation (real: each writes a file) ------------------------
    CommandSpec {
        name: "make:controller",
        summary: "Generate a controller.",
        synopsis: "eghil make:controller <Name> [--resource] [--dry-run]",
        flags: "--resource, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:model",
        summary: "Generate a model and optional migration.",
        synopsis: "eghil make:model <Name> [--migration|-m] [--dry-run]",
        flags: "--migration, -m, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:module",
        summary: "Generate a module crate tree.",
        synopsis: "eghil make:module <Name> [--dry-run]",
        flags: "--dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:migration",
        summary: "Generate a SQL migration pair.",
        synopsis: "eghil make:migration <name> [--dry-run]",
        flags: "--dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:job",
        summary: "Generate a queue job.",
        synopsis: "eghil make:job <Name> [--dry-run]",
        flags: "--dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:event",
        summary: "Generate a domain event.",
        synopsis: "eghil make:event <Name> [--dry-run]",
        flags: "--dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:policy",
        summary: "Generate an authorization policy.",
        synopsis: "eghil make:policy <Name> [--model <M>] [--resource <r>] [--dry-run]",
        flags: "--model, --resource, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:form",
        summary: "Generate a form.",
        synopsis: "eghil make:form <Name> [--model <M>] [--api] [--dry-run]",
        flags: "--model, --api, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:test",
        summary: "Generate a test in the unit/integration/e2e suite.",
        synopsis: "eghil make:test <Name> [--type unit|integration|e2e] [--dry-run]",
        flags: "--type, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:contract",
        summary: "Generate a synchronised Rust + TypeScript contract.",
        synopsis: "eghil make:contract <Name> [--dry-run]",
        flags: "--dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:agent",
        summary: "Generate an autonomous agent.",
        synopsis: "eghil make:agent <Name> [--model <M>] [--force] [--dry-run]",
        flags: "--model, --force, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:tool",
        summary: "Generate an agent tool.",
        synopsis:
            "eghil make:tool <Name> [--operation <o>] [--capability <c>] [--force] [--dry-run]",
        flags: "--operation, --capability, --force, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:mcp",
        summary: "Generate an MCP server manifest.",
        synopsis: "eghil make:mcp <Name> [--force] [--dry-run]",
        flags: "--force, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:middleware",
        summary: "Generate an HTTP middleware.",
        synopsis: "eghil make:middleware <Name> [--dry-run]",
        flags: "--dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "make:seeder",
        summary: "Generate a database seeder.",
        synopsis: "eghil make:seeder <Name> [--dry-run]",
        flags: "--dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    // ---- measurement commands (read real files) ---------------------------
    CommandSpec {
        name: "check",
        summary: "Validate application.toml and resolve its capability graph.",
        synopsis: "eghil check",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "doctor",
        summary: "Check the toolchain, wasm target, application.toml and env shape.",
        synopsis: "eghil doctor",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "explain",
        summary: "Look up an ADR or gate by id across every ADR directory.",
        synopsis: "eghil explain <id>",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "config:show",
        summary: "Read the resolved configuration and application manifest with secrets redacted.",
        synopsis: "eghil config:show",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "release verify",
        summary: "Verify an install manifest's signatures against the trust root.",
        synopsis: "eghil release verify <install-manifest.json>",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "release:inspect",
        summary: "Open a release manifest and report what is actually in it.",
        synopsis: "eghil release:inspect <manifest.json>",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    // ---- database ---------------------------------------------------------
    CommandSpec {
        name: "migrate",
        summary: "Apply pending database migrations for the configured driver.",
        synopsis: "eghil migrate [--dry-run]",
        flags: "--dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "migrate:status",
        summary: "Show applied and pending migrations from the configured database.",
        synopsis: "eghil migrate:status",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "migrate:rollback",
        summary: "Revert the last migration batches in the configured database.",
        synopsis: "eghil migrate:rollback [--step <n>] [--dry-run]",
        flags: "--step, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    // ---- runtime ----------------------------------------------------------
    CommandSpec {
        name: "about",
        summary: "Report the framework version, manifest and resolved runtime configuration.",
        synopsis: "eghil about",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "dev",
        summary: "Report which classes are hot-reloadable.",
        synopsis: "eghil dev",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "route:list",
        summary: "List routes declared by module manifests and routes/*.toml.",
        synopsis: "eghil route:list",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "serve",
        summary: "Start the application HTTP server and wait until the listener is bound.",
        synopsis: "eghil serve [--host <h>] [--port <p>] [--dry-run]",
        flags: "--host, --port, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "queue:work",
        summary: "Run the durable job worker process against the configured database.",
        synopsis: "eghil queue:work [--queue <name>] [--dry-run]",
        flags: "--queue, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "event:replay",
        summary: "Requeue dead-letter/retrying outbox events (or unpublish all with --mode all).",
        synopsis: "eghil event:replay [--mode rebuild|dead-letter|all] [--tenant <t>] [--dry-run]",
        flags: "--mode, --tenant, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "worker:drain",
        summary: "Release the jobs a worker holds under its claim back to pending.",
        synopsis: "eghil worker:drain [--worker <id>] [--dry-run]",
        flags: "--worker, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "agent:list",
        summary: "List the compiled module graph and workflow-profile operations.",
        synopsis: "eghil agent:list",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "tool:list",
        summary: "List every operation in the compiled module graph as a tool.",
        synopsis: "eghil tool:list",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "workflow:list",
        summary: "List durable workflow instances from the configured database.",
        synopsis: "eghil workflow:list",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "generation:list",
        summary: "List runtime activation heads from the configured database.",
        synopsis: "eghil generation:list",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "rollout:status",
        summary: "Show activation heads and serving nodes from the configured database.",
        synopsis: "eghil rollout:status",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "rollout:rollback",
        summary: "Validate and report the promotion checkpoint for a rollback.",
        synopsis: "eghil rollout:rollback [--environment <env>] [--dry-run]",
        flags: "--environment, --dry-run",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "infra:providers",
        summary: "List configured providers and the probed database capability set.",
        synopsis: "eghil infra:providers",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "infra:inventory",
        summary: "Summarise observed database resources and configured services.",
        synopsis: "eghil infra:inventory",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "placement:explain",
        summary: "Explain why a workload lands on the configured engine and host.",
        synopsis: "eghil placement:explain <workload>",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "edge:list",
        summary: "List registered serving nodes from the configured database.",
        synopsis: "eghil edge:list",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "data:catalog",
        summary: "List base tables observed in the configured database.",
        synopsis: "eghil data:catalog",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "data:products",
        summary: "List views observed in the configured database.",
        synopsis: "eghil data:products",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "query:explain",
        summary: "Run the database EXPLAIN plan for a table or SELECT statement.",
        synopsis: "eghil query:explain <query-or-table>",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "lineage:trace",
        summary: "Trace audit and delta records referencing an artifact id.",
        synopsis: "eghil lineage:trace <artifact>",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "extension:list",
        summary: "List packages and WASM plugins indexed in packages.toml.",
        synopsis: "eghil extension:list",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "extension:inspect",
        summary: "Inspect one indexed extension's manifest and digest.",
        synopsis: "eghil extension:inspect <id>",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
    CommandSpec {
        name: "extension:permissions",
        summary: "Show the capabilities an indexed extension declares.",
        synopsis: "eghil extension:permissions <id>",
        flags: "",
        status: ImplementationStatus::ImplementedUnverified,
    },
];

/// Look up a command by its invocation spelling.
pub fn find(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|spec| spec.name == name)
}

/// The status for a command, or `NOT_IMPLEMENTED` when it is not in the table.
///
/// Failing closed here matters: a command that is dispatched but missing from the
/// catalogue must not inherit an "implemented" label.
pub fn status_for(name: &str) -> ImplementationStatus {
    find(name)
        .map(|spec| spec.status)
        .unwrap_or(ImplementationStatus::NotImplemented)
}

/// Distribution of statuses, for the reference doc and the report.
pub fn distribution() -> Vec<(ImplementationStatus, usize)> {
    let mut out: Vec<(ImplementationStatus, usize)> = Vec::new();
    for status in ImplementationStatus::ALL {
        let count = COMMANDS.iter().filter(|c| c.status == *status).count();
        if count > 0 {
            out.push((*status, count));
        }
    }
    out.sort_by_key(|(status, _)| *status);
    out
}

/// Render `CLI-REFERENCE.md`. A test asserts the checked-in copy matches.
pub fn render_reference() -> String {
    let mut out = String::new();
    out.push_str("# `eghil` CLI reference\n\n");
    out.push_str(
        "<!-- Generated from tooling/eghil-cli/src/catalog.rs by\n     \
         `mitts test -p eghil-cli reference_document_matches_the_catalogue -- --nocapture`.\n     \
         Edit the catalogue, not this file. -->\n\n",
    );
    out.push_str(
        "This is the CLI reference RFC §9.6 asks for. Every command is listed with\n\
         its synopsis, its flags, the exit codes it can return, and its\n\
         `implementation_status`.\n\n",
    );
    out.push_str(
        "> `implementation_status` is emitted in every JSON body. `STATIC_DEMO`\n\
         > means the payload is a fixed illustrative example, not a measurement.\n\
         > `NOT_IMPLEMENTED` means the command is recognised and routed but does\n\
         > nothing. Both exit `3`, so a script cannot mistake either for an answer.\n\n",
    );

    out.push_str("## Global flags\n\n| Flag | Meaning |\n|---|---|\n");
    for (flag, meaning) in GLOBAL_FLAGS {
        out.push_str(&format!("| `{flag}` | {meaning} |\n"));
    }

    out.push_str("\n## Exit codes\n\n| Code | Name | Meaning |\n|---:|---|---|\n");
    for (code, name, meaning) in EXIT_CODES {
        out.push_str(&format!("| {code} | `{name}` | {meaning} |\n"));
    }

    out.push_str("\n## `implementation_status` vocabulary\n\n| Status | Meaning |\n|---|---|\n");
    for (token, meaning) in [
        (
            "MISSING",
            "no implementation symbol found anywhere in source",
        ),
        (
            "DESIGNED_ONLY",
            "a schema or spec exists but no implementation",
        ),
        ("PROTOTYPE", "implementation exists, zero test functions"),
        (
            "IMPLEMENTED_UNVERIFIED",
            "implementation and tests exist, no recorded run",
        ),
        (
            "IMPLEMENTED_VERIFIED",
            "implementation, tests, and a recorded passing run",
        ),
        (
            "BLOCKED",
            "implementation exists but a known gate prevents use",
        ),
        (
            "STATIC_DEMO",
            "output is a fixed illustrative example, not a measurement",
        ),
        (
            "NOT_IMPLEMENTED",
            "recognised command, no behaviour behind it",
        ),
    ] {
        out.push_str(&format!("| `{token}` | {meaning} |\n"));
    }

    out.push_str("\n## Status distribution\n\n| Status | Commands |\n|---|---:|\n");
    for (status, count) in distribution() {
        out.push_str(&format!("| `{}` | {count} |\n", status.as_str()));
    }
    out.push_str(&format!("| **total** | **{}** |\n", COMMANDS.len()));

    out.push_str("\n## Commands\n\n");
    for spec in COMMANDS {
        out.push_str(&format!("### `{}`\n\n", spec.name));
        out.push_str(&format!("{}\n\n", spec.summary));
        out.push_str(&format!("```\n{}\n```\n\n", spec.synopsis));
        out.push_str(&format!(
            "- **Flags:** {}\n",
            if spec.flags.is_empty() {
                "global flags only"
            } else {
                spec.flags
            }
        ));
        out.push_str(&format!(
            "- **`implementation_status`:** `{}`\n",
            spec.status.as_str()
        ));
        let codes = spec.possible_exits();
        out.push_str(&format!(
            "- **Exit codes:** {}\n\n",
            codes
                .iter()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_has_no_duplicate_names() {
        let mut seen = std::collections::BTreeSet::new();
        for spec in COMMANDS {
            assert!(seen.insert(spec.name), "duplicate command {:?}", spec.name);
        }
    }

    #[test]
    fn every_status_is_in_the_documented_vocabulary() {
        for spec in COMMANDS {
            let token = spec.status.as_str();
            assert!(
                [
                    "MISSING",
                    "DESIGNED_ONLY",
                    "PROTOTYPE",
                    "IMPLEMENTED_UNVERIFIED",
                    "IMPLEMENTED_VERIFIED",
                    "BLOCKED",
                    "STATIC_DEMO",
                    "NOT_IMPLEMENTED"
                ]
                .contains(&token),
                "{} has undocumented status {token}",
                spec.name
            );
        }
    }

    #[test]
    fn unimplemented_commands_do_not_exit_zero() {
        for spec in COMMANDS {
            if spec.status == ImplementationStatus::NotImplemented
                || spec.status == ImplementationStatus::StaticDemo
            {
                assert_eq!(
                    spec.success_exit(),
                    crate::exit::NOT_IMPLEMENTED_OR_NOT_FOUND,
                    "{} is {} but would exit 0",
                    spec.name,
                    spec.status.as_str()
                );
            }
        }
    }

    #[test]
    fn no_command_claims_to_be_verified() {
        // The only recorded run is a local `cargo test`; nothing in this CLI has
        // been run against a real dependency, so `IMPLEMENTED_VERIFIED` would be
        // a claim the repository cannot back.
        for spec in COMMANDS {
            assert_ne!(
                spec.status,
                ImplementationStatus::ImplementedVerified,
                "{} claims IMPLEMENTED_VERIFIED",
                spec.name
            );
        }
    }

    #[test]
    fn documented_exit_codes_cover_the_commands_real_failure_modes() {
        let new = find("new").expect("new in catalogue");
        assert!(new.possible_exits().contains(&crate::exit::REFUSED));
        assert!(new.possible_exits().contains(&crate::exit::DEPENDENCY_MISSING));

        let make = find("make:controller").expect("make:controller in catalogue");
        assert!(make.possible_exits().contains(&crate::exit::REFUSED));

        let verify = find("release verify").expect("release verify in catalogue");
        assert!(verify
            .possible_exits()
            .contains(&crate::exit::VERIFICATION_FAILED));
        assert!(verify
            .possible_exits()
            .contains(&crate::exit::NOT_IMPLEMENTED_OR_NOT_FOUND));

        let explain = find("explain").expect("explain in catalogue");
        assert_eq!(
            explain.possible_exits(),
            vec![
                crate::exit::OK,
                crate::exit::USAGE,
                crate::exit::NOT_IMPLEMENTED_OR_NOT_FOUND
            ]
        );
    }
}
