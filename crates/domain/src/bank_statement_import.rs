//! Bank statement import parsing — Phase 3, PR 3.6 (see
//! `.agents/roadmap.md`). Parses an uploaded statement file into staged
//! payment candidates; never matches a candidate to a contract and never
//! creates a `payment` record itself — both are PR 3.7's job.
//!
//! Two formats are supported, chosen for coverage across Czech banks
//! rather than depth on any one: [`parse_abo`] (the ABO/GPC fixed-width
//! format essentially every Czech bank's internet banking offers as a
//! statement export, record types `074`/`075`) and [`parse_fio_csv`]
//! (Fio banka's own documented CSV export, chosen because it carries a
//! genuinely unique, bank-assigned transaction id — "ID pohybu" — that
//! makes deduplication exact rather than heuristic).
//!
//! **A note on how these two formats were verified**: this codebase's
//! development environment could not reach any Czech bank's own official
//! format-specification PDF (network egress to those domains is blocked
//! from the sandbox this was implemented in). The exact field layout
//! below is instead cross-checked against a real, published open-source
//! parser's source code (`gpc2csv`, which extracts `075` rows from real
//! ABO exports) for ABO, and against several independently-converging
//! secondary descriptions of Fio's own CSV column list for `fio_csv`.
//! Both parsers are deliberately strict (a field that doesn't parse the
//! way this module expects aborts the whole import with a specific error
//! naming the line, rather than silently guessing) so a real-world
//! mismatch surfaces immediately as a clear rejection instead of quietly
//! wrong financial data. Test this against a real exported statement
//! from your own bank before trusting it in production.
//!
//! **Only incoming money ever becomes a candidate.** An outgoing/debit
//! line is recognized but deliberately not staged — reconciling a
//! correction against a candidate that might already have been matched
//! to a contract (PR 3.7) is out of scope for this slice, which only
//! stages plain receipts. [`parse_abo`] additionally distinguishes a
//! correction ("storno") of an earlier line from a plain debit via
//! ABO's own explicit value-code field (`4`/`5` vs `1`) — both are
//! skipped identically either way, so the distinction doesn't change
//! behavior, only the skip reason. Fio's CSV export has no field this
//! module could verify as reliably indicating a storno without access
//! to a real exported statement (see the verification note below), so
//! [`parse_fio_csv`] only looks at `Objem`'s sign: a storno *credit*
//! (reversing an earlier outgoing payment) would currently be staged
//! like an ordinary receipt rather than recognized and skipped. This is
//! a disclosed limitation, not a silent gap — flag it if you can verify
//! Fio's actual column for this.

use chrono::NaiveDate;

use crate::rental_contract::{MAX_AMOUNT_MINOR, SUPPORTED_CURRENCY_CODES};
use crate::validation::{push_required, FieldError};

/// Matches `bank_statement_imports.file_name`'s own check constraint.
pub const FILE_NAME_MAX_LEN: usize = 255;

// The rest of these match `staged_payment_candidates`'s own check
// constraints exactly (see the migration) — checked here too, not just
// left to the database, so a field a real statement genuinely carries
// too long (e.g. an 11-character foreign BIC in a bank-code column)
// aborts the import with a specific, line-numbered `ImportParseError`
// instead of an opaque database constraint violation surfacing as a
// generic 503.
pub const COUNTERPARTY_ACCOUNT_MAX_LEN: usize = 50;
pub const COUNTERPARTY_BANK_CODE_MAX_LEN: usize = 10;
pub const VARIABLE_SYMBOL_MAX_LEN: usize = 20;
pub const CONSTANT_SYMBOL_MAX_LEN: usize = 10;
pub const SPECIFIC_SYMBOL_MAX_LEN: usize = 20;
pub const DESCRIPTION_MAX_LEN: usize = 1000;
pub const SOURCE_IDENTIFIER_MAX_LEN: usize = 200;

/// Trims and bounds an uploaded file's own name — the same
/// trim-and-bound shape every other required text field in this codebase
/// validates through, so a blank or excessively long name is rejected
/// with the same `Vec<FieldError>` shape the API layer already turns into
/// a `validation_failed` response, rather than surfacing as an opaque
/// database constraint violation.
pub fn validate_file_name(raw: &str) -> Result<String, Vec<FieldError>> {
    let mut errors = Vec::new();
    let file_name = push_required(&mut errors, "fileName", raw, FILE_NAME_MAX_LEN);
    if errors.is_empty() {
        Ok(file_name.expect("no errors means push_required returned a value"))
    } else {
        Err(errors)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BankStatementFormat {
    Abo,
    FioCsv,
}

impl BankStatementFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Abo => "abo",
            Self::FioCsv => "fio_csv",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported bank statement format")]
pub struct BankStatementFormatParseError;

impl std::str::FromStr for BankStatementFormat {
    type Err = BankStatementFormatParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "abo" => Ok(Self::Abo),
            "fio_csv" => Ok(Self::FioCsv),
            _ => Err(BankStatementFormatParseError),
        }
    }
}

/// One recognized incoming transaction, ready to become a
/// `staged_payment_candidates` row once the caller also knows which
/// import batch it belongs to. `amount_minor` is always positive — see
/// this module's own doc comment for why an outgoing/correction line
/// never reaches this type at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCandidate {
    pub amount_minor: i64,
    pub currency_code: String,
    pub received_on: NaiveDate,
    pub counterparty_account: Option<String>,
    pub counterparty_bank_code: Option<String>,
    pub variable_symbol: Option<String>,
    pub constant_symbol: Option<String>,
    pub specific_symbol: Option<String>,
    pub description: Option<String>,
    /// Stable across re-uploads of the same file (or an overlapping date
    /// range) so the database's own `(workspace_id, source_identifier)`
    /// uniqueness constraint is what actually enforces "reject duplicate
    /// import rows" — this module never queries the database itself to
    /// decide that.
    pub source_identifier: String,
}

/// The result of parsing one uploaded file: every recognized incoming
/// line as a [`ParsedCandidate`], plus the two counts
/// `db::bank_statement_imports::create` needs to record alongside them
/// (`parsed_line_count` is `candidates.len() + skipped_count`, so it's
/// never stored separately from those two on this type — the caller
/// computes it once, at the point it actually needs the wire/database
/// shape).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedStatement {
    pub candidates: Vec<ParsedCandidate>,
    pub skipped_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImportParseError {
    #[error("line {line_number}: {reason}")]
    InvalidLine { line_number: usize, reason: String },
    #[error("the file contains no recognizable transactions")]
    NoTransactions,
}

