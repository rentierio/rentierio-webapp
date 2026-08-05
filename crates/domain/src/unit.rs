//! Rentable unit domain types and validation.
//!
//! A unit is an individually managed rentable space located at a property
//! (an apartment, a house, a room, a garage, a commercial space, ...). A
//! unit must never directly reference a current tenant — occupancy and
//! tenant history are modeled through rental contracts in a later phase
//! (`Person -> Rental contract -> Unit`), not as a column on this type.

use std::fmt;
use std::str::FromStr;

use crate::validation::{push_optional, push_required, FieldError};

pub const NAME_MAX_LEN: usize = 150;
pub const UNIT_NUMBER_MAX_LEN: usize = 20;
pub const FLOOR_LABEL_MAX_LEN: usize = 100;
pub const DISPOSITION_MAX_LEN: usize = 50;
pub const NOTE_MAX_LEN: usize = 2000;

pub const FLOOR_NUMBER_MIN: i32 = -20;
pub const FLOOR_NUMBER_MAX: i32 = 300;

pub const AREA_M2_MIN: f64 = 0.0;
pub const AREA_M2_MAX: f64 = 100_000.0;

/// Upper bound on how many units a single property-creation request may
/// include. The frontend wizard already enforces this as a UX constraint
/// (`MAX_WIZARD_UNIT_COUNT`); this is the authoritative copy, since the
/// wizard's Zod schema is UX-only.
pub const MAX_UNITS_PER_CREATE_REQUEST: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported unit status")]
pub struct UnitStatusParseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitStatus {
    Active,
    Archived,
}

impl UnitStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            UnitStatus::Active => "active",
            UnitStatus::Archived => "archived",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, UnitStatus::Active)
    }
}

impl fmt::Display for UnitStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for UnitStatus {
    type Err = UnitStatusParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "active" => Ok(UnitStatus::Active),
            "archived" => Ok(UnitStatus::Archived),
            _ => Err(UnitStatusParseError),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported unit type")]
pub struct UnitTypeParseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitType {
    Apartment,
    House,
    Room,
    Garage,
    Commercial,
    Other,
}

impl UnitType {
    pub fn as_str(self) -> &'static str {
        match self {
            UnitType::Apartment => "apartment",
            UnitType::House => "house",
            UnitType::Room => "room",
            UnitType::Garage => "garage",
            UnitType::Commercial => "commercial",
            UnitType::Other => "other",
        }
    }
}

impl fmt::Display for UnitType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for UnitType {
    type Err = UnitTypeParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "apartment" => Ok(UnitType::Apartment),
            "house" => Ok(UnitType::House),
            "room" => Ok(UnitType::Room),
            "garage" => Ok(UnitType::Garage),
            "commercial" => Ok(UnitType::Commercial),
            "other" => Ok(UnitType::Other),
            _ => Err(UnitTypeParseError),
        }
    }
}

/// Raw, unvalidated unit fields as received from an API request.
#[derive(Debug, Clone, PartialEq)]
pub struct NewUnit {
    pub name: String,
    pub unit_number: Option<String>,
    pub unit_type: String,
    pub floor_number: Option<i32>,
    pub floor_label: Option<String>,
    pub disposition: Option<String>,
    pub area_m2: Option<f64>,
    pub note: Option<String>,
}

/// A unit's fields after validation: trimmed, length-checked, with a parsed
/// [`UnitType`] and blank optional fields turned into `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedUnit {
    pub name: String,
    pub unit_number: Option<String>,
    pub unit_type: UnitType,
    pub floor_number: Option<i32>,
    pub floor_label: Option<String>,
    pub disposition: Option<String>,
    pub area_m2: Option<f64>,
    pub note: Option<String>,
}

