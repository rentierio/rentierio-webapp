//! Utility meter domain types and validation.
//!
//! A utility meter is a physical device (electricity, cold/hot water, gas,
//! heat, or a free-form custom type) attached to a property (a "main
//! meter") or, optionally, to one of that property's units (a
//! "sub-meter") — never directly to a tenant, the same rule
//! [`crate::unit`] already establishes for occupancy. Scope (which
//! property, and optionally which unit) is fixed at creation and never
//! changes afterward; there is no "move meter" operation.
//!
//! Meter readings, consumption, and replacement/rollover history are later,
//! focused phases (`.agents/roadmap.md`'s PR 5.3 onward) and are out of
//! scope here.

use std::fmt;
use std::str::FromStr;

use chrono::NaiveDate;

use crate::validation::{push_optional, push_required, FieldError};

pub const NAME_MAX_LEN: usize = 150;
pub const SERIAL_NUMBER_MAX_LEN: usize = 100;
pub const MEASUREMENT_UNIT_MAX_LEN: usize = 20;

pub const DECIMAL_PLACES_MIN: i16 = 0;
pub const DECIMAL_PLACES_MAX: i16 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported meter status")]
pub struct MeterStatusParseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeterStatus {
    Active,
    Archived,
}

impl MeterStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            MeterStatus::Active => "active",
            MeterStatus::Archived => "archived",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, MeterStatus::Active)
    }
}

impl fmt::Display for MeterStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MeterStatus {
    type Err = MeterStatusParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "active" => Ok(MeterStatus::Active),
            "archived" => Ok(MeterStatus::Archived),
            _ => Err(MeterStatusParseError),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported meter type")]
pub struct MeterTypeParseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeterType {
    Electricity,
    ColdWater,
    HotWater,
    Gas,
    Heat,
    Custom,
}

impl MeterType {
    pub fn as_str(self) -> &'static str {
        match self {
            MeterType::Electricity => "electricity",
            MeterType::ColdWater => "cold_water",
            MeterType::HotWater => "hot_water",
            MeterType::Gas => "gas",
            MeterType::Heat => "heat",
            MeterType::Custom => "custom",
        }
    }
}

impl fmt::Display for MeterType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MeterType {
    type Err = MeterTypeParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "electricity" => Ok(MeterType::Electricity),
            "cold_water" => Ok(MeterType::ColdWater),
            "hot_water" => Ok(MeterType::HotWater),
            "gas" => Ok(MeterType::Gas),
            "heat" => Ok(MeterType::Heat),
            "custom" => Ok(MeterType::Custom),
            _ => Err(MeterTypeParseError),
        }
    }
}

/// Raw, unvalidated utility meter fields as received from an API request.
/// Scope (`property_id`/`unit_id`) is not part of this type — it is
/// resolved and checked by the `db` layer from the request's route, never
/// taken as free-form client input (see this module's doc comment).
#[derive(Debug, Clone, PartialEq)]
pub struct NewUtilityMeter {
    pub meter_type: String,
    pub name: String,
    pub serial_number: Option<String>,
    pub measurement_unit: String,
    pub decimal_places: i16,
    pub installed_on: NaiveDate,
    pub removed_on: Option<NaiveDate>,
}

/// A utility meter's fields after validation: trimmed, length-checked, with
/// a parsed [`MeterType`] and blank optional fields turned into `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedUtilityMeter {
    pub meter_type: MeterType,
    pub name: String,
    pub serial_number: Option<String>,
    pub measurement_unit: String,
    pub decimal_places: i16,
    pub installed_on: NaiveDate,
    pub removed_on: Option<NaiveDate>,
}

/// Validate and normalize a single utility meter's input fields.
pub fn validate_new_utility_meter(
    input: NewUtilityMeter,
) -> Result<ValidatedUtilityMeter, Vec<FieldError>> {
    let mut errors = Vec::new();

    let meter_type = push_meter_type(&mut errors, &input.meter_type);
    let name = push_required(&mut errors, "name", &input.name, NAME_MAX_LEN);
    let serial_number = push_optional(
        &mut errors,
        "serialNumber",
        input.serial_number.as_deref(),
        SERIAL_NUMBER_MAX_LEN,
    );
    let measurement_unit = push_required(
        &mut errors,
        "measurementUnit",
        &input.measurement_unit,
        MEASUREMENT_UNIT_MAX_LEN,
    );
    let decimal_places = push_decimal_places(&mut errors, input.decimal_places);
    let removed_on = push_removed_on(&mut errors, input.installed_on, input.removed_on);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedUtilityMeter {
        meter_type: meter_type.expect("validated above: errors is empty"),
        name: name.expect("validated above: errors is empty"),
        serial_number: serial_number.expect("validated above: errors is empty"),
        measurement_unit: measurement_unit.expect("validated above: errors is empty"),
        decimal_places: decimal_places.expect("validated above: errors is empty"),
        installed_on: input.installed_on,
        removed_on: removed_on.expect("validated above: errors is empty"),
    })
}

