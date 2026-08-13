//! Workspace-scoped persistence for staged bank statement imports — see
//! `domain::bank_statement_import`'s module doc comment for the two
//! supported formats and `migrations/20260813120000_create_bank_statement_
//! imports.up.sql` for why this is a new, workspace-scoped table rather
//! than a contract-nested one. This module never mutates `payments` or
//! `payment_allocations`; matching a staged candidate to a contract is
//! PR 3.7's job.

use chrono::{DateTime, NaiveDate, Utc};
use domain::bank_statement_import::{BankStatementFormat, ParsedCandidate, ParsedStatement};
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct BankStatementImport {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub format: String,
    pub file_name: String,
    pub parsed_line_count: i32,
    pub staged_count: i32,
    pub duplicate_count: i32,
    pub skipped_count: i32,
    pub created_at: DateTime<Utc>,
}

const IMPORT_COLUMNS: &str = "id, workspace_id, format, file_name, parsed_line_count, \
     staged_count, duplicate_count, skipped_count, created_at";

#[derive(Debug, Clone, FromRow)]
pub struct StagedPaymentCandidate {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub import_id: Uuid,
    pub amount_minor: i64,
    pub currency_code: String,
    pub received_on: NaiveDate,
    pub counterparty_account: Option<String>,
    pub counterparty_bank_code: Option<String>,
    pub variable_symbol: Option<String>,
    pub constant_symbol: Option<String>,
    pub specific_symbol: Option<String>,
    pub description: Option<String>,
    pub source_identifier: String,
    pub created_at: DateTime<Utc>,
}

const CANDIDATE_COLUMNS: &str = "id, workspace_id, import_id, amount_minor, currency_code, \
     received_on, counterparty_account, counterparty_bank_code, variable_symbol, \
     constant_symbol, specific_symbol, description, source_identifier, created_at";

/// Records one parsed statement upload: inserts the `bank_statement_imports`
/// summary row and every recognized candidate, in one transaction. A
/// candidate whose `source_identifier` was already staged by an earlier
/// import (the `staged_payment_candidates_source_identifier_unique`
/// constraint) is silently skipped via `ON CONFLICT DO NOTHING` — counted
/// in the returned row's `duplicateCount`, never inserted twice and never
/// treated as an error, since re-uploading a statement whose date range
/// overlaps an earlier upload is the expected, ordinary case, not a
/// mistake to reject outright.
///
/// `parsed.candidates.len() + parsed.skipped_count` becomes
/// `parsed_line_count`, matching the database's own
/// `bank_statement_imports_counts_add_up` check constraint
/// (`parsed_line_count = staged_count + duplicate_count + skipped_count`).
pub async fn create(
    pool: &PgPool,
    workspace_id: Uuid,
    format: BankStatementFormat,
    file_name: &str,
    parsed: &ParsedStatement,
) -> Result<(BankStatementImport, Vec<StagedPaymentCandidate>), sqlx::Error> {
    let mut tx = pool.begin().await?;

    let parsed_line_count = (parsed.candidates.len() + parsed.skipped_count) as i32;

    let mut staged = Vec::with_capacity(parsed.candidates.len());
    let mut duplicate_count: i32 = 0;

    // The import row itself needs a real id before any candidate can
    // reference it, but its own final counts aren't known until every
    // candidate insert has run. Inserted first as all-zero (satisfying
    // `bank_statement_imports_counts_add_up` trivially: 0 = 0 + 0 + 0),
    // then every count is set to its real value together in one UPDATE
    // once they're known — never a partial state (e.g. a nonzero
    // `parsed_line_count` alongside a stale `staged_count`) that would
    // itself violate the same check constraint.
    let import_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO bank_statement_imports
             (id, workspace_id, format, file_name, parsed_line_count, staged_count,
              duplicate_count, skipped_count)
         VALUES ($1, $2, $3, $4, 0, 0, 0, 0)",
    )
    .bind(import_id)
    .bind(workspace_id)
    .bind(format.as_str())
    .bind(file_name)
    .execute(&mut *tx)
    .await?;

    // Inserted in a canonical order (by `source_identifier`, not file
    // line order) so two concurrent imports whose candidates overlap
    // always attempt to acquire the unique index's row locks in the
    // same relative order — otherwise two such imports inserting their
    // overlapping rows in opposite orders could deadlock on each
    // other's held lock, which Postgres would resolve by aborting one
    // (surfacing as a plain `sqlx::Error`, mapped to a transient 503).
    let mut candidates_in_insert_order: Vec<&ParsedCandidate> = parsed.candidates.iter().collect();
    candidates_in_insert_order.sort_by(|a, b| a.source_identifier.cmp(&b.source_identifier));

    for candidate in candidates_in_insert_order {
        let inserted = sqlx::query_as::<_, StagedPaymentCandidate>(&format!(
            "INSERT INTO staged_payment_candidates
                 (workspace_id, import_id, amount_minor, currency_code, received_on,
                  counterparty_account, counterparty_bank_code, variable_symbol,
                  constant_symbol, specific_symbol, description, source_identifier)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT (workspace_id, source_identifier) DO NOTHING
             RETURNING {CANDIDATE_COLUMNS}"
        ))
        .bind(workspace_id)
        .bind(import_id)
        .bind(candidate.amount_minor)
        .bind(&candidate.currency_code)
        .bind(candidate.received_on)
        .bind(&candidate.counterparty_account)
        .bind(&candidate.counterparty_bank_code)
        .bind(&candidate.variable_symbol)
        .bind(&candidate.constant_symbol)
        .bind(&candidate.specific_symbol)
        .bind(&candidate.description)
        .bind(&candidate.source_identifier)
        .fetch_optional(&mut *tx)
        .await?;

        match inserted {
            Some(row) => staged.push(row),
            None => duplicate_count += 1,
        }
    }

    let staged_count = staged.len() as i32;
    let import = sqlx::query_as::<_, BankStatementImport>(&format!(
        "UPDATE bank_statement_imports
         SET parsed_line_count = $1, staged_count = $2, duplicate_count = $3, skipped_count = $4
         WHERE id = $5 AND workspace_id = $6
         RETURNING {IMPORT_COLUMNS}"
    ))
    .bind(parsed_line_count)
    .bind(staged_count)
    .bind(duplicate_count)
    .bind(parsed.skipped_count as i32)
    .bind(import_id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((import, staged))
}

