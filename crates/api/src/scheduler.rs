//! The one background job this application runs (see `.agents/
//! architecture.md`'s "What not to build yet" — this is the first
//! concrete feature that actually needs one, so a message queue or job
//! runner still isn't warranted, just this single self-contained sweep).
//!
//! Keeps every current/terminated contract's payment schedule
//! (`db::monthly_obligations`) generated for "this month" and "next
//! month" without anyone needing to open the "Platby" page or a
//! contract's own tab first — that page/tab also trigger the same
//! generation on read (see `payment_schedule::routes`'s module doc
//! comment), so this sweep is a freshness safety net, not the only path
//! to a populated schedule.

use std::time::Duration;

use chrono::Utc;

use crate::state::AppState;

/// Once a day is enough: a contract's schedule only needs to exist before
/// its due date arrives, and both the "Platby" page and each contract's
/// own tab already regenerate on demand whenever anyone actually looks.
const SWEEP_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Default)]
pub struct SweepSummary {
    pub contracts_processed: usize,
    pub contracts_failed: usize,
}

/// Runs one sweep: (re)generates "this month" and "next month" for every
/// `confirmed`/`terminated` contract across every workspace. A single
/// contract's failure is logged and skipped rather than aborting the rest
/// of the sweep — one bad row must never block every other landlord's
/// schedule from refreshing.
pub async fn run_scheduled_generation_once(pool: &db::PgPool) -> Result<SweepSummary, db::Error> {
    let today = Utc::now().date_naive();
    let contracts = db::rental_contracts::list_ids_for_scheduled_generation(pool).await?;

    let mut summary = SweepSummary::default();
    for (contract_id, workspace_id) in contracts {
        match db::monthly_obligations::generate_current_and_next_period(
            pool,
            contract_id,
            workspace_id,
            today,
        )
        .await
        {
            Ok(()) => summary.contracts_processed += 1,
            Err(error) => {
                summary.contracts_failed += 1;
                tracing::warn!(
                    %contract_id,
                    %workspace_id,
                    error = ?error,
                    "payment schedule sweep: failed to generate obligations for a contract"
                );
            }
        }
    }
    Ok(summary)
}

/// How long to wait before respawning the sweep loop after it panics —
/// short enough that a one-off panic barely delays the next attempt, long
/// enough that a persistently panicking bug doesn't spin the process in a
/// tight, log-flooding crash loop.
const RESPAWN_BACKOFF: Duration = Duration::from_secs(5);

/// Runs the sweep loop itself: once immediately (so a freshly deployed
/// instance doesn't wait up to 24h for the first pass — harmless to run
/// redundantly, since `generate_for_period` is idempotent), then every
/// [`SWEEP_INTERVAL`] after that. An ordinary database error inside a
/// single sweep is already caught and logged by
/// [`run_scheduled_generation_once`] itself and never reaches here; this
/// function only returns at all if something unexpected panics, which
/// [`spawn_daily_sweep`] treats as a bug to recover from, not a reason to
/// lose the job for the rest of the process's lifetime.
async fn run_sweep_loop(state: AppState) {
    loop {
        match run_scheduled_generation_once(&state.db_pool).await {
            Ok(summary) => tracing::info!(
                contracts_processed = summary.contracts_processed,
                contracts_failed = summary.contracts_failed,
                "payment schedule sweep completed"
            ),
            Err(error) => {
                tracing::error!(%error, "payment schedule sweep failed to even list contracts")
            }
        }
        tokio::time::sleep(SWEEP_INTERVAL).await;
    }
}

/// Spawns the daily sweep as a supervised background task. `run_sweep_loop`
/// never returns under normal operation — the only way this task's
/// `JoinHandle` ever resolves is a panic inside it, which would otherwise
/// kill the sweep silently for good: the application would quietly degrade
/// to "the schedule only regenerates when someone opens the Platby page",
/// indistinguishable from working correctly. This logs the panic and
/// respawns the loop instead of losing the job. Never returns itself; the
/// returned `JoinHandle` is only for tests that want to await/abort it.
pub fn spawn_daily_sweep(state: AppState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let handle = tokio::spawn(run_sweep_loop(state.clone()));
            match handle.await {
                Ok(()) => tracing::error!(
                    "payment schedule sweep loop returned unexpectedly; respawning after backoff"
                ),
                Err(join_error) => tracing::error!(
                    error = %join_error,
                    "payment schedule sweep loop panicked; respawning after backoff"
                ),
            }
            tokio::time::sleep(RESPAWN_BACKOFF).await;
        }
    })
}
