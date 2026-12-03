use serde::{Deserialize, Serialize};
use std::fmt;

pub type SemVer = semver::Version;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SemVerReq(pub semver::VersionReq);

#[derive(Debug, thiserror::Error)]
pub enum SemVerReqError {
    #[error("invalid semver requirement: {0}")]
    Parse(String),
}

impl SemVerReq {
    pub fn parse(req: &str) -> Result<Self, SemVerReqError> {
        semver::VersionReq::parse(req)
            .map(Self)
            .map_err(|e| SemVerReqError::Parse(e.to_string()))
    }
    pub fn matches(&self, v: &SemVer) -> bool {
        self.0.matches(v)
    }
    pub fn exact(v: &SemVer) -> Self {
        Self(semver::VersionReq::parse(&format!("={v}")).unwrap())
    }
    pub fn any() -> Self {
        Self(semver::VersionReq::STAR)
    }
}

impl fmt::Display for SemVerReq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::str::FromStr for SemVerReq {
    type Err = SemVerReqError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl Default for SemVerReq {
    fn default() -> Self {
        Self::any()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_matches() {
        let req = SemVerReq::parse(">=0.1, <0.3").unwrap();
        assert!(req.matches(&SemVer::parse("0.1.0").unwrap()));
        assert!(!req.matches(&SemVer::parse("0.3.0").unwrap()));
    }

    #[test]
    fn caret_is_default() {
        let req = SemVerReq::parse("1").unwrap();
        assert!(req.matches(&SemVer::parse("1.9.0").unwrap()));
        assert!(!req.matches(&SemVer::parse("2.0.0").unwrap()));
    }

    #[test]
    fn default_is_any() {
        let d = SemVerReq::default();
        assert!(d.matches(&SemVer::parse("99.99.99").unwrap()));
    }
}