/// Validate and normalize a single unit's input fields.
///
/// This does not check name uniqueness against sibling units — see
/// [`duplicate_active_name_indices`] for checking a batch, and the `db`
/// crate's unique index for the authoritative check against already
/// persisted units.
pub fn validate_new_unit(input: NewUnit) -> Result<ValidatedUnit, Vec<FieldError>> {
    let mut errors = Vec::new();

    let name = push_required(&mut errors, "name", &input.name, NAME_MAX_LEN);
    let unit_number = push_optional(
        &mut errors,
        "unitNumber",
        input.unit_number.as_deref(),
        UNIT_NUMBER_MAX_LEN,
    );
    let unit_type = push_unit_type(&mut errors, &input.unit_type);
    let floor_number = push_floor_number(&mut errors, input.floor_number);
    let floor_label = push_optional(
        &mut errors,
        "floorLabel",
        input.floor_label.as_deref(),
        FLOOR_LABEL_MAX_LEN,
    );
    let disposition = push_optional(
        &mut errors,
        "disposition",
        input.disposition.as_deref(),
        DISPOSITION_MAX_LEN,
    );
    let area_m2 = push_area_m2(&mut errors, input.area_m2);
    let note = push_optional(&mut errors, "note", input.note.as_deref(), NOTE_MAX_LEN);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedUnit {
        name: name.expect("validated above: errors is empty"),
        unit_number: unit_number.expect("validated above: errors is empty"),
        unit_type: unit_type.expect("validated above: errors is empty"),
        floor_number: floor_number.expect("validated above: errors is empty"),
        floor_label: floor_label.expect("validated above: errors is empty"),
        disposition: disposition.expect("validated above: errors is empty"),
        area_m2: area_m2.expect("validated above: errors is empty"),
        note: note.expect("validated above: errors is empty"),
    })
}

fn push_unit_type(errors: &mut Vec<FieldError>, raw: &str) -> Option<UnitType> {
    match raw.trim().parse::<UnitType>() {
        Ok(unit_type) => Some(unit_type),
        Err(_) => {
            errors.push(FieldError::new(
                "unitType",
                "invalid_choice",
                "unitType must be one of: apartment, house, room, garage, commercial, other.",
            ));
            None
        }
    }
}

fn push_floor_number(errors: &mut Vec<FieldError>, raw: Option<i32>) -> Option<Option<i32>> {
    match raw {
        None => Some(None),
        Some(value) if (FLOOR_NUMBER_MIN..=FLOOR_NUMBER_MAX).contains(&value) => Some(Some(value)),
        Some(_) => {
            errors.push(FieldError::new(
                "floorNumber",
                "out_of_range",
                format!("floorNumber must be between {FLOOR_NUMBER_MIN} and {FLOOR_NUMBER_MAX}."),
            ));
            None
        }
    }
}

fn push_area_m2(errors: &mut Vec<FieldError>, raw: Option<f64>) -> Option<Option<f64>> {
    match raw {
        None => Some(None),
        Some(value) if !value.is_finite() || value <= AREA_M2_MIN => {
            errors.push(FieldError::new(
                "areaM2",
                "out_of_range",
                "areaM2 must be a positive number.",
            ));
            None
        }
        Some(value) if value > AREA_M2_MAX => {
            errors.push(FieldError::new(
                "areaM2",
                "out_of_range",
                format!("areaM2 must be at most {AREA_M2_MAX}."),
            ));
            None
        }
        Some(value) => Some(Some(value)),
    }
}

