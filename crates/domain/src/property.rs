//! Property domain types and validation.
//!
//! A property represents a physical address or building managed by a
//! workspace. It is not itself a rentable space — see [`crate::unit`] for
//! the individually rentable units located at a property.

use std::fmt;
use std::str::FromStr;

use crate::validation::{push_optional, push_required, FieldError};

pub const NAME_MAX_LEN: usize = 200;
pub const STREET_MAX_LEN: usize = 200;
pub const HOUSE_NUMBER_MAX_LEN: usize = 20;
pub const ADDRESS_LINE_2_MAX_LEN: usize = 200;
pub const CITY_MAX_LEN: usize = 100;
pub const POSTAL_CODE_MAX_LEN: usize = 20;
pub const NOTE_MAX_LEN: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported property status")]
pub struct PropertyStatusParseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyStatus {
    Active,
    Archived,
}

impl PropertyStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            PropertyStatus::Active => "active",
            PropertyStatus::Archived => "archived",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, PropertyStatus::Active)
    }
}

impl fmt::Display for PropertyStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PropertyStatus {
    type Err = PropertyStatusParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "active" => Ok(PropertyStatus::Active),
            "archived" => Ok(PropertyStatus::Archived),
            _ => Err(PropertyStatusParseError),
        }
    }
}

/// Raw, unvalidated property fields as received from an API request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProperty {
    pub name: String,
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
    pub note: Option<String>,
}

/// A property's fields after validation: trimmed, length-checked, with the
/// country code normalized to uppercase and blank optional fields turned
/// into `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedProperty {
    pub name: String,
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
    pub note: Option<String>,
}

/// Validate and normalize a property's input fields.
///
/// This does not check address uniqueness — multiple properties may
/// legitimately share an address (e.g. separate units registered under
/// different internal names for the same building).
pub fn validate_new_property(input: NewProperty) -> Result<ValidatedProperty, Vec<FieldError>> {
    let mut errors = Vec::new();

    let name = push_required(&mut errors, "name", &input.name, NAME_MAX_LEN);
    let street = push_required(&mut errors, "street", &input.street, STREET_MAX_LEN);
    let house_number = push_required(
        &mut errors,
        "houseNumber",
        &input.house_number,
        HOUSE_NUMBER_MAX_LEN,
    );
    let address_line_2 = push_optional(
        &mut errors,
        "addressLine2",
        input.address_line_2.as_deref(),
        ADDRESS_LINE_2_MAX_LEN,
    );
    let city = push_required(&mut errors, "city", &input.city, CITY_MAX_LEN);
    let postal_code = push_required(
        &mut errors,
        "postalCode",
        &input.postal_code,
        POSTAL_CODE_MAX_LEN,
    );
    let country_code = push_country_code(&mut errors, &input.country_code);
    let note = push_optional(&mut errors, "note", input.note.as_deref(), NOTE_MAX_LEN);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedProperty {
        name: name.expect("validated above: errors is empty"),
        street: street.expect("validated above: errors is empty"),
        house_number: house_number.expect("validated above: errors is empty"),
        address_line_2: address_line_2.expect("validated above: errors is empty"),
        city: city.expect("validated above: errors is empty"),
        postal_code: postal_code.expect("validated above: errors is empty"),
        country_code: country_code.expect("validated above: errors is empty"),
        note: note.expect("validated above: errors is empty"),
    })
}

/// A country code is exactly two ASCII letters, normalized to uppercase
/// (ISO 3166-1 alpha-2 shape; not validated against the actual list of
/// assigned codes).
fn push_country_code(errors: &mut Vec<FieldError>, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        errors.push(FieldError::new(
            "countryCode",
            "required",
            "countryCode is required.",
        ));
        return None;
    }

    let upper = trimmed.to_ascii_uppercase();
    if upper.len() == 2 && upper.chars().all(|c| c.is_ascii_alphabetic()) {
        Some(upper)
    } else {
        errors.push(FieldError::new(
            "countryCode",
            "invalid_format",
            "countryCode must be exactly two ASCII letters.",
        ));
        None
    }
}

/// Render a single-line, human-readable address from a property's fields.
pub fn format_address(property: &ValidatedProperty) -> String {
    format_address_parts(
        &property.street,
        &property.house_number,
        property.address_line_2.as_deref(),
        &property.city,
        &property.postal_code,
        &property.country_code,
    )
}