fn invalid_line(line_number: usize, reason: impl Into<String>) -> ImportParseError {
    ImportParseError::InvalidLine {
        line_number,
        reason: reason.into(),
    }
}

/// Maps an ISO 4217 *numeric* currency code (ABO's own field is numeric,
/// not alphabetic — see [`normalize_currency_code`]) to the alphabetic
/// code this codebase otherwise uses everywhere. Leading zeros (ABO
/// zero-pads the field to its own fixed width) are already handled by
/// `str::parse` itself before this ever runs.
fn numeric_currency_code(numeric: u32) -> Option<&'static str> {
    match numeric {
        203 => Some("CZK"),
        978 => Some("EUR"),
        840 => Some("USD"),
        _ => None,
    }
}

/// Normalizes a bank-supplied currency code, then falls back to CZK for
/// a blank field (ABO predates the multi-currency era of Czech internet
/// banking, so a domestic-only export commonly leaves this field blank
/// entirely) rather than rejecting the line — but a *non-blank* value
/// must still resolve to one of [`SUPPORTED_CURRENCY_CODES`], never
/// silently coerced. Accepts two shapes, since this one function backs
/// both parsers: a plain alphabetic code (`"CZK"`/`"EUR"`/`"USD"`, what
/// Fio's own CSV export uses), or an all-digit ISO 4217 *numeric* code
/// (`"203"`/`"978"`/`"840"`, zero-padded — what ABO's own field actually
/// contains; a first version of this function wrongly assumed ABO used
/// the alphabetic form too, which would have rejected every real ABO
/// statement whose currency field wasn't blank).
fn normalize_currency_code(raw: &str, line_number: usize) -> Result<String, ImportParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok("CZK".to_string());
    }
    normalize_non_blank_currency_code(trimmed, line_number)
}

/// [`parse_fio_csv`]'s own currency handling — unlike ABO (a format old
/// enough that a blank field's "must be CZK" reasoning above actually
/// holds), Fio's CSV export is a modern format whose account could just
/// as easily be EUR or USD; a blank/missing `Měna` column gives no real
/// basis for assuming CZK, and silently guessing would misprice every
/// candidate the row produces instead of failing loudly the way this
/// module otherwise always does. So a blank value here is rejected, not
/// defaulted.
fn require_currency_code(raw: &str, line_number: usize) -> Result<String, ImportParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(invalid_line(
            line_number,
            "currency (\"Měna\") is required and cannot be blank",
        ));
    }
    normalize_non_blank_currency_code(trimmed, line_number)
}

/// Shared by [`normalize_currency_code`] and [`require_currency_code`]
/// once each has already handled its own blank-field behavior. Accepts
/// two shapes: a plain alphabetic code (`"CZK"`/`"EUR"`/`"USD"`, what
/// Fio's own CSV export uses), or an all-digit ISO 4217 *numeric* code
/// (`"203"`/`"978"`/`"840"`, zero-padded — what ABO's own field actually
/// contains; a first version of this function wrongly assumed ABO used
/// the alphabetic form too, which would have rejected every real ABO
/// statement whose currency field wasn't blank). Either way, the result
/// must resolve to one of [`SUPPORTED_CURRENCY_CODES`], never silently
/// coerced.
fn normalize_non_blank_currency_code(
    trimmed: &str,
    line_number: usize,
) -> Result<String, ImportParseError> {
    let unsupported = || {
        invalid_line(
            line_number,
            format!("unsupported currency code {trimmed:?}"),
        )
    };
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        let numeric: u32 = trimmed.parse().map_err(|_| unsupported())?;
        return numeric_currency_code(numeric)
            .map(str::to_string)
            .ok_or_else(unsupported);
    }
    let upper = trimmed.to_ascii_uppercase();
    if SUPPORTED_CURRENCY_CODES.contains(&upper.as_str()) {
        Ok(upper)
    } else {
        Err(unsupported())
    }
}

/// Rejects a value longer than `max_len` characters with a specific,
/// line-numbered error — the domain-level mirror of a
/// `staged_payment_candidates` text-column check constraint, checked
/// before the database ever sees the value (see the `MAX_LEN` constants
/// above).
fn ensure_len(
    value: &str,
    max_len: usize,
    field_name: &str,
    line_number: usize,
) -> Result<(), ImportParseError> {
    if value.chars().count() > max_len {
        Err(invalid_line(
            line_number,
            format!("{field_name} is longer than {max_len} characters"),
        ))
    } else {
        Ok(())
    }
}

/// A trimmed optional text field: `None` for blank/whitespace-only,
/// otherwise the trimmed value — rejected outright if it exceeds
/// `max_len` (see [`ensure_len`]).
fn optional_text(
    raw: &str,
    max_len: usize,
    field_name: &str,
    line_number: usize,
) -> Result<Option<String>, ImportParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    ensure_len(trimmed, max_len, field_name, line_number)?;
    Ok(Some(trimmed.to_string()))
}

/// A fixed-width numeric symbol field (variable/constant/specific
/// symbol): parses as a plain integer to drop the field's own
/// leading-zero padding (Czech banking convention already writes these
/// without it — a variable symbol a tenant actually typed as "2024001"
/// comes back as literally that, not "0002024001"), then `None` for a
/// value of exactly zero, which is ABO's own convention for "not
/// provided" on these fields. Rejected outright if the resulting digit
/// string exceeds `max_len` (see [`ensure_len`]) — `u64::MAX` is 20
/// digits, which fits `VARIABLE_SYMBOL_MAX_LEN`/`SPECIFIC_SYMBOL_MAX_LEN`
/// exactly but overflows `CONSTANT_SYMBOL_MAX_LEN`'s tighter 10-digit
/// bound, so this check is not merely defensive for that field.
fn numeric_symbol(
    raw: &str,
    max_len: usize,
    field_name: &str,
    line_number: usize,
) -> Result<Option<String>, ImportParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let value: u64 = trimmed.parse().map_err(|_| {
        invalid_line(
            line_number,
            format!("{field_name} {trimmed:?} is not numeric"),
        )
    })?;
    if value == 0 {
        return Ok(None);
    }
    let text = value.to_string();
    ensure_len(&text, max_len, field_name, line_number)?;
    Ok(Some(text))
}