/// Normalize a unit name for duplicate comparison: trimmed and
/// lowercased. Intended to approximate the database's
/// `lower(btrim(name))` unique index expression closely enough to catch
/// the vast majority of duplicates before a database round trip. The two
/// are not byte-for-byte identical for exotic inputs (`str::trim` strips
/// all Unicode whitespace where `btrim`'s default strips only spaces;
/// `to_lowercase` is full Unicode case folding where `lower()`'s behavior
/// is collation-dependent) — the database's unique index is the
/// authoritative check and rejects anything this pre-check misses.
pub fn normalize_unit_name_for_comparison(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Given a batch of already-validated units (e.g. a property wizard's
/// initial unit list), return the index of every unit whose normalized name
/// duplicates an earlier unit in the same batch. Used to reject duplicate
/// names within a single creation request before any database round trip.
pub fn duplicate_active_name_indices(units: &[ValidatedUnit]) -> Vec<usize> {
    let mut seen = std::collections::HashSet::new();
    let mut duplicates = Vec::new();
    for (index, unit) in units.iter().enumerate() {
        let normalized = normalize_unit_name_for_comparison(&unit.name);
        if !seen.insert(normalized) {
            duplicates.push(index);
        }
    }
    duplicates
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_input() -> NewUnit {
        NewUnit {
            name: "  Přízemí vlevo  ".to_string(),
            unit_number: Some("1".to_string()),
            unit_type: "apartment".to_string(),
            floor_number: Some(0),
            floor_label: Some("Přízemí".to_string()),
            disposition: Some("2+kk".to_string()),
            area_m2: Some(48.5),
            note: None,
        }
    }

    #[test]
    fn round_trips_status_through_str() {
        for status in [UnitStatus::Active, UnitStatus::Archived] {
            assert_eq!(status.as_str().parse::<UnitStatus>().unwrap(), status);
        }
    }

    #[test]
    fn round_trips_unit_type_through_str() {
        for unit_type in [
            UnitType::Apartment,
            UnitType::House,
            UnitType::Room,
            UnitType::Garage,
            UnitType::Commercial,
            UnitType::Other,
        ] {
            assert_eq!(unit_type.as_str().parse::<UnitType>().unwrap(), unit_type);
        }
    }

    #[test]
    fn rejects_unknown_unit_type() {
        assert!("tenant".parse::<UnitType>().is_err());
    }

    #[test]
    fn serde_representation_matches_as_str_for_status_and_type() {
        for status in [UnitStatus::Active, UnitStatus::Archived] {
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json, format!("\"{}\"", status.as_str()));
        }
        for unit_type in [UnitType::Apartment, UnitType::Garage, UnitType::Other] {
            let json = serde_json::to_string(&unit_type).unwrap();
            assert_eq!(json, format!("\"{}\"", unit_type.as_str()));
        }
    }

    #[test]
    fn accepts_valid_input_and_normalizes_it() {
        let validated = validate_new_unit(valid_input()).unwrap();
        assert_eq!(validated.name, "Přízemí vlevo");
        assert_eq!(validated.unit_type, UnitType::Apartment);
        assert_eq!(validated.floor_number, Some(0));
    }

    #[test]
    fn rejects_blank_name() {
        let mut input = valid_input();
        input.name = "   ".to_string();
        let errors = validate_new_unit(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "name" && e.code == "required"));
    }

    #[test]
    fn rejects_name_over_max_length() {
        let mut input = valid_input();
        input.name = "a".repeat(NAME_MAX_LEN + 1);
        let errors = validate_new_unit(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "name" && e.code == "too_long"));
    }

    #[test]
    fn rejects_invalid_unit_type() {
        let mut input = valid_input();
        input.unit_type = "castle".to_string();
        let errors = validate_new_unit(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "unitType"));
    }

    #[test]
    fn rejects_floor_number_out_of_range() {
        for bad in [FLOOR_NUMBER_MIN - 1, FLOOR_NUMBER_MAX + 1] {
            let mut input = valid_input();
            input.floor_number = Some(bad);
            let errors = validate_new_unit(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "floorNumber"));
        }
    }

    #[test]
    fn accepts_floor_number_boundaries() {
        for boundary in [FLOOR_NUMBER_MIN, FLOOR_NUMBER_MAX] {
            let mut input = valid_input();
            input.floor_number = Some(boundary);
            assert!(validate_new_unit(input).is_ok());
        }
    }

    #[test]
    fn rejects_non_positive_area() {
        for bad in [0.0, -5.0] {
            let mut input = valid_input();
            input.area_m2 = Some(bad);
            let errors = validate_new_unit(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "areaM2"));
        }
    }

    #[test]
    fn rejects_area_over_upper_bound() {
        let mut input = valid_input();
        input.area_m2 = Some(AREA_M2_MAX + 1.0);
        let errors = validate_new_unit(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "areaM2"));
    }

    #[test]
    fn treats_blank_optional_fields_as_absent() {
        let mut input = valid_input();
        input.unit_number = Some("  ".to_string());
        input.disposition = Some("".to_string());
        let validated = validate_new_unit(input).unwrap();
        assert_eq!(validated.unit_number, None);
        assert_eq!(validated.disposition, None);
    }

    #[test]
    fn finds_duplicate_names_within_a_batch_case_and_whitespace_insensitively() {
        let units = vec![
            validate_new_unit(valid_input()).unwrap(),
            validate_new_unit(NewUnit {
                name: "  PŘÍZEMÍ VLEVO  ".to_string(),
                ..valid_input()
            })
            .unwrap(),
            validate_new_unit(NewUnit {
                name: "Byt 2".to_string(),
                ..valid_input()
            })
            .unwrap(),
        ];
        assert_eq!(duplicate_active_name_indices(&units), vec![1]);
    }

    #[test]
    fn no_duplicates_reported_for_distinct_names() {
        let units = vec![
            validate_new_unit(NewUnit {
                name: "Byt 1".to_string(),
                ..valid_input()
            })
            .unwrap(),
            validate_new_unit(NewUnit {
                name: "Byt 2".to_string(),
                ..valid_input()
            })
            .unwrap(),
        ];
        assert!(duplicate_active_name_indices(&units).is_empty());
    }
}
