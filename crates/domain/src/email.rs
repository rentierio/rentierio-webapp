//! Email normalization and validation.
//!
//! This is the single place that decides what counts as a valid email
//! address and what its canonical stored form is. Every caller that needs
//! to compare or persist an email address (user provisioning, magic-link
//! requests) must go through [`normalize_email`] rather than reimplementing
//! trimming/lowercasing/validation itself — that's what keeps "does this
//! email match an existing user" consistent everywhere.
//!
//! Normalization is deliberately simple: trim surrounding whitespace, then
//! lowercase the entire address. Full case-sensitivity rules for the local
//! part are technically part of the SMTP spec, but in practice every
//! mainstream mail provider treats addresses case-insensitively, and a
//! practical lowercase normalization is documented in CLAUDE.md as
//! acceptable for this application. This does not perform Unicode NFC
//! normalization, so two addresses that are visually identical but encoded
//! with different Unicode forms are not guaranteed to normalize to the same
//! string — not a concern for the ASCII addresses this application expects
//! in practice.

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EmailError {
    #[error("email address must not be empty")]
    Empty,
    #[error("email address is not a valid address")]
    Malformed,
}

/// Trim, lowercase, and validate an email address, returning its canonical
/// normalized form.
///
/// This is intentionally not full RFC 5322 validation — just enough to
/// reject obviously malformed input (missing/multiple `@`, empty local or
/// domain part, leading/trailing dots on the domain) while staying
/// permissive about domains like `localhost` that development tooling
/// relies on.
/// Practical upper bound on total address length (RFC 5321's own limit),
/// applied so an unbounded input never flows unchanged into a database
/// column or a log line.
const MAX_EMAIL_LEN: usize = 254;
/// RFC 5321 §4.5.3.1.1: the local part (before `@`) must not exceed 64
/// octets.
const MAX_LOCAL_PART_LEN: usize = 64;

pub fn normalize_email(raw: &str) -> Result<String, EmailError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EmailError::Empty);
    }
    if trimmed.len() > MAX_EMAIL_LEN {
        return Err(EmailError::Malformed);
    }

    let normalized = trimmed.to_lowercase();

    if normalized.contains(char::is_whitespace) {
        return Err(EmailError::Malformed);
    }

    let mut parts = normalized.split('@');
    let (local, domain) = match (parts.next(), parts.next(), parts.next()) {
        (Some(local), Some(domain), None) if !local.is_empty() && !domain.is_empty() => {
            (local, domain)
        }
        _ => return Err(EmailError::Malformed),
    };

    if domain.starts_with('.') || domain.ends_with('.') || domain.contains("..") {
        return Err(EmailError::Malformed);
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return Err(EmailError::Malformed);
    }
    // RFC 5321 §4.5.3.1.1 caps the local part at 64 octets. Rejecting this
    // upfront turns a would-be silent, undeliverable magic-link send
    // (lettre's `Mailbox` parser enforces this same limit when the mailer
    // builds the outgoing message) into a clear provisioning-time error.
    if local.len() > MAX_LOCAL_PART_LEN {
        return Err(EmailError::Malformed);
    }

    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_surrounding_whitespace() {
        assert_eq!(
            normalize_email("  owner@example.com  ").unwrap(),
            "owner@example.com"
        );
        assert_eq!(
            normalize_email("\towner@example.com\n").unwrap(),
            "owner@example.com"
        );
    }

    #[test]
    fn lowercases_uppercase_letters() {
        assert_eq!(
            normalize_email("Owner@Example.COM").unwrap(),
            "owner@example.com"
        );
    }

    #[test]
    fn rejects_malformed_addresses() {
        for bad in [
            "",
            "   ",
            "missing-at-sign",
            "@example.com",
            "user@",
            "a@b@c",
            "us er@example.com",
            "user@.example.com",
            "user@example.com.",
            ".user@example.com",
            "user.@example.com",
            "user@exa..mple.com",
            "us..er@example.com",
        ] {
            assert!(
                normalize_email(bad).is_err(),
                "expected {bad:?} to be rejected"
            );
        }
    }

    #[test]
    fn repeated_provisioning_of_equivalent_addresses_normalizes_identically() {
        let variants = [
            "owner@example.com",
            "Owner@Example.com",
            "  owner@example.com  ",
            "OWNER@EXAMPLE.COM",
        ];
        let normalized: Vec<String> = variants
            .iter()
            .map(|v| normalize_email(v).unwrap())
            .collect();
        assert!(normalized.iter().all(|n| n == "owner@example.com"));
    }

    #[test]
    fn normalization_is_idempotent() {
        let once = normalize_email(" Owner@Example.com ").unwrap();
        let twice = normalize_email(&once).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn rejects_addresses_longer_than_the_practical_limit() {
        let long_local = "a".repeat(MAX_EMAIL_LEN);
        let too_long = format!("{long_local}@example.com");
        assert!(normalize_email(&too_long).is_err());
    }

    #[test]
    fn rejects_a_local_part_over_64_octets() {
        let local_65 = "a".repeat(65);
        assert!(normalize_email(&format!("{local_65}@example.com")).is_err());

        let local_64 = "a".repeat(64);
        assert!(normalize_email(&format!("{local_64}@example.com")).is_ok());
    }
}
