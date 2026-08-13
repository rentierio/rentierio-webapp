//! Bank statement import HTTP handlers:
//!
//! ```text
//! POST /bank-statement-imports
//! GET  /bank-statement-imports
//! GET  /bank-statement-imports/:import_id/candidates
//! ```
//!
//! Workspace-scoped, not contract-nested — see
//! `domain::bank_statement_import`'s and `db::bank_statement_imports`'s own
//! module doc comments for why. `content` in the create request is already
//! UTF-8-decoded by the caller (the frontend decodes an ABO file's
//! Windows-1250 bytes with `TextDecoder('windows-1250')` before sending —
//! see `domain::bank_statement_import::parse_abo`'s own doc comment for why
//! decoding must happen before this module ever sees the text). This
//! module only resolves the requested format, parses the content into
//! staged candidates, and persists the result — it never matches a
//! candidate to a contract or writes a `payments` row, both PR 3.7's job.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use domain::bank_statement_import::{
    parse_abo, parse_fio_csv, validate_file_name, BankStatementFormat, ImportParseError,
};
use domain::validation::FieldError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::context::AuthContext;
use crate::error::{ApiError, AppJson, AppPath};
use crate::state::AppState;

fn map_db_error(context: &'static str, err: db::Error) -> ApiError {
    tracing::error!(error = %err, context, "database error");
    ApiError::ServiceUnavailable
}

/// A parse failure always surfaces as a single field error on `content` —
/// the same `Vec<FieldError>`/`validation_failed` shape every other
/// invalid-input response already uses, rather than a bespoke error
/// variant naming the line for what is, from the client's perspective,
/// just an invalid `content` field.
fn parse_error_to_field_error(err: ImportParseError) -> FieldError {
    match err {
        ImportParseError::InvalidLine {
            line_number,
            reason,
        } => FieldError::new(
            "content",
            "invalid_line",
            format!("Line {line_number}: {reason}"),
        ),
        ImportParseError::NoTransactions => FieldError::new(
            "content",
            "no_transactions",
            "The file contains no recognizable transactions.",
        ),
    }
}

// ---------------------------------------------------------------------
// Shared response payloads
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BankStatementImportResponse {
    pub id: Uuid,
    pub format: String,
    pub file_name: String,
    pub parsed_line_count: i32,
    pub staged_count: i32,
    pub duplicate_count: i32,
    pub skipped_count: i32,
    pub created_at: DateTime<Utc>,
}

impl From<db::bank_statement_imports::BankStatementImport> for BankStatementImportResponse {
    fn from(row: db::bank_statement_imports::BankStatementImport) -> Self {
        BankStatementImportResponse {
            id: row.id,
            format: row.format,
            file_name: row.file_name,
            parsed_line_count: row.parsed_line_count,
            staged_count: row.staged_count,
            duplicate_count: row.duplicate_count,
            skipped_count: row.skipped_count,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedPaymentCandidateResponse {
    pub id: Uuid,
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

impl From<db::bank_statement_imports::StagedPaymentCandidate> for StagedPaymentCandidateResponse {
    fn from(row: db::bank_statement_imports::StagedPaymentCandidate) -> Self {
        StagedPaymentCandidateResponse {
            id: row.id,
            import_id: row.import_id,
            amount_minor: row.amount_minor,
            currency_code: row.currency_code,
            received_on: row.received_on,
            counterparty_account: row.counterparty_account,
            counterparty_bank_code: row.counterparty_bank_code,
            variable_symbol: row.variable_symbol,
            constant_symbol: row.constant_symbol,
            specific_symbol: row.specific_symbol,
            description: row.description,
            source_identifier: row.source_identifier,
            created_at: row.created_at,
        }
    }
}

// ---------------------------------------------------------------------
// POST /bank-statement-imports
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateBankStatementImportRequest {
    pub format: String,
    pub file_name: String,
    pub content: String,
}

pub async fn create_bank_statement_import(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppJson(body): AppJson<CreateBankStatementImportRequest>,
) -> Result<(StatusCode, Json<BankStatementImportResponse>), ApiError> {
    let format: BankStatementFormat = body.format.parse().map_err(|_| {
        ApiError::ValidationFailed(vec![FieldError::new(
            "format",
            "invalid_format",
            "format must be one of \"abo\" or \"fio_csv\".",
        )])
    })?;

    let file_name = validate_file_name(&body.file_name).map_err(ApiError::ValidationFailed)?;

    let parsed = match format {
        BankStatementFormat::Abo => parse_abo(&body.content),
        BankStatementFormat::FioCsv => parse_fio_csv(&body.content),
    }
    .map_err(|err| ApiError::ValidationFailed(vec![parse_error_to_field_error(err)]))?;

    let (import, _staged) = db::bank_statement_imports::create(
        &state.db_pool,
        ctx.workspace_id,
        format,
        &file_name,
        &parsed,
    )
    .await
    .map_err(|err| map_db_error("creating bank statement import", err))?;

    Ok((StatusCode::CREATED, Json(import.into())))
}

// ---------------------------------------------------------------------
// GET /bank-statement-imports
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BankStatementImportListResponse {
    pub imports: Vec<BankStatementImportResponse>,
}

pub async fn list_bank_statement_imports(
    State(state): State<AppState>,
    ctx: AuthContext,
) -> Result<Json<BankStatementImportListResponse>, ApiError> {
    let imports = db::bank_statement_imports::list_for_workspace(&state.db_pool, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("listing bank statement imports", err))?;

    Ok(Json(BankStatementImportListResponse {
        imports: imports.into_iter().map(Into::into).collect(),
    }))
}

// ---------------------------------------------------------------------
// GET /bank-statement-imports/:import_id/candidates
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedPaymentCandidateListResponse {
    pub candidates: Vec<StagedPaymentCandidateResponse>,
}

pub async fn list_staged_payment_candidates(
    State(state): State<AppState>,
    ctx: AuthContext,
    AppPath(import_id): AppPath<Uuid>,
) -> Result<Json<StagedPaymentCandidateListResponse>, ApiError> {
    db::bank_statement_imports::find_by_id(&state.db_pool, import_id, ctx.workspace_id)
        .await
        .map_err(|err| map_db_error("loading bank statement import", err))?
        .ok_or(ApiError::BankStatementImportNotFound)?;

    let candidates = db::bank_statement_imports::list_candidates_for_import(
        &state.db_pool,
        import_id,
        ctx.workspace_id,
    )
    .await
    .map_err(|err| map_db_error("listing staged payment candidates", err))?;

    Ok(Json(StagedPaymentCandidateListResponse {
        candidates: candidates.into_iter().map(Into::into).collect(),
    }))
}