/// The editable-fields subset of [`NewUtilityMeter`] for
/// `PATCH /meters/:meter_id`. Scope (`property_id`/`unit_id`) and
/// `meter_type` are immutable after creation — see this module's doc
/// comment — so they are not part of this type.
#[derive(Debug, Clone, PartialEq)]
pub struct UtilityMeterEdit {
    pub name: String,
    pub serial_number: Option<String>,
    pub measurement_unit: String,
    pub decimal_places: i16,
    pub installed_on: NaiveDate,
    pub removed_on: Option<NaiveDate>,
}

/// Validated, normalized form of [`UtilityMeterEdit`].
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedUtilityMeterEdit {
    pub name: String,
    pub serial_number: Option<String>,
    pub measurement_unit: String,
    pub decimal_places: i16,
    pub installed_on: NaiveDate,
    pub removed_on: Option<NaiveDate>,
}

pub fn validate_utility_meter_edit(
    input: UtilityMeterEdit,
) -> Result<ValidatedUtilityMeterEdit, Vec<FieldError>> {
    let mut errors = Vec::new();

    let name = push_required(&mut errors, "name", &input.name, NAME_MAX_LEN);
    let serial_number = push_optional(
        &mut errors,
        "serialNumber",
        input.serial_number.as_deref(),
        SERIAL_NUMBER_MAX_LEN,
    );
    let measurement_unit = push_required(
        &mut errors,
        "measurementUnit",
        &input.measurement_unit,
        MEASUREMENT_UNIT_MAX_LEN,
    );
    let decimal_places = push_decimal_places(&mut errors, input.decimal_places);
    let removed_on = push_removed_on(&mut errors, input.installed_on, input.removed_on);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedUtilityMeterEdit {
        name: name.expect("validated above: errors is empty"),
        serial_number: serial_number.expect("validated above: errors is empty"),
        measurement_unit: measurement_unit.expect("validated above: errors is empty"),
        decimal_places: decimal_places.expect("validated above: errors is empty"),
        installed_on: input.installed_on,
        removed_on: removed_on.expect("validated above: errors is empty"),
    })
}

fn push_meter_type(errors: &mut Vec<FieldError>, raw: &str) -> Option<MeterType> {
    match raw.trim().parse::<MeterType>() {
        Ok(meter_type) => Some(meter_type),
        Err(_) => {
            errors.push(FieldError::new(
                "meterType",
                "invalid_choice",
                "meterType must be one of: electricity, cold_water, hot_water, gas, heat, custom.",
            ));
            None
        }
    }
}

fn push_decimal_places(errors: &mut Vec<FieldError>, raw: i16) -> Option<i16> {
    if (DECIMAL_PLACES_MIN..=DECIMAL_PLACES_MAX).contains(&raw) {
        Some(raw)
    } else {
        errors.push(FieldError::new(
            "decimalPlaces",
            "out_of_range",
            format!("decimalPlaces must be between {DECIMAL_PLACES_MIN} and {DECIMAL_PLACES_MAX}."),
        ));
        None
    }
}

