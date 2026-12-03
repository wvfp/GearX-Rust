use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModuleId(String);

#[derive(Debug, thiserror::Error)]
pub enum ModuleIdError {
    #[error("invalid module id '{0}' (must be 'vendor/name', alphanumeric + '-' + '_')")]
    InvalidFormat(String),
}

impl ModuleId {
    pub fn new(name: impl Into<String>) -> Result<Self, ModuleIdError> {
        let name = name.into();
        let parts: Vec<&str> = name.splitn(2, '/').collect();
        if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
            return Err(ModuleIdError::InvalidFormat(name));
        }
        let valid = parts.iter().all(|p| {
            p.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        });
        if !valid {
            return Err(ModuleIdError::InvalidFormat(name));
        }
        Ok(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn vendor(&self) -> &str {
        self.0.split('/').next().unwrap_or("")
    }
    pub fn name(&self) -> &str {
        self.0.split_once('/').map(|(_, n)| n).unwrap_or("")
    }
}

impl fmt::Display for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for ModuleId {
    type Err = ModuleIdError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid() {
        let id = ModuleId::new("acme/echo").unwrap();
        assert_eq!(id.as_str(), "acme/echo");
        assert_eq!(id.vendor(), "acme");
        assert_eq!(id.name(), "echo");
    }

    #[test]
    fn rejects_no_slash() {
        assert!(ModuleId::new("acme").is_err());
    }
    #[test]
    fn rejects_empty_vendor() {
        assert!(ModuleId::new("/echo").is_err());
    }
    #[test]
    fn rejects_dots() {
        assert!(ModuleId::new("acme/echo.v1").is_err());
    }
}