/// `line[start..end]`, sliced by *character* position, not byte
/// position — ABO is a single-byte-per-character encoding (Windows-1250)
/// on the wire, but by the time this function runs the caller has
/// already decoded it into a Rust `String`, where a Czech diacritic
/// (č, ř, š, ž, …) is a multi-byte UTF-8 sequence. Byte-slicing a
/// decoded line at the spec's own character offsets would silently
/// misalign every field after the first diacritic; char-slicing never
/// does, since one Windows-1250 byte is always exactly one Unicode
/// scalar value.
fn char_slice(
    line: &[char],
    start: usize,
    end: usize,
    line_number: usize,
) -> Result<String, ImportParseError> {
    if end > line.len() {
        return Err(invalid_line(
            line_number,
            format!(
                "line is only {} characters, expected at least {end}",
                line.len()
            ),
        ));
    }
    Ok(line[start..end].iter().collect())
}

fn parse_ddmmyy(raw: &str, line_number: usize) -> Result<NaiveDate, ImportParseError> {
    let trimmed = raw.trim();
    if trimmed.len() != 6 || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid_line(
            line_number,
            format!("{trimmed:?} is not a DDMMYY date"),
        ));
    }
    let day: u32 = trimmed[0..2].parse().unwrap();
    let month: u32 = trimmed[2..4].parse().unwrap();
    let two_digit_year: i32 = trimmed[4..6].parse().unwrap();
    // ABO predates four-digit years entirely; every real statement this
    // format could plausibly describe falls within 1970-2069, the same
    // pivot many DDMMYY-style systems already use.
    let year = if two_digit_year < 70 {
        2000 + two_digit_year
    } else {
        1900 + two_digit_year
    };
    NaiveDate::from_ymd_opt(year, month, day).ok_or_else(|| {
        invalid_line(
            line_number,
            format!("{trimmed:?} is not a valid calendar date"),
        )
    })
}

/// Parses an ABO/GPC statement export into staged payment candidates.
/// Only `075` (transaction) lines are inspected; a `074` header line (or
/// any other line, including blank trailing lines) is ignored outright.
/// Of the `075` lines, only a plain credit (`value_code == 2`, "položka
/// ve prospěch účtu" — money arriving) becomes a candidate; a debit
/// (`1`) or either storno code (`4`/`5`) is recognized but skipped (see
/// this module's own doc comment for why).
pub fn parse_abo(content: &str) -> Result<ParsedStatement, ImportParseError> {
    let mut candidates = Vec::new();
    let mut skipped_count = 0usize;

    for (index, raw_line) in content.lines().enumerate() {
        let line_number = index + 1;
        let chars: Vec<char> = raw_line.chars().collect();
        if chars.len() < 3 {
            continue;
        }
        let record_type: String = chars[0..3].iter().collect();
        if record_type != "075" {
            continue;
        }

        // Read and check the value code first, before requiring the
        // line to be long enough for every other field — a debit/storno
        // line (see below) is safely skippable even if it's shorter
        // than a real credit line needs to be (e.g. trailing whitespace
        // trimmed by whatever produced the export), so it must never
        // hit a "line too short" error for fields it doesn't need.
        let value_code_raw = char_slice(&chars, 60, 61, line_number)?;
        let value_code: u32 = value_code_raw.trim().parse().map_err(|_| {
            invalid_line(
                line_number,
                format!("value code {value_code_raw:?} is not numeric"),
            )
        })?;
        if value_code != 2 {
            match value_code {
                // 1 = debit, 4 = storno debit, 5 = storno credit — none
                // of these represent plain incoming money.
                1 | 4 | 5 => {
                    skipped_count += 1;
                    continue;
                }
                // Anything else is a format mismatch this module has
                // no documented meaning for — failing loudly here is
                // this module's whole design philosophy (see its own
                // doc comment); silently treating an unrecognized code
                // as "just some other kind of skippable line" could
                // hide a real transaction behind a format this parser
                // simply doesn't understand yet.
                _ => {
                    return Err(invalid_line(
                        line_number,
                        format!("unrecognized value code {value_code}"),
                    ));
                }
            }
        }

        let external_account = char_slice(&chars, 19, 35, line_number)?;
        let item_identification = char_slice(&chars, 35, 48, line_number)?;
        let value_raw = char_slice(&chars, 48, 60, line_number)?;
        let variable_symbol_raw = char_slice(&chars, 61, 71, line_number)?;
        let bank_code_raw = char_slice(&chars, 73, 77, line_number)?;
        let constant_symbol_raw = char_slice(&chars, 77, 81, line_number)?;
        let specific_symbol_raw = char_slice(&chars, 81, 91, line_number)?;
        let client_name_raw = char_slice(&chars, 97, 117, line_number)?;
        let currency_raw = char_slice(&chars, 117, 122, line_number)?;
        let due_date_raw = char_slice(&chars, 122, 128, line_number)?;

        let amount_minor: i64 = value_raw.trim().parse().map_err(|_| {
            invalid_line(line_number, format!("amount {value_raw:?} is not numeric"))
        })?;
        if amount_minor <= 0 || amount_minor > MAX_AMOUNT_MINOR {
            return Err(invalid_line(
                line_number,
                format!("amount {amount_minor} is out of the supported range"),
            ));
        }

        let received_on = parse_ddmmyy(&due_date_raw, line_number)?;
        let currency_code = normalize_currency_code(&currency_raw, line_number)?;
        let counterparty_account = optional_text(
            &external_account,
            COUNTERPARTY_ACCOUNT_MAX_LEN,
            "counterparty account",
            line_number,
        )?;
        let counterparty_bank_code = optional_text(
            &bank_code_raw,
            COUNTERPARTY_BANK_CODE_MAX_LEN,
            "counterparty bank code",
            line_number,
        )?;
        let variable_symbol = numeric_symbol(
            &variable_symbol_raw,
            VARIABLE_SYMBOL_MAX_LEN,
            "variable symbol",
            line_number,
        )?;
        let constant_symbol = numeric_symbol(
            &constant_symbol_raw,
            CONSTANT_SYMBOL_MAX_LEN,
            "constant symbol",
            line_number,
        )?;
        let specific_symbol = numeric_symbol(
            &specific_symbol_raw,
            SPECIFIC_SYMBOL_MAX_LEN,
            "specific symbol",
            line_number,
        )?;
        let description = optional_text(
            &client_name_raw,
            DESCRIPTION_MAX_LEN,
            "description",
            line_number,
        )?;

        // Stable across re-uploads: every field that together identifies
        // this one real-world transaction, joined so two genuinely
        // different transactions on the same day for the same amount
        // (plausible — two tenants paying the same rent) essentially
        // never collide once the account/reference fields differ too.
        // Includes the record's own item-identification field (positions
        // 36-48, "identifikace položky") — without it, two same-day
        // same-amount credits to the same account with no variable/
        // specific symbol (a plain transfer with no reference at all,
        // not an unusual case) would otherwise collide and the second
        // would be silently dropped as a "duplicate" instead of staged.
        // This still isn't a bank-assigned globally-unique id the way
        // Fio's own "ID pohybu" is (see this module's own doc comment),
        // just a further-strengthened composite key.
        let source_identifier = format!(
            "abo:{}:{}:{}:{}:{}:{}:{}",
            external_account.trim(),
            item_identification.trim(),
            amount_minor,
            currency_code,
            variable_symbol.as_deref().unwrap_or(""),
            specific_symbol.as_deref().unwrap_or(""),
            received_on,
        );
        ensure_len(
            &source_identifier,
            SOURCE_IDENTIFIER_MAX_LEN,
            "source identifier",
            line_number,
        )?;

        candidates.push(ParsedCandidate {
            amount_minor,
            currency_code,
            received_on,
            counterparty_account,
            counterparty_bank_code,
            variable_symbol,
            constant_symbol,
            specific_symbol,
            description,
            source_identifier,
        });
    }

    if candidates.is_empty() && skipped_count == 0 {
        return Err(ImportParseError::NoTransactions);
    }

    Ok(ParsedStatement {
        candidates,
        skipped_count,
    })
}

