//! Person domain types and validation.
//!
//! A `Person` is a standalone workspace contact — not itself a tenant. A
//! person becomes a tenant only by participating in a rental contract as a
//! contract party (see [`crate::rental_contract::NewContractParty`]):
//! `Person -> contract party -> RentalContract -> Unit`. This module
//! deliberately does not define a `Tenant` entity — see `CLAUDE.md`'s
//! "Core domain principle" section.

use chrono::{Datelike, NaiveDate, Utc};

use crate::validation::{push_optional, push_required, FieldError};

pub const FIRST_NAME_MAX_LEN: usize = 100;
pub const LAST_NAME_MAX_LEN: usize = 100;
pub const PHONE_MAX_LEN: usize = 30;
pub const PHONE_MIN_DIGITS: usize = 4;
pub const STREET_MAX_LEN: usize = 200;
pub const HOUSE_NUMBER_MAX_LEN: usize = 20;
pub const ADDRESS_LINE_2_MAX_LEN: usize = 200;
pub const CITY_MAX_LEN: usize = 100;
pub const POSTAL_CODE_MAX_LEN: usize = 20;
pub const NOTE_MAX_LEN: usize = 2000;

/// No one meaningfully older than this could be a living contract party —
/// this is a sanity bound, not an identity check (see the module's
/// "does not attempt identity verification" rule below).
pub const MAX_AGE_YEARS: i32 = 130;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported person status")]
pub struct PersonStatusParseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonStatus {
    Active,
    Archived,
}

impl PersonStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            PersonStatus::Active => "active",
            PersonStatus::Archived => "archived",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, PersonStatus::Active)
    }
}

impl std::fmt::Display for PersonStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for PersonStatus {
    type Err = PersonStatusParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "active" => Ok(PersonStatus::Active),
            "archived" => Ok(PersonStatus::Archived),
            _ => Err(PersonStatusParseError),
        }
    }
}

/// A person's permanent-address fields. Present only as a whole — see
/// [`validate_new_person`]'s "complete minimum address" rule: if the user
/// enters any address field, `street`/`house_number`/`city`/`postal_code`/
/// `country_code` are all required together (`address_line_2` stays
/// optional even then).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPersonAddress {
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedPersonAddress {
    pub street: String,
    pub house_number: String,
    pub address_line_2: Option<String>,
    pub city: String,
    pub postal_code: String,
    pub country_code: String,
}

/// Raw, unvalidated person fields as received from an API request (either
/// a standalone `POST /people`, or an inline "new person" party in the
/// rental-contract creation request).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPerson {
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub date_of_birth: Option<NaiveDate>,
    pub address: Option<NewPersonAddress>,
    pub note: Option<String>,
}

/// A person's fields after validation: trimmed, length-checked, with a
/// normalized email/country code and blank optional fields turned into
/// `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedPerson {
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub date_of_birth: Option<NaiveDate>,
    pub address: Option<ValidatedPersonAddress>,
    pub note: Option<String>,
}

/// Validate and normalize a person's input fields. This never attempts
/// identity verification (no national ID/birth number/passport number is
/// collected at all) — only structural validation of contact/address
/// fields.
pub fn validate_new_person(input: NewPerson) -> Result<ValidatedPerson, Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    let first_name = push_required(
        &mut errors,
        "firstName",
        &input.first_name,
        FIRST_NAME_MAX_LEN,
    );
    let last_name = push_required(&mut errors, "lastName", &input.last_name, LAST_NAME_MAX_LEN);
    let email = push_email(&mut errors, input.email.as_deref());
    let phone = push_phone(&mut errors, input.phone.as_deref());
    let date_of_birth =
        push_date_of_birth(&mut errors, input.date_of_birth, Utc::now().date_naive());
    let address = push_address(&mut errors, input.address);
    let note = push_optional(&mut errors, "note", input.note.as_deref(), NOTE_MAX_LEN);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedPerson {
        first_name: first_name.expect("validated above: errors is empty"),
        last_name: last_name.expect("validated above: errors is empty"),
        email: email.expect("validated above: errors is empty"),
        phone: phone.expect("validated above: errors is empty"),
        date_of_birth: date_of_birth.expect("validated above: errors is empty"),
        address: address.expect("validated above: errors is empty"),
        note: note.expect("validated above: errors is empty"),
    })
}

fn push_email(errors: &mut Vec<FieldError>, raw: Option<&str>) -> Option<Option<String>> {
    match raw.map(str::trim) {
        None | Some("") => Some(None),
        Some(trimmed) => match crate::email::normalize_email(trimmed) {
            Ok(normalized) => Some(Some(normalized)),
            Err(_) => {
                errors.push(FieldError::new(
                    "email",
                    "invalid_format",
                    "email is not a valid email address.",
                ));
                None
            }
        },
    }
}

