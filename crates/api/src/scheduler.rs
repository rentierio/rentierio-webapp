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

/// Spawns the daily sweep as a background task: runs once immediately (so
/// a freshly deployed instance doesn't wait up to 24h for the first pass —
/// harmless to run redundantly, since `generate_for_period` is idempotent),
/// then every [`SWEEP_INTERVAL`] after that. Never returns; the returned
/// `JoinHandle` is only for tests that want to await/abort it.
pub fn spawn_daily_sweep(state: AppState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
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
    })
}