/// Splits one semicolon-delimited CSV line into fields, honoring
/// double-quoted fields (so a "Zpráva pro příjemce"/"Komentář" value that
/// itself contains a `;` or a literal `"` — escaped as `""` inside the
/// quotes, the standard CSV convention — doesn't shift every later
/// column). Deliberately hand-rolled rather than pulling in a CSV crate:
/// this is the entire quoting rule Fio's export could plausibly produce,
/// and a dedicated crate would be a dependency to save writing one small,
/// directly-tested function.
fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(c);
            }
        } else if c == '"' && current.is_empty() {
            in_quotes = true;
        } else if c == ';' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    fields.push(current);
    fields
}

fn find_column(headers: &[String], name: &str) -> Option<usize> {
    headers.iter().position(|header| header.trim() == name)
}

/// A `DD.MM.YYYY` date, Fio's own documented date format for this export
/// — takes only the part before the first whitespace, in case a specific
/// export variant appends a time component this module has no use for.
fn parse_ddmmyyyy_dot(raw: &str, line_number: usize) -> Result<NaiveDate, ImportParseError> {
    let trimmed = raw.trim();
    let date_part = trimmed.split_whitespace().next().unwrap_or(trimmed);
    let parts: Vec<&str> = date_part.split('.').collect();
    let [day_raw, month_raw, year_raw] = parts.as_slice() else {
        return Err(invalid_line(
            line_number,
            format!("{trimmed:?} is not a DD.MM.YYYY date"),
        ));
    };
    let bad_date = || invalid_line(line_number, format!("{trimmed:?} is not a DD.MM.YYYY date"));
    let day: u32 = day_raw.parse().map_err(|_| bad_date())?;
    let month: u32 = month_raw.parse().map_err(|_| bad_date())?;
    let year: i32 = year_raw.parse().map_err(|_| bad_date())?;
    NaiveDate::from_ymd_opt(year, month, day).ok_or_else(|| {
        invalid_line(
            line_number,
            format!("{trimmed:?} is not a valid calendar date"),
        )
    })
}

/// Parses a decimal money string (accepts both `,` and `.` as the decimal
/// separator, per Czech typing/export conventions, and ignores internal
/// whitespace used as a thousands separator) into a signed integer count
/// of minor units — the same accepted shapes as the frontend's own
/// `parseMoneyToMinor` (`frontend/src/lib/money.ts`), just signed, since
/// Fio's own "Objem" column uses a plain minus sign for an outgoing line
/// rather than a separate debit/credit column the way ABO does.
fn parse_decimal_amount_to_minor(raw: &str, line_number: usize) -> Result<i64, ImportParseError> {
    let bad_amount = || {
        invalid_line(
            line_number,
            format!("amount {raw:?} is not a decimal number"),
        )
    };
    let condensed: String = raw.trim().chars().filter(|c| !c.is_whitespace()).collect();
    let normalized = condensed.replace(',', ".");
    let (sign, unsigned) = match normalized.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1i64, normalized.as_str()),
    };
    let mut parts = unsigned.splitn(2, '.');
    let whole = parts.next().unwrap_or("");
    let fractional = parts.next().unwrap_or("");
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || fractional.len() > 2
        || !fractional.chars().all(|c| c.is_ascii_digit())
    {
        return Err(bad_amount());
    }
    let padded_fractional = format!("{fractional:0<2}");
    let magnitude: i64 = format!("{whole}{padded_fractional}")
        .parse()
        .map_err(|_| bad_amount())?;
    Ok(sign * magnitude)
}