/// A phone number is only loosely validated: digits, spaces, and a small
/// set of punctuation commonly used to format phone numbers (`+`, `-`,
/// `(`, `)`), with a reasonable minimum digit count — this is not a
/// national-format validator.
fn push_phone(errors: &mut Vec<FieldError>, raw: Option<&str>) -> Option<Option<String>> {
    match raw.map(str::trim) {
        None | Some("") => Some(None),
        Some(trimmed) => {
            if trimmed.chars().count() > PHONE_MAX_LEN {
                errors.push(FieldError::new(
                    "phone",
                    "too_long",
                    format!("phone must be at most {PHONE_MAX_LEN} characters."),
                ));
                return None;
            }
            let digit_count = trimmed.chars().filter(|c| c.is_ascii_digit()).count();
            let only_accepted_chars = trimmed
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '+' | '-' | '(' | ')'));
            if digit_count < PHONE_MIN_DIGITS || !only_accepted_chars {
                errors.push(FieldError::new(
                    "phone",
                    "invalid_format",
                    "phone must contain only digits, spaces, '+', '-', '(', ')' and enough digits to be a real number.",
                ));
                return None;
            }
            Some(Some(trimmed.to_string()))
        }
    }
}

fn push_date_of_birth(
    errors: &mut Vec<FieldError>,
    raw: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<Option<NaiveDate>> {
    match raw {
        None => Some(None),
        Some(date) => {
            if date > today {
                errors.push(FieldError::new(
                    "dateOfBirth",
                    "in_future",
                    "dateOfBirth must not be in the future.",
                ));
                return None;
            }
            // `with_year` returns `None` only when `today` is Feb 29 and the
            // target year isn't a leap year — fall back to Feb 28 of that
            // year rather than `today` itself, which would wrongly make the
            // lower bound "today" and reject nearly every real date of
            // birth once a year.
            let target_year = today.year() - MAX_AGE_YEARS;
            let lower_bound = today.with_year(target_year).unwrap_or_else(|| {
                NaiveDate::from_ymd_opt(target_year, 2, 28)
                    .expect("February 28 is a valid date in every year")
            });
            if date < lower_bound {
                errors.push(FieldError::new(
                    "dateOfBirth",
                    "out_of_range",
                    format!("dateOfBirth must be within the last {MAX_AGE_YEARS} years."),
                ));
                return None;
            }
            Some(Some(date))
        }
    }
}

fn push_country_code(errors: &mut Vec<FieldError>, field: &str, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        errors.push(FieldError::new(
            field,
            "required",
            format!("{field} is required."),
        ));
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.len() == 2 && upper.chars().all(|c| c.is_ascii_alphabetic()) {
        Some(upper)
    } else {
        errors.push(FieldError::new(
            field,
            "invalid_format",
            format!("{field} must be exactly two ASCII letters."),
        ));
        None
    }
}

fn push_address(
    errors: &mut Vec<FieldError>,
    raw: Option<NewPersonAddress>,
) -> Option<Option<ValidatedPersonAddress>> {
    let Some(raw) = raw else {
        return Some(None);
    };

    // An address object where every field is blank (e.g. a frontend that
    // always submits the address sub-form, untouched) means "no address
    // was entered", not "an incomplete address was entered" — mirrors this
    // crate's general rule that a blank optional value normalizes to
    // absent rather than being rejected. Only when at least one field has
    // real content does the "complete minimum address" rule below apply.
    let is_blank = |value: &str| value.trim().is_empty();
    if is_blank(&raw.street)
        && is_blank(&raw.house_number)
        && raw.address_line_2.as_deref().map(is_blank).unwrap_or(true)
        && is_blank(&raw.city)
        && is_blank(&raw.postal_code)
        && is_blank(&raw.country_code)
    {
        return Some(None);
    }

    let mut local_errors: Vec<FieldError> = Vec::new();
    let street = push_required(
        &mut local_errors,
        "address.street",
        &raw.street,
        STREET_MAX_LEN,
    );
    let house_number = push_required(
        &mut local_errors,
        "address.houseNumber",
        &raw.house_number,
        HOUSE_NUMBER_MAX_LEN,
    );
    let address_line_2 = push_optional(
        &mut local_errors,
        "address.addressLine2",
        raw.address_line_2.as_deref(),
        ADDRESS_LINE_2_MAX_LEN,
    );
    let city = push_required(&mut local_errors, "address.city", &raw.city, CITY_MAX_LEN);
    let postal_code = push_required(
        &mut local_errors,
        "address.postalCode",
        &raw.postal_code,
        POSTAL_CODE_MAX_LEN,
    );
    let country_code =
        push_country_code(&mut local_errors, "address.countryCode", &raw.country_code);

    if !local_errors.is_empty() {
        errors.extend(local_errors);
        return None;
    }

    Some(Some(ValidatedPersonAddress {
        street: street.expect("validated above: local_errors is empty"),
        house_number: house_number.expect("validated above: local_errors is empty"),
        address_line_2: address_line_2.expect("validated above: local_errors is empty"),
        city: city.expect("validated above: local_errors is empty"),
        postal_code: postal_code.expect("validated above: local_errors is empty"),
        country_code: country_code.expect("validated above: local_errors is empty"),
    }))
}

/// A person's full display name ("First Last"), used wherever a compact
/// human-readable label is needed (contract party lists, selectors).
pub fn display_name(first_name: &str, last_name: &str) -> String {
    format!("{first_name} {last_name}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_input() -> NewPerson {
        NewPerson {
            first_name: "  Jan  ".to_string(),
            last_name: "  Novák  ".to_string(),
            email: Some("jan.novak@example.test".to_string()),
            phone: Some("+420 700 000 000".to_string()),
            date_of_birth: Some(NaiveDate::from_ymd_opt(1990, 1, 1).unwrap()),
            address: None,
            note: Some("   ".to_string()),
        }
    }

    #[test]
    fn round_trips_status_through_str() {
        for status in [PersonStatus::Active, PersonStatus::Archived] {
            assert_eq!(status.as_str().parse::<PersonStatus>().unwrap(), status);
        }
    }

    #[test]
    fn rejects_unknown_status() {
        assert!("pending".parse::<PersonStatus>().is_err());
    }

    #[test]
    fn serde_representation_matches_as_str() {
        for status in [PersonStatus::Active, PersonStatus::Archived] {
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json, format!("\"{}\"", status.as_str()));
        }
    }

    #[test]
    fn accepts_valid_input_and_normalizes_it() {
        let validated = validate_new_person(valid_input()).unwrap();
        assert_eq!(validated.first_name, "Jan");
        assert_eq!(validated.last_name, "Novák");
        assert_eq!(validated.email, Some("jan.novak@example.test".to_string()));
        assert_eq!(validated.note, None, "blank note normalizes to absent");
    }

    #[test]
    fn requires_first_and_last_name() {
        let mut input = valid_input();
        input.first_name = "   ".to_string();
        input.last_name = "".to_string();
        let errors = validate_new_person(input).unwrap_err();
        let fields: Vec<&str> = errors.iter().map(|e| e.field.as_str()).collect();
        assert!(fields.contains(&"firstName"));
        assert!(fields.contains(&"lastName"));
    }

    #[test]
    fn rejects_name_over_max_length() {
        let mut input = valid_input();
        input.first_name = "a".repeat(FIRST_NAME_MAX_LEN + 1);
        let errors = validate_new_person(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "firstName" && e.code == "too_long"));
    }

    #[test]
    fn treats_blank_optional_contact_fields_as_absent() {
        let mut input = valid_input();
        input.email = Some("   ".to_string());
        input.phone = Some("".to_string());
        let validated = validate_new_person(input).unwrap();
        assert_eq!(validated.email, None);
        assert_eq!(validated.phone, None);
    }

    #[test]
    fn rejects_an_invalid_email() {
        let mut input = valid_input();
        input.email = Some("not-an-email".to_string());
        let errors = validate_new_person(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "email"));
    }

    #[test]
    fn rejects_a_phone_with_too_few_digits() {
        let mut input = valid_input();
        input.phone = Some("+1".to_string());
        let errors = validate_new_person(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "phone"));
    }

    #[test]
    fn rejects_a_phone_with_disallowed_characters() {
        let mut input = valid_input();
        input.phone = Some("call me: 700000000".to_string());
        let errors = validate_new_person(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "phone"));
    }

    #[test]
    fn accepts_a_phone_with_accepted_punctuation() {
        let mut input = valid_input();
        input.phone = Some("+420 (700) 000-000".to_string());
        assert!(validate_new_person(input).is_ok());
    }

    #[test]
    fn rejects_a_date_of_birth_in_the_future() {
        let mut input = valid_input();
        input.date_of_birth = Some(Utc::now().date_naive() + chrono::Duration::days(1));
        let errors = validate_new_person(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "dateOfBirth"));
    }

    #[test]
    fn rejects_an_unreasonably_old_date_of_birth() {
        let mut input = valid_input();
        input.date_of_birth = Some(NaiveDate::from_ymd_opt(1800, 1, 1).unwrap());
        let errors = validate_new_person(input).unwrap_err();
        assert!(errors.iter().any(|e| e.field == "dateOfBirth"));
    }

    /// Regression guard: `NaiveDate::with_year` returns `None` when
    /// shifting a Feb 29 date onto a non-leap target year — the age lower
    /// bound must fall back to Feb 28 of that year, not to "today" itself
    /// (which would wrongly reject nearly every real date of birth
    /// whenever this validation happens to run on a leap day).
    #[test]
    fn age_lower_bound_does_not_collapse_to_today_on_a_leap_day() {
        let today = NaiveDate::from_ymd_opt(2028, 2, 29).unwrap();
        let target_year = today.year() - MAX_AGE_YEARS;
        assert!(
            NaiveDate::from_ymd_opt(target_year, 2, 29).is_none(),
            "test assumption: the target year must not itself be a leap year"
        );

        // A date of birth just inside the (correct) Feb-28 lower bound
        // must still be accepted, even though `today` is a leap day.
        let just_within_bound = NaiveDate::from_ymd_opt(target_year, 3, 1).unwrap();
        let mut errors = Vec::new();
        assert_eq!(
            push_date_of_birth(&mut errors, Some(just_within_bound), today),
            Some(Some(just_within_bound))
        );
        assert!(errors.is_empty());

        // Yesterday (clearly not 130 years old) must never be rejected as
        // "too old" — the bug made the lower bound collapse to `today`
        // itself, which would have rejected this.
        let mut errors = Vec::new();
        let yesterday = today - chrono::Duration::days(1);
        assert_eq!(
            push_date_of_birth(&mut errors, Some(yesterday), today),
            Some(Some(yesterday))
        );
        assert!(errors.is_empty());
    }

    #[test]
    fn accepts_today_as_a_date_of_birth() {
        let mut input = valid_input();
        input.date_of_birth = Some(Utc::now().date_naive());
        assert!(validate_new_person(input).is_ok());
    }

    #[test]
    fn requires_a_complete_address_once_any_field_is_supplied() {
        let mut input = valid_input();
        input.address = Some(NewPersonAddress {
            street: "Hlavní".to_string(),
            house_number: "".to_string(),
            address_line_2: None,
            city: "".to_string(),
            postal_code: "".to_string(),
            country_code: "".to_string(),
        });
        let errors = validate_new_person(input).unwrap_err();
        let fields: Vec<&str> = errors.iter().map(|e| e.field.as_str()).collect();
        assert!(fields.contains(&"address.houseNumber"));
        assert!(fields.contains(&"address.city"));
        assert!(fields.contains(&"address.postalCode"));
        assert!(fields.contains(&"address.countryCode"));
    }

    #[test]
    fn accepts_a_complete_address_and_normalizes_country_code() {
        let mut input = valid_input();
        input.address = Some(NewPersonAddress {
            street: "Hlavní".to_string(),
            house_number: "1".to_string(),
            address_line_2: Some("Vchod B".to_string()),
            city: "Brno".to_string(),
            postal_code: "60200".to_string(),
            country_code: "cz".to_string(),
        });
        let validated = validate_new_person(input).unwrap();
        let address = validated.address.unwrap();
        assert_eq!(address.country_code, "CZ");
        assert_eq!(address.address_line_2, Some("Vchod B".to_string()));
    }

    #[test]
    fn no_address_at_all_is_valid() {
        let mut input = valid_input();
        input.address = None;
        assert!(validate_new_person(input).is_ok());
    }

    /// An address object whose fields are all blank (e.g. an untouched
    /// frontend sub-form that always submits an object) must normalize to
    /// "no address", not error with four "required" field errors.
    #[test]
    fn an_all_blank_address_object_normalizes_to_absent() {
        let mut input = valid_input();
        input.address = Some(NewPersonAddress {
            street: "   ".to_string(),
            house_number: "".to_string(),
            address_line_2: Some("  ".to_string()),
            city: "".to_string(),
            postal_code: "  ".to_string(),
            country_code: "".to_string(),
        });
        let validated = validate_new_person(input).unwrap();
        assert_eq!(validated.address, None);
    }

    #[test]
    fn rejects_note_over_max_length() {
        let mut input = valid_input();
        input.note = Some("a".repeat(NOTE_MAX_LEN + 1));
        let errors = validate_new_person(input).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.field == "note" && e.code == "too_long"));
    }

    #[test]
    fn formats_a_display_name() {
        assert_eq!(display_name("Jan", "Novák"), "Jan Novák");
    }
}
