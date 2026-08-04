//! Workspace membership roles.
//!
//! A workspace is one landlord's isolated application area (see
//! `.agents/domain-overview.md` and CLAUDE.md's workspace-boundary rule).
//! This PR only introduces the boundary itself — no permission system
//! beyond the two roles below.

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
}
