//! Administrative binary: manually provisions an approved user, a
//! workspace, and an owner membership.
//!
//! This is the *only* way a user account is ever created — there is no
//! public registration endpoint (see CLAUDE.md). Never exposed over HTTP.
//!
//! Usage (via Taskfile, which also applies the staging/production
//! confirmation guard used by `db:migrate`/`db:revert`):
//!
//! ```text
//! task auth:provision-user EMAIL=owner@example.com WORKSPACE_NAME="My rentals"
//! ```
//!
//! Direct invocation (same environment-loading rules as the `api` binary):
//!
//! ```text
//! EMAIL=owner@example.com WORKSPACE_NAME="My rentals" APP_ENV=development \
//!     cargo run -p api --bin provision_user
//! ```
//!
//! Idempotent: re-running with the same `EMAIL` does not create a second
//! user, and does not create a second workspace if the user already
//! belongs to one — this MVP requires exactly one workspace membership per
//! user (workspace switching is deferred), so there is no safe "second
//! workspace" to create.

use api::config::Config;
use domain::email::normalize_email;
use domain::workspace::WorkspaceRole;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = match Config::load() {
        Ok(config) => config,
        Err(err) => {
            // Mirrors crates/api/src/main.rs: tracing isn't set up here
            // either, and `err`'s Display never includes a variable's
            // value, only its name.
            eprintln!("configuration error: {err}");
            std::process::exit(1);
        }
    };

    let raw_email = read_required_var("EMAIL")?;
    // `read_required_var` already rejects a whitespace-only value, so this
    // is guaranteed non-empty after trimming.
    let workspace_name = read_required_var("WORKSPACE_NAME")?;
    let workspace_name = workspace_name.trim();

    let normalized_email = normalize_email(&raw_email)
        .map_err(|_| anyhow::anyhow!("EMAIL is not a valid email address"))?;

    println!("Environment: {}", config.app_env);

    let pool = db::connect_lazy(&config.database_url)?;
    db::check_ready(&pool)
        .await
        .map_err(|_| anyhow::anyhow!("database is not reachable"))?;

    let (user, created) =
        db::users::find_or_create(&pool, raw_email.trim(), &normalized_email).await?;
    if created {
        println!("Created user {} ({})", user.email, user.id);
    } else {
        println!("User already exists: {} ({})", user.email, user.id);
    }

    let memberships = db::memberships::list_with_workspace_for_user(&pool, user.id).await?;
    if let Some(existing) = memberships.first() {
        println!(
            "User already belongs to a workspace (\"{}\", {}) — skipping workspace creation. \
             Workspace switching is not supported yet, so a second workspace would be unreachable.",
            existing.workspace_name, existing.workspace_id
        );
        println!("Provisioning complete (no changes).");
        return Ok(());
    }

    let workspace = db::workspaces::create(&pool, workspace_name).await?;
    println!(
        "Created workspace \"{}\" ({})",
        workspace.name, workspace.id
    );

    db::memberships::create(&pool, workspace.id, user.id, WorkspaceRole::Owner).await?;
    println!("Created owner membership for {}.", user.email);

    println!("Provisioning complete.");
    Ok(())
}

fn read_required_var(name: &'static str) -> anyhow::Result<String> {
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => anyhow::bail!("{name} environment variable is required"),
    }
}
