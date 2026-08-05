//! Shared string-validation helpers and the field-error type used by
//! [`crate::property`] and [`crate::unit`] input validation.
//!
//! [`FieldError`] is part of the public domain API (the `api` crate turns a
//! `Vec<FieldError>` into a `validation_failed` response) but the trimming
//! helpers below are internal plumbing only.

/// One field that failed validation. `field` matches the camelCase name of
/// the corresponding JSON request field so the frontend can map an error
/// back to the input that produced it without string-parsing `message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    pub field: String,
    pub code: &'static str,
    pub message: String,
}

impl FieldError {
    pub fn new(field: impl Into<String>, code: &'static str, message: impl Into<String>) -> Self {
        FieldError {
            field: field.into(),
            code,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RequiredFieldError {
    Empty,
    TooLong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TooLong;

/// Trim a required string field and enforce a maximum length. An
/// all-whitespace input is treated as empty, not as a value.
pub(crate) fn normalize_required(raw: &str, max_len: usize) -> Result<String, RequiredFieldError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(RequiredFieldError::Empty);
    }
    if trimmed.chars().count() > max_len {
        return Err(RequiredFieldError::TooLong);
    }
    Ok(trimmed.to_string())
}

/// Trim an optional string field. A blank (empty or all-whitespace) value
/// normalizes to `None` rather than being rejected — "absent" and "blank"
/// are the same thing for optional fields.
pub(crate) fn normalize_optional(
    raw: Option<&str>,
    max_len: usize,
) -> Result<Option<String>, TooLong> {
    match raw.map(str::trim) {
        None | Some("") => Ok(None),
        Some(trimmed) => {
            if trimmed.chars().count() > max_len {
                Err(TooLong)
            } else {
                Ok(Some(trimmed.to_string()))
            }
        }
    }
}

pub(crate) fn push_required(
    errors: &mut Vec<FieldError>,
    field: &str,
    raw: &str,
    max_len: usize,
) -> Option<String> {
    match normalize_required(raw, max_len) {
        Ok(value) => Some(value),
        Err(RequiredFieldError::Empty) => {
            errors.push(FieldError::new(
                field,
                "required",
                format!("{field} is required."),
            ));
            None
        }
        Err(RequiredFieldError::TooLong) => {
            errors.push(FieldError::new(
                field,
                "too_long",
                format!("{field} must be at most {max_len} characters."),
            ));
            None
        }
    }
}

pub(crate) fn push_optional(
    errors: &mut Vec<FieldError>,
    field: &str,
    raw: Option<&str>,
    max_len: usize,
) -> Option<Option<String>> {
    match normalize_optional(raw, max_len) {
        Ok(value) => Some(value),
        Err(TooLong) => {
            errors.push(FieldError::new(
                field,
                "too_long",
                format!("{field} must be at most {max_len} characters."),
            ));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_required_trims_and_rejects_blank() {
        assert_eq!(normalize_required("  Dům  ", 50).unwrap(), "Dům");
        assert_eq!(
            normalize_required("   ", 50).unwrap_err(),
            RequiredFieldError::Empty
        );
        assert_eq!(
            normalize_required("", 50).unwrap_err(),
            RequiredFieldError::Empty
        );
    }

    #[test]
    fn normalize_required_enforces_max_length() {
        let value = "a".repeat(51);
        assert_eq!(
            normalize_required(&value, 50).unwrap_err(),
            RequiredFieldError::TooLong
        );
        let value = "a".repeat(50);
        assert!(normalize_required(&value, 50).is_ok());
    }

    #[test]
    fn normalize_optional_treats_blank_as_absent() {
        assert_eq!(normalize_optional(None, 50).unwrap(), None);
        assert_eq!(normalize_optional(Some(""), 50).unwrap(), None);
        assert_eq!(normalize_optional(Some("   "), 50).unwrap(), None);
        assert_eq!(
            normalize_optional(Some("  Vchod B  "), 50).unwrap(),
            Some("Vchod B".to_string())
        );
    }

    #[test]
    fn normalize_optional_enforces_max_length() {
        let value = "a".repeat(51);
        assert!(normalize_optional(Some(&value), 50).is_err());
    }
}