fn push_removed_on(
    errors: &mut Vec<FieldError>,
    installed_on: NaiveDate,
    removed_on: Option<NaiveDate>,
) -> Option<Option<NaiveDate>> {
    match removed_on {
        None => Some(None),
        Some(value) if value >= installed_on => Some(Some(value)),
        Some(_) => {
            errors.push(FieldError::new(
                "removedOn",
                "before_installed_on",
                "removedOn must not be before installedOn.",
            ));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_input() -> NewUtilityMeter {
        NewUtilityMeter {
            meter_type: "electricity".to_string(),
            name: "  Elektroměr sklep  ".to_string(),
            serial_number: Some("SN-001".to_string()),
            measurement_unit: "kWh".to_string(),
            decimal_places: 0,
            installed_on: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
            removed_on: None,
        }
    }

    #[test]
    fn round_trips_status_through_str() {
        for status in [MeterStatus::Active, MeterStatus::Archived] {
            assert_eq!(status.as_str().parse::<MeterStatus>().unwrap(), status);
        }
    }

    #[test]
    fn round_trips_meter_type_through_str() {
        for meter_type in [
            MeterType::Electricity,
            MeterType::ColdWater,
            MeterType::HotWater,
            MeterType::Gas,
            MeterType::Heat,
            MeterType::Custom,
        ] {
            assert_eq!(
                meter_type.as_str().parse::<MeterType>().unwrap(),
                meter_type
            );
        }
    }

    #[test]
    fn rejects_unknown_meter_type() {
        assert!("water".parse::<MeterType>().is_err());
    }

    #[test]
    fn serde_representation_matches_as_str_for_status_and_type() {
        for status in [MeterStatus::Active, MeterStatus::Archived] {
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json, format!("\"{}\"", status.as_str()));
        }
        for meter_type in [MeterType::ColdWater, MeterType::Custom] {
            let json = serde_json::to_string(&meter_type).unwrap();
            assert_eq!(json, format!("\"{}\"", meter_type.as_str()));
        }
    }

    #[test]
    fn accepts_valid_input_and_normalizes_it() {
        let validated = validate_new_utility_meter(valid_input()).unwrap();
        assert_eq!(validated.name, "Elektroměr sklep");
        assert_eq!(validated.meter_type, MeterType::Electricity);
        assert_eq!(validated.serial_number, Some("SN-001".to_string()));
    }

    #[test]
    fn rejects_blank_name() {
        let mut input = valid_input();
        input.name = "   ".to_string();
        let errors = validate_new_utility_meter(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "name" && e.code == "required"));
    }

    #[test]
    fn rejects_name_over_max_length() {
        let mut input = valid_input();
        input.name = "a".repeat(NAME_MAX_LEN + 1);
        let errors = validate_new_utility_meter(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "name" && e.code == "too_long"));
    }

    #[test]
    fn rejects_invalid_meter_type() {
        let mut input = valid_input();
        input.meter_type = "solar".to_string();
        let errors = validate_new_utility_meter(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "meterType"));
    }

    #[test]
    fn treats_blank_serial_number_as_absent() {
        let mut input = valid_input();
        input.serial_number = Some("   ".to_string());
        let validated = validate_new_utility_meter(input).unwrap();
        assert_eq!(validated.serial_number, None);
    }

    #[test]
    fn accepts_missing_serial_number() {
        let mut input = valid_input();
        input.serial_number = None;
        assert!(validate_new_utility_meter(input).is_ok());
    }

    #[test]
    fn rejects_decimal_places_out_of_range() {
        for bad in [DECIMAL_PLACES_MIN - 1, DECIMAL_PLACES_MAX + 1] {
            let mut input = valid_input();
            input.decimal_places = bad;
            let errors = validate_new_utility_meter(input).unwrap_err();
            assert!(errors.iter().any(|e| e.field == "decimalPlaces"));
        }
    }

    #[test]
    fn accepts_decimal_places_boundaries() {
        for boundary in [DECIMAL_PLACES_MIN, DECIMAL_PLACES_MAX] {
            let mut input = valid_input();
            input.decimal_places = boundary;
            assert!(validate_new_utility_meter(input).is_ok());
        }
    }

    #[test]
    fn rejects_removed_on_before_installed_on() {
        let mut input = valid_input();
        input.removed_on = Some(input.installed_on - chrono::Duration::days(1));
        let errors = validate_new_utility_meter(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "removedOn"));
    }

    #[test]
    fn accepts_removed_on_equal_to_installed_on() {
        let mut input = valid_input();
        input.removed_on = Some(input.installed_on);
        assert!(validate_new_utility_meter(input).is_ok());
    }

    #[test]
    fn edit_rejects_removed_on_before_installed_on() {
        let installed_on = NaiveDate::from_ymd_opt(2021, 6, 1).unwrap();
        let edit = UtilityMeterEdit {
            name: "Elektroměr".to_string(),
            serial_number: None,
            measurement_unit: "kWh".to_string(),
            decimal_places: 0,
            installed_on,
            removed_on: Some(installed_on - chrono::Duration::days(1)),
        };
        let errors = validate_utility_meter_edit(edit).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "removedOn"));
    }
}
