//! Workspace membership roles.
//!
//! A workspace is one landlord's isolated application area — see
//! `.agents/architecture.md`'s "Authentication" section: every future
//! business table must carry a `workspace_id` and every query against it
//! must constrain the active workspace. This module only introduces the
//! membership role vocabulary — no permission system beyond the two
//! roles below.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported workspace role")]
pub struct WorkspaceRoleParseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceRole {
    Owner,
    Member,
}

impl WorkspaceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            WorkspaceRole::Owner => "owner",
            WorkspaceRole::Member => "member",
        }
    }
}

impl fmt::Display for WorkspaceRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for WorkspaceRole {
    type Err = WorkspaceRoleParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "owner" => Ok(WorkspaceRole::Owner),
            "member" => Ok(WorkspaceRole::Member),
            _ => Err(WorkspaceRoleParseError),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_str() {
        for role in [WorkspaceRole::Owner, WorkspaceRole::Member] {
            assert_eq!(role.as_str().parse::<WorkspaceRole>().unwrap(), role);
        }
    }

    #[test]
    fn rejects_unknown_roles() {
        assert!("admin".parse::<WorkspaceRole>().is_err());
        assert!("".parse::<WorkspaceRole>().is_err());
    }

    /// Regression guard: `as_str()` (used for the database column) and the
    /// serde representation (used for the JSON API) must never drift apart.
    #[test]
    fn serde_representation_matches_as_str() {
        for role in [WorkspaceRole::Owner, WorkspaceRole::Member] {
            let json = serde_json::to_string(&role).unwrap();
            assert_eq!(json, format!("\"{}\"", role.as_str()));
        }
    }
}