/// Parses a Fio banka CSV statement export into staged payment candidates.
/// Columns are located by their header name, not by a fixed position — a
/// Fio export lets the user choose which columns to include, so treating
/// this like ABO's own fixed layout would break on any export that
/// doesn't happen to select every column in this module's preferred
/// order. `ID pohybu`, `Datum`, `Objem`, and `Měna` are required (see
/// [`require_currency_code`] for why currency isn't allowed to default
/// the way it does for ABO); every other column this module reads
/// (`Protiúčet`, `Kód banky`, `VS`, `KS`, `SS`, `Zpráva pro příjemce`,
/// `Komentář`) is optional, and a missing optional column behaves
/// exactly like a present-but-blank one.
/// A negative `Objem` (an outgoing line) is recognized but skipped, the
/// same "only incoming money becomes a candidate" rule [`parse_abo`]
/// follows — see this module's own doc comment for why.
pub fn parse_fio_csv(content: &str) -> Result<ParsedStatement, ImportParseError> {
    let content = content.strip_prefix('\u{FEFF}').unwrap_or(content);

    // Scans forward for the first line that looks like the real header —
    // one containing at least one of the three required column names —
    // rather than assuming line 1 always is it. Some Fio export variants
    // (e.g. the API's own CSV export) prepend an account/period summary
    // block (`accountId;...`, `bankId;...`, `dateStart;...`, one field
    // per line) before the actual column-header row; blindly treating
    // that as the header would misread every one of those lines' own
    // first field as "ID pohybu" and fail immediately. A line that
    // matches none of the three is assumed to be exactly that kind of
    // preamble and skipped; a line that matches at least one is treated
    // as the real header from here on, so a header genuinely missing one
    // of the other two still gets the specific "missing required column"
    // error below instead of a generic "no transactions" one.
    let mut header_line_number = None;
    let mut headers: Vec<String> = Vec::new();
    let mut data_start_index = 0usize;
    for (index, raw_line) in content.lines().enumerate() {
        if raw_line.trim().is_empty() {
            continue;
        }
        let candidate: Vec<String> = split_csv_line(raw_line)
            .into_iter()
            .map(|f| f.trim().to_string())
            .collect();
        let looks_like_header = ["ID pohybu", "Datum", "Objem"]
            .iter()
            .any(|name| find_column(&candidate, name).is_some());
        if looks_like_header {
            header_line_number = Some(index + 1);
            headers = candidate;
            data_start_index = index + 1;
            break;
        }
    }
    let header_line_number = header_line_number.ok_or(ImportParseError::NoTransactions)?;

    let id_index = find_column(&headers, "ID pohybu")
        .ok_or_else(|| invalid_line(header_line_number, "missing required column \"ID pohybu\""))?;
    let date_index = find_column(&headers, "Datum")
        .ok_or_else(|| invalid_line(header_line_number, "missing required column \"Datum\""))?;
    let amount_index = find_column(&headers, "Objem")
        .ok_or_else(|| invalid_line(header_line_number, "missing required column \"Objem\""))?;
    // Required, unlike ABO's own currency field — see
    // `require_currency_code`'s own doc comment for why a blank/missing
    // currency has no safe default for a modern, multi-currency-capable
    // export the way it does for ABO.
    let currency_index = find_column(&headers, "Měna")
        .ok_or_else(|| invalid_line(header_line_number, "missing required column \"Měna\""))?;
    let account_index = find_column(&headers, "Protiúčet");
    let bank_code_index = find_column(&headers, "Kód banky");
    let vs_index = find_column(&headers, "VS");
    let ks_index = find_column(&headers, "KS");
    let ss_index = find_column(&headers, "SS");
    let message_index = find_column(&headers, "Zpráva pro příjemce");
    let comment_index = find_column(&headers, "Komentář");

    let required_width = [id_index, date_index, amount_index, currency_index]
        .into_iter()
        .max()
        .unwrap_or(0)
        + 1;

    let mut candidates = Vec::new();
    let mut skipped_count = 0usize;

    for (index, raw_line) in content.lines().enumerate().skip(data_start_index) {
        let line_number = index + 1;
        if raw_line.trim().is_empty() {
            continue;
        }
        let fields = split_csv_line(raw_line);
        if fields.len() < required_width {
            return Err(invalid_line(
                line_number,
                format!(
                    "row has only {} column(s), expected at least {required_width}",
                    fields.len()
                ),
            ));
        }

        let get = |idx: Option<usize>| -> &str {
            idx.and_then(|i| fields.get(i))
                .map(String::as_str)
                .unwrap_or("")
        };

        let id_pohybu = fields[id_index].trim();
        if id_pohybu.is_empty() {
            return Err(invalid_line(line_number, "\"ID pohybu\" is empty"));
        }

        let amount_minor = parse_decimal_amount_to_minor(&fields[amount_index], line_number)?;
        if amount_minor < 0 {
            // An outgoing line — see this function's own doc comment.
            skipped_count += 1;
            continue;
        }
        if amount_minor == 0 || amount_minor > MAX_AMOUNT_MINOR {
            return Err(invalid_line(
                line_number,
                format!("amount {amount_minor} is out of the supported range"),
            ));
        }

        let received_on = parse_ddmmyyyy_dot(&fields[date_index], line_number)?;
        let currency_code = require_currency_code(&fields[currency_index], line_number)?;
        let counterparty_account = optional_text(
            get(account_index),
            COUNTERPARTY_ACCOUNT_MAX_LEN,
            "counterparty account",
            line_number,
        )?;
        let counterparty_bank_code = optional_text(
            get(bank_code_index),
            COUNTERPARTY_BANK_CODE_MAX_LEN,
            "counterparty bank code",
            line_number,
        )?;
        let variable_symbol = numeric_symbol(
            get(vs_index),
            VARIABLE_SYMBOL_MAX_LEN,
            "variable symbol",
            line_number,
        )?;
        let constant_symbol = numeric_symbol(
            get(ks_index),
            CONSTANT_SYMBOL_MAX_LEN,
            "constant symbol",
            line_number,
        )?;
        let specific_symbol = numeric_symbol(
            get(ss_index),
            SPECIFIC_SYMBOL_MAX_LEN,
            "specific symbol",
            line_number,
        )?;
        let description = match optional_text(
            get(message_index),
            DESCRIPTION_MAX_LEN,
            "description",
            line_number,
        )? {
            Some(text) => Some(text),
            None => optional_text(
                get(comment_index),
                DESCRIPTION_MAX_LEN,
                "description",
                line_number,
            )?,
        };

        // "ID pohybu" is Fio's own globally-unique transaction id — see
        // this module's top-level doc comment for why that makes
        // deduplication exact here, unlike ABO's composite key.
        let source_identifier = format!("fio:{id_pohybu}");
        ensure_len(
            &source_identifier,
            SOURCE_IDENTIFIER_MAX_LEN,
            "source identifier",
            line_number,
        )?;

        candidates.push(ParsedCandidate {
            amount_minor,
            currency_code,
            received_on,
            counterparty_account,
            counterparty_bank_code,
            variable_symbol,
            constant_symbol,
            specific_symbol,
            description,
            source_identifier,
        });
    }

    if candidates.is_empty() && skipped_count == 0 {
        return Err(ImportParseError::NoTransactions);
    }

    Ok(ParsedStatement {
        candidates,
        skipped_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds one syntactically valid `075` line for the tests below —
    /// real ABO lines are longer (padded with additional AV description
    /// fields past position 128), but every field this parser actually
    /// reads fits within the first 128 characters, and the parser
    /// accepts a line at least that long rather than requiring an exact
    /// total length (see `char_slice`'s own doc comment).
    #[allow(clippy::too_many_arguments)]
    fn abo_line(
        external_account: &str,
        value: &str,
        value_code: &str,
        variable_symbol: &str,
        bank_code: &str,
        constant_symbol: &str,
        specific_symbol: &str,
        client_name: &str,
        currency: &str,
        due_date: &str,
    ) -> String {
        format!(
            "075{own:16}{ext:16}{record:13}{value:0>12}{code}{vs:0>10}{filler:2}{bank:4}{ks:0>4}{ss:0>10}{gap:6}{name:20}{currency:5}{date:6}",
            own = "1234567890123456",
            ext = external_account,
            record = "0000000000001",
            value = value,
            code = value_code,
            vs = variable_symbol,
            filler = "",
            bank = bank_code,
            ks = constant_symbol,
            ss = specific_symbol,
            gap = "",
            name = client_name,
            currency = currency,
            date = due_date,
        )
    }

    #[test]
    fn parses_a_plain_credit_line_into_a_candidate() {
        let line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "2027001",
            "0800",
            "308",
            "",
            "Jan Novak",
            "",
            "150327",
        );
        let result = parse_abo(&line).unwrap();
        assert_eq!(result.candidates.len(), 1);
        assert_eq!(result.skipped_count, 0);
        let candidate = &result.candidates[0];
        assert_eq!(candidate.amount_minor, 145_000_000);
        assert_eq!(candidate.currency_code, "CZK");
        assert_eq!(
            candidate.received_on,
            NaiveDate::from_ymd_opt(2027, 3, 15).unwrap()
        );
        assert_eq!(candidate.variable_symbol, Some("2027001".to_string()));
        assert_eq!(candidate.constant_symbol, Some("308".to_string()));
        assert_eq!(candidate.specific_symbol, None);
        assert_eq!(
            candidate.counterparty_account,
            Some("9876543210123456".to_string())
        );
        assert_eq!(candidate.counterparty_bank_code, Some("0800".to_string()));
        assert_eq!(candidate.description, Some("Jan Novak".to_string()));
    }

    #[test]
    fn skips_a_debit_line_without_erroring() {
        let line = abo_line(
            "9876543210123456",
            "50000",
            "1",
            "",
            "0800",
            "",
            "",
            "",
            "",
            "150327",
        );
        let result = parse_abo(&line).unwrap();
        assert!(result.candidates.is_empty());
        assert_eq!(result.skipped_count, 1);
    }

    #[test]
    fn skips_storno_lines() {
        for code in ["4", "5"] {
            let line = abo_line(
                "9876543210123456",
                "50000",
                code,
                "",
                "0800",
                "",
                "",
                "",
                "",
                "150327",
            );
            let result = parse_abo(&line).unwrap();
            assert!(result.candidates.is_empty());
            assert_eq!(result.skipped_count, 1);
        }
    }

    #[test]
    fn rejects_an_unrecognized_value_code_instead_of_silently_skipping_it() {
        // Only 1 (debit), 4 (storno debit), and 5 (storno credit) are
        // documented non-credit codes — anything else is a format
        // mismatch this module has no business guessing about.
        let line = abo_line(
            "9876543210123456",
            "50000",
            "9",
            "",
            "0800",
            "",
            "",
            "",
            "",
            "150327",
        );
        let errors = parse_abo(&line).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 1, .. }
        ));
    }

    #[test]
    fn ignores_a_074_header_line_and_blank_lines() {
        let header = "074".to_string() + &" ".repeat(125);
        let content = format!("{header}\n\n");
        let errors = parse_abo(&content).unwrap_err();
        assert_eq!(errors, ImportParseError::NoTransactions);
    }

    #[test]
    fn rejects_a_line_too_short_to_contain_every_field() {
        let errors = parse_abo("075123").unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 1, .. }
        ));
    }

    #[test]
    fn rejects_an_unparseable_amount() {
        let mut line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "",
            "0800",
            "",
            "",
            "",
            "",
            "150327",
        );
        // Corrupt the amount field with a non-digit character.
        line.replace_range(48..49, "X");
        let errors = parse_abo(&line).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 1, .. }
        ));
    }

    #[test]
    fn rejects_an_invalid_calendar_date() {
        let line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "",
            "0800",
            "",
            "",
            "",
            "",
            "329927",
        );
        let errors = parse_abo(&line).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 1, .. }
        ));
    }

    #[test]
    fn rejects_an_unsupported_currency() {
        let line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "",
            "0800",
            "",
            "",
            "",
            "GBP",
            "150327",
        );
        let errors = parse_abo(&line).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 1, .. }
        ));
    }

    #[test]
    fn a_diacritic_in_the_client_name_does_not_shift_later_fields() {
        // The client-name field sits before the currency/date fields —
        // if this parser byte-sliced instead of char-slicing, a
        // multi-byte diacritic here would misalign both of them.
        let line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "",
            "0800",
            "",
            "",
            "Přemysl Novák",
            "",
            "150327",
        );
        let result = parse_abo(&line).unwrap();
        assert_eq!(
            result.candidates[0].received_on,
            NaiveDate::from_ymd_opt(2027, 3, 15).unwrap()
        );
        assert_eq!(
            result.candidates[0].description,
            Some("Přemysl Novák".to_string())
        );
    }

    #[test]
    fn treats_a_blank_currency_field_as_czk() {
        let line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "",
            "0800",
            "",
            "",
            "",
            "",
            "150327",
        );
        let result = parse_abo(&line).unwrap();
        assert_eq!(result.candidates[0].currency_code, "CZK");
    }

    #[test]
    fn source_identifier_is_stable_across_reparsing_the_same_line() {
        let line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "2027001",
            "0800",
            "",
            "",
            "",
            "",
            "150327",
        );
        let first = parse_abo(&line).unwrap();
        let second = parse_abo(&line).unwrap();
        assert_eq!(
            first.candidates[0].source_identifier,
            second.candidates[0].source_identifier
        );
    }

    #[test]
    fn two_different_dates_produce_different_source_identifiers() {
        let line_a = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "2027001",
            "0800",
            "",
            "",
            "",
            "",
            "150327",
        );
        let line_b = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "2027001",
            "0800",
            "",
            "",
            "",
            "",
            "160327",
        );
        let a = parse_abo(&line_a).unwrap();
        let b = parse_abo(&line_b).unwrap();
        assert_ne!(
            a.candidates[0].source_identifier,
            b.candidates[0].source_identifier
        );
    }

    #[test]
    fn an_empty_file_has_no_transactions() {
        let errors = parse_abo("").unwrap_err();
        assert_eq!(errors, ImportParseError::NoTransactions);
    }

    const FIO_HEADER: &str =
        "ID pohybu;Datum;Objem;Měna;Protiúčet;Kód banky;VS;KS;SS;Zpráva pro příjemce;Komentář";

    #[allow(clippy::too_many_arguments)]
    fn fio_row(
        id: &str,
        date: &str,
        amount: &str,
        currency: &str,
        account: &str,
        bank_code: &str,
        vs: &str,
        ks: &str,
        ss: &str,
        message: &str,
        comment: &str,
    ) -> String {
        format!("{id};{date};{amount};{currency};{account};{bank_code};{vs};{ks};{ss};{message};{comment}")
    }

    #[test]
    fn parses_a_plain_fio_csv_credit_row_into_a_candidate() {
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row(
                "12345678901",
                "15.03.2027",
                "1450,00",
                "CZK",
                "9876543210",
                "0800",
                "2027001",
                "308",
                "",
                "Najem byt 5",
                ""
            )
        );
        let result = parse_fio_csv(&content).unwrap();
        assert_eq!(result.candidates.len(), 1);
        assert_eq!(result.skipped_count, 0);
        let candidate = &result.candidates[0];
        assert_eq!(candidate.amount_minor, 145_000);
        assert_eq!(candidate.currency_code, "CZK");
        assert_eq!(
            candidate.received_on,
            NaiveDate::from_ymd_opt(2027, 3, 15).unwrap()
        );
        assert_eq!(
            candidate.counterparty_account,
            Some("9876543210".to_string())
        );
        assert_eq!(candidate.counterparty_bank_code, Some("0800".to_string()));
        assert_eq!(candidate.variable_symbol, Some("2027001".to_string()));
        assert_eq!(candidate.constant_symbol, Some("308".to_string()));
        assert_eq!(candidate.specific_symbol, None);
        assert_eq!(candidate.description, Some("Najem byt 5".to_string()));
        assert_eq!(candidate.source_identifier, "fio:12345678901");
    }

    #[test]
    fn skips_a_negative_objem_without_erroring() {
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row(
                "1",
                "15.03.2027",
                "-500,00",
                "CZK",
                "",
                "",
                "",
                "",
                "",
                "",
                ""
            )
        );
        let result = parse_fio_csv(&content).unwrap();
        assert!(result.candidates.is_empty());
        assert_eq!(result.skipped_count, 1);
    }

    #[test]
    fn column_order_does_not_matter() {
        let header = "Datum;Objem;ID pohybu;Měna";
        let row = "15.03.2027;1450,00;12345678901;CZK";
        let content = format!("{header}\n{row}");
        let result = parse_fio_csv(&content).unwrap();
        assert_eq!(result.candidates.len(), 1);
        assert_eq!(result.candidates[0].amount_minor, 145_000);
        assert_eq!(result.candidates[0].source_identifier, "fio:12345678901");
    }

    #[test]
    fn missing_a_required_column_is_rejected() {
        let content = "ID pohybu;Datum\n12345678901;15.03.2027";
        let errors = parse_fio_csv(content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 1, .. }
        ));
    }

    #[test]
    fn a_row_with_too_few_columns_is_rejected() {
        let content = format!("{FIO_HEADER}\n12345678901;15.03.2027");
        let errors = parse_fio_csv(&content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 2, .. }
        ));
    }

    #[test]
    fn rejects_a_blank_fio_currency_field() {
        // Unlike ABO, a blank `Měna` has no safe default here — Fio's
        // export is a modern format whose account could just as easily
        // hold EUR/USD, so guessing CZK could misprice every candidate.
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row("1", "15.03.2027", "1450,00", "", "", "", "", "", "", "", "")
        );
        let errors = parse_fio_csv(&content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 2, .. }
        ));
    }

    #[test]
    fn rejects_a_fio_header_missing_the_currency_column() {
        let content = "ID pohybu;Datum;Objem\n1;15.03.2027;1450,00";
        let errors = parse_fio_csv(content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 1, .. }
        ));
    }

    #[test]
    fn parses_a_dot_decimal_amount_as_well_as_a_comma_one() {
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row(
                "1",
                "15.03.2027",
                "1450.5",
                "CZK",
                "",
                "",
                "",
                "",
                "",
                "",
                ""
            )
        );
        let result = parse_fio_csv(&content).unwrap();
        assert_eq!(result.candidates[0].amount_minor, 145_050);
    }

    #[test]
    fn falls_back_to_komentar_when_the_message_column_is_blank() {
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row(
                "1",
                "15.03.2027",
                "1450,00",
                "CZK",
                "",
                "",
                "",
                "",
                "",
                "",
                "Rezervni komentar"
            )
        );
        let result = parse_fio_csv(&content).unwrap();
        assert_eq!(
            result.candidates[0].description,
            Some("Rezervni komentar".to_string())
        );
    }

    #[test]
    fn a_quoted_field_containing_a_semicolon_does_not_shift_later_columns() {
        let content = format!("{FIO_HEADER}\n1;15.03.2027;1450,00;CZK;;;;;;\"Za byt; ulice 5\";");
        let result = parse_fio_csv(&content).unwrap();
        assert_eq!(
            result.candidates[0].description,
            Some("Za byt; ulice 5".to_string())
        );
    }

    #[test]
    fn a_leading_byte_order_mark_is_stripped_before_reading_the_header() {
        let content = format!(
            "\u{FEFF}{FIO_HEADER}\n{}",
            fio_row(
                "1",
                "15.03.2027",
                "1450,00",
                "CZK",
                "",
                "",
                "",
                "",
                "",
                "",
                ""
            )
        );
        let result = parse_fio_csv(&content).unwrap();
        assert_eq!(result.candidates.len(), 1);
    }

    #[test]
    fn a_zero_amount_row_is_rejected() {
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row("1", "15.03.2027", "0,00", "CZK", "", "", "", "", "", "", "")
        );
        let errors = parse_fio_csv(&content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 2, .. }
        ));
    }

    #[test]
    fn an_unparseable_amount_is_rejected() {
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row("1", "15.03.2027", "abc", "CZK", "", "", "", "", "", "", "")
        );
        let errors = parse_fio_csv(&content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 2, .. }
        ));
    }

    #[test]
    fn an_invalid_calendar_date_is_rejected() {
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row(
                "1",
                "32.13.2027",
                "1450,00",
                "CZK",
                "",
                "",
                "",
                "",
                "",
                "",
                ""
            )
        );
        let errors = parse_fio_csv(&content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 2, .. }
        ));
    }

    #[test]
    fn an_empty_fio_csv_file_has_no_transactions() {
        let errors = parse_fio_csv("").unwrap_err();
        assert_eq!(errors, ImportParseError::NoTransactions);
    }

    #[test]
    fn fio_source_identifier_is_stable_across_reparsing() {
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row(
                "999",
                "15.03.2027",
                "1450,00",
                "CZK",
                "",
                "",
                "",
                "",
                "",
                "",
                ""
            )
        );
        let first = parse_fio_csv(&content).unwrap();
        let second = parse_fio_csv(&content).unwrap();
        assert_eq!(
            first.candidates[0].source_identifier,
            second.candidates[0].source_identifier
        );
    }

    #[test]
    fn accepts_abos_own_numeric_currency_code_for_czk() {
        // ABO's currency field is the ISO 4217 *numeric* code, not the
        // alphabetic one — a real statement whose currency field isn't
        // blank would have failed outright without this.
        let line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "",
            "0800",
            "",
            "",
            "",
            "00203",
            "150327",
        );
        let result = parse_abo(&line).unwrap();
        assert_eq!(result.candidates[0].currency_code, "CZK");
    }

    #[test]
    fn accepts_abos_own_numeric_currency_code_for_eur() {
        let line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "",
            "0800",
            "",
            "",
            "",
            "00978",
            "150327",
        );
        let result = parse_abo(&line).unwrap();
        assert_eq!(result.candidates[0].currency_code, "EUR");
    }

    #[test]
    fn rejects_an_unsupported_numeric_currency_code() {
        // 392 is ISO 4217 numeric for JPY, which this codebase doesn't
        // support (see `SUPPORTED_CURRENCY_CODES`).
        let line = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "",
            "0800",
            "",
            "",
            "",
            "00392",
            "150327",
        );
        let errors = parse_abo(&line).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 1, .. }
        ));
    }

    #[test]
    fn a_different_item_identification_number_produces_a_different_source_identifier() {
        // Two lines identical in every field this module used to key on
        // (account, amount, currency, no VS/SS, same date) — a plain
        // transfer with no reference at all is common, not a contrived
        // edge case. Only the record's own item-identification number
        // (positions 36-48) differs, proving the dedup key no longer
        // collides on this realistic case.
        let mut line_a = abo_line(
            "9876543210123456",
            "145000000",
            "2",
            "",
            "0800",
            "",
            "",
            "",
            "",
            "150327",
        );
        let mut line_b = line_a.clone();
        line_a.replace_range(35..48, "0000000000001");
        line_b.replace_range(35..48, "0000000000002");
        let a = parse_abo(&line_a).unwrap();
        let b = parse_abo(&line_b).unwrap();
        assert_ne!(
            a.candidates[0].source_identifier,
            b.candidates[0].source_identifier
        );
    }

    #[test]
    fn a_short_debit_line_is_skipped_without_erroring_on_fields_it_does_not_need() {
        // Long enough to read the value code (needs 61 characters) but
        // far short of the 128 a real credit line needs — proves a
        // debit/storno line is skipped before the parser ever requires
        // fields it doesn't need to make that decision.
        let mut short_line = "0".repeat(70);
        short_line.replace_range(0..3, "075");
        short_line.replace_range(60..61, "1"); // 1 = debit
        let result = parse_abo(&short_line).unwrap();
        assert!(result.candidates.is_empty());
        assert_eq!(result.skipped_count, 1);
    }

    #[test]
    fn rejects_a_counterparty_account_longer_than_the_database_allows() {
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row(
                "1",
                "15.03.2027",
                "1450,00",
                "CZK",
                &"1".repeat(COUNTERPARTY_ACCOUNT_MAX_LEN + 1),
                "",
                "",
                "",
                "",
                "",
                "",
            )
        );
        let errors = parse_fio_csv(&content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 2, .. }
        ));
    }

    #[test]
    fn rejects_a_bank_code_longer_than_the_database_allows() {
        // A foreign BIC/SWIFT code (e.g. a foreign incoming payment) can
        // easily exceed the 10-character bound this codebase's own
        // `counterparty_bank_code` column allows.
        let content = format!(
            "{FIO_HEADER}\n{}",
            fio_row(
                "1",
                "15.03.2027",
                "1450,00",
                "CZK",
                "",
                "GIBACZPXXXX",
                "",
                "",
                "",
                "",
                "",
            )
        );
        let errors = parse_fio_csv(&content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 2, .. }
        ));
    }

    #[test]
    fn a_preamble_before_the_real_header_is_skipped() {
        // Some Fio export variants prepend an account/period summary
        // block before the real column-header row — none of those
        // preamble lines' own field names should ever be mistaken for
        // the header.
        let preamble =
            "accountId;2200000001\nbankId;2010\ncurrency;CZK\niban;CZ0000000000000000000000\n";
        let content = format!(
            "{preamble}{FIO_HEADER}\n{}",
            fio_row(
                "1",
                "15.03.2027",
                "1450,00",
                "CZK",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
            )
        );
        let result = parse_fio_csv(&content).unwrap();
        assert_eq!(result.candidates.len(), 1);
        assert_eq!(result.candidates[0].amount_minor, 145_000);
    }

    #[test]
    fn a_header_missing_one_required_column_after_a_preamble_still_names_it() {
        // A header found after skipping preamble lines that's missing
        // one of the three required columns must still get the specific
        // "missing required column" error, not a generic "no
        // transactions" one from the preamble-skipping loop.
        let content = "accountId;2200000001\nID pohybu;Datum\n12345678901;15.03.2027";
        let errors = parse_fio_csv(content).unwrap_err();
        assert!(matches!(
            errors,
            ImportParseError::InvalidLine { line_number: 2, .. }
        ));
    }
}