/// Every import a workspace has ever uploaded, newest first — the
/// "Importy" list the upload page shows above the upload form itself.
pub async fn list_for_workspace(
    pool: &PgPool,
    workspace_id: Uuid,
) -> Result<Vec<BankStatementImport>, sqlx::Error> {
    sqlx::query_as::<_, BankStatementImport>(&format!(
        "SELECT {IMPORT_COLUMNS} FROM bank_statement_imports
         WHERE workspace_id = $1
         ORDER BY created_at DESC, id DESC"
    ))
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

/// A single import, scoped by `workspace_id` — used to resolve the `:id`
/// path segment before listing its own candidates. Returns `None` for an
/// import that doesn't exist or belongs to a different workspace, both
/// indistinguishable from "not found" to the caller.
pub async fn find_by_id(
    pool: &PgPool,
    import_id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<BankStatementImport>, sqlx::Error> {
    sqlx::query_as::<_, BankStatementImport>(&format!(
        "SELECT {IMPORT_COLUMNS} FROM bank_statement_imports
         WHERE id = $1 AND workspace_id = $2"
    ))
    .bind(import_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

/// Every candidate a specific import staged, oldest received date first —
/// the read-only table under a single import's own detail view.
pub async fn list_candidates_for_import(
    pool: &PgPool,
    import_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<StagedPaymentCandidate>, sqlx::Error> {
    sqlx::query_as::<_, StagedPaymentCandidate>(&format!(
        "SELECT {CANDIDATE_COLUMNS} FROM staged_payment_candidates
         WHERE import_id = $1 AND workspace_id = $2
         ORDER BY received_on, created_at, id"
    ))
    .bind(import_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use domain::bank_statement_import::ParsedCandidate;

    async fn create_workspace(pool: &PgPool) -> Uuid {
        crate::workspaces::create(pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap()
            .id
    }

    fn candidate(amount_minor: i64, source_identifier: &str) -> ParsedCandidate {
        ParsedCandidate {
            amount_minor,
            currency_code: "CZK".to_string(),
            received_on: NaiveDate::from_ymd_opt(2027, 3, 15).unwrap(),
            counterparty_account: Some("9876543210".to_string()),
            counterparty_bank_code: Some("0800".to_string()),
            variable_symbol: Some("2027001".to_string()),
            constant_symbol: None,
            specific_symbol: None,
            description: Some("Najem byt 5".to_string()),
            source_identifier: source_identifier.to_string(),
        }
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_an_import_with_its_candidates() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;

        let parsed = ParsedStatement {
            candidates: vec![candidate(145_000, "fio:1"), candidate(145_000, "fio:2")],
            skipped_count: 1,
        };
        let (import, staged) = create(
            &pool,
            workspace_id,
            BankStatementFormat::FioCsv,
            "statement.csv",
            &parsed,
        )
        .await
        .unwrap();

        assert_eq!(import.format, "fio_csv");
        assert_eq!(import.file_name, "statement.csv");
        assert_eq!(import.parsed_line_count, 3);
        assert_eq!(import.staged_count, 2);
        assert_eq!(import.duplicate_count, 0);
        assert_eq!(import.skipped_count, 1);
        assert_eq!(staged.len(), 2);

        let listed_candidates = list_candidates_for_import(&pool, import.id, workspace_id)
            .await
            .unwrap();
        assert_eq!(listed_candidates.len(), 2);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn a_duplicate_source_identifier_across_two_imports_is_not_staged_twice() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;

        let first_parsed = ParsedStatement {
            candidates: vec![candidate(145_000, "fio:1")],
            skipped_count: 0,
        };
        create(
            &pool,
            workspace_id,
            BankStatementFormat::FioCsv,
            "statement-1.csv",
            &first_parsed,
        )
        .await
        .unwrap();

        let second_parsed = ParsedStatement {
            candidates: vec![candidate(145_000, "fio:1"), candidate(200_000, "fio:2")],
            skipped_count: 0,
        };
        let (second_import, second_staged) = create(
            &pool,
            workspace_id,
            BankStatementFormat::FioCsv,
            "statement-2.csv",
            &second_parsed,
        )
        .await
        .unwrap();

        assert_eq!(second_import.parsed_line_count, 2);
        assert_eq!(second_import.staged_count, 1);
        assert_eq!(second_import.duplicate_count, 1);
        assert_eq!(second_staged.len(), 1);
        assert_eq!(second_staged[0].source_identifier, "fio:2");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_workspace_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;

        let parsed = ParsedStatement {
            candidates: vec![candidate(145_000, "fio:1")],
            skipped_count: 0,
        };
        create(
            &pool,
            workspace_a,
            BankStatementFormat::FioCsv,
            "statement.csv",
            &parsed,
        )
        .await
        .unwrap();

        let listed = list_for_workspace(&pool, workspace_b).await.unwrap();
        assert!(listed.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn find_by_id_returns_none_for_a_different_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;

        let parsed = ParsedStatement {
            candidates: vec![candidate(145_000, "fio:1")],
            skipped_count: 0,
        };
        let (import, _staged) = create(
            &pool,
            workspace_a,
            BankStatementFormat::FioCsv,
            "statement.csv",
            &parsed,
        )
        .await
        .unwrap();

        let found = find_by_id(&pool, import.id, workspace_b).await.unwrap();
        assert!(found.is_none());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_candidates_for_import_is_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;

        let parsed = ParsedStatement {
            candidates: vec![candidate(145_000, "fio:1")],
            skipped_count: 0,
        };
        let (import, _staged) = create(
            &pool,
            workspace_a,
            BankStatementFormat::FioCsv,
            "statement.csv",
            &parsed,
        )
        .await
        .unwrap();

        let listed = list_candidates_for_import(&pool, import.id, workspace_b)
            .await
            .unwrap();
        assert!(listed.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn creates_an_import_with_no_candidates_at_all() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;

        let parsed = ParsedStatement {
            candidates: vec![],
            skipped_count: 3,
        };
        let (import, staged) = create(
            &pool,
            workspace_id,
            BankStatementFormat::Abo,
            "statement.gpc",
            &parsed,
        )
        .await
        .unwrap();

        assert_eq!(import.format, "abo");
        assert_eq!(import.parsed_line_count, 3);
        assert_eq!(import.staged_count, 0);
        assert_eq!(import.duplicate_count, 0);
        assert_eq!(import.skipped_count, 3);
        assert!(staged.is_empty());
    }
}
