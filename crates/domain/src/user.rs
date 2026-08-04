//! User account status.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported user status")]
pub struct UserStatusParseError;

/// A disabled user must never receive a working login link or be able to
/// complete a magic-link verification — enforced by the magic-link request
/// and verification handlers, not by this type itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserStatus {
    Active,
    Disabled,
}

impl UserStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            UserStatus::Active => "active",
            UserStatus::Disabled => "disabled",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, UserStatus::Active)
    }
}

impl fmt::Display for UserStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for UserStatus {
    type Err = UserStatusParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "active" => Ok(UserStatus::Active),
            "disabled" => Ok(UserStatus::Disabled),
            _ => Err(UserStatusParseError),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_str() {
        for status in [UserStatus::Active, UserStatus::Disabled] {
            assert_eq!(status.as_str().parse::<UserStatus>().unwrap(), status);
        }
    }

    #[test]
    fn only_active_is_active() {
        assert!(UserStatus::Active.is_active());
        assert!(!UserStatus::Disabled.is_active());
    }

    #[test]
    fn rejects_unknown_statuses() {
        assert!("pending".parse::<UserStatus>().is_err());
        assert!("".parse::<UserStatus>().is_err());
    }

    /// Regression guard: `as_str()` (used for the database column) and the
    /// serde representation (used for the JSON API) must never drift apart.
    #[test]
    fn serde_representation_matches_as_str() {
        for status in [UserStatus::Active, UserStatus::Disabled] {
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json, format!("\"{}\"", status.as_str()));
        }
    }
}