/// Same as [`format_address`] but taking loose field references, so callers
/// that only have a persisted row (rather than a [`ValidatedProperty`]) can
/// reuse the same formatting.
pub fn format_address_parts(
    street: &str,
    house_number: &str,
    address_line_2: Option<&str>,
    city: &str,
    postal_code: &str,
    country_code: &str,
) -> String {
    let mut parts = vec![format!("{street} {house_number}")];
    if let Some(line2) = address_line_2 {
        parts.push(line2.to_string());
    }
    parts.push(format!("{postal_code} {city}"));
    if !country_code.eq_ignore_ascii_case("CZ") {
        parts.push(country_code.to_string());
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_input() -> NewProperty {
        NewProperty {
            name: "  Dům Křižíkova  ".to_string(),
            street: "Křižíkova".to_string(),
            house_number: "18".to_string(),
            address_line_2: None,
            city: "Praha".to_string(),
            postal_code: "18600".to_string(),
            country_code: "cz".to_string(),
            note: Some("   ".to_string()),
        }
    }

    #[test]
    fn round_trips_status_through_str() {
        for status in [PropertyStatus::Active, PropertyStatus::Archived] {
            assert_eq!(status.as_str().parse::<PropertyStatus>().unwrap(), status);
        }
    }

    #[test]
    fn rejects_unknown_status() {
        assert!("pending".parse::<PropertyStatus>().is_err());
    }

    #[test]
    fn serde_representation_matches_as_str() {
        for status in [PropertyStatus::Active, PropertyStatus::Archived] {
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json, format!("\"{}\"", status.as_str()));
        }
    }

    #[test]
    fn accepts_valid_input_and_normalizes_it() {
        let validated = validate_new_property(valid_input()).unwrap();
        assert_eq!(validated.name, "Dům Křižíkova");
        assert_eq!(validated.country_code, "CZ");
        assert_eq!(validated.note, None, "blank note normalizes to absent");
    }

    #[test]
    fn rejects_blank_required_fields() {
        let input = NewProperty {
            name: "   ".to_string(),
            street: "".to_string(),
            house_number: "18".to_string(),
            address_line_2: None,
            city: "Praha".to_string(),
            postal_code: "18600".to_string(),
            country_code: "CZ".to_string(),
            note: None,
        };
        let errors = validate_new_property(input).unwrap_err();
        let fields: Vec<&str> = errors.iter().map(|e| e.field.as_str()).collect();
        assert!(fields.contains(&"name"));
        assert!(fields.contains(&"street"));
    }

    #[test]
    fn rejects_name_over_max_length() {
        let mut input = valid_input();
        input.name = "a".repeat(NAME_MAX_LEN + 1);
        let errors = validate_new_property(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "name" && e.code == "too_long"));
    }

    #[test]
    fn normalizes_country_code_case() {
        let mut input = valid_input();
        input.country_code = "cz".to_string();
        let validated = validate_new_property(input).unwrap();
        assert_eq!(validated.country_code, "CZ");
    }

    #[test]
    fn rejects_country_code_of_wrong_length() {
        for bad in ["C", "CZE", "", "  "] {
            let mut input = valid_input();
            input.country_code = bad.to_string();
            let errors = validate_new_property(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "countryCode"));
        }
    }

    #[test]
    fn rejects_country_code_with_non_letters() {
        let mut input = valid_input();
        input.country_code = "C1".to_string();
        let errors = validate_new_property(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "countryCode" && e.code == "invalid_format"));
    }

    #[test]
    fn treats_blank_optional_fields_as_absent() {
        let mut input = valid_input();
        input.address_line_2 = Some("   ".to_string());
        let validated = validate_new_property(input).unwrap();
        assert_eq!(validated.address_line_2, None);
    }

    #[test]
    fn does_not_enforce_address_uniqueness() {
        // No such check exists in validate_new_property; two properties may
        // legitimately share an address. This test documents that intent.
        let a = validate_new_property(valid_input()).unwrap();
        let b = validate_new_property(valid_input()).unwrap();
        assert_eq!(a.street, b.street);
    }

    #[test]
    fn formats_address_for_czech_property() {
        let validated = validate_new_property(valid_input()).unwrap();
        assert_eq!(format_address(&validated), "Křižíkova 18, 18600 Praha");
    }

    #[test]
    fn formats_address_with_optional_line_2_and_foreign_country() {
        let mut input = valid_input();
        input.address_line_2 = Some("Vchod B, 2. patro".to_string());
        input.country_code = "sk".to_string();
        let validated = validate_new_property(input).unwrap();
        assert_eq!(
            format_address(&validated),
            "Křižíkova 18, Vchod B, 2. patro, 18600 Praha, SK"
        );
    }
}
