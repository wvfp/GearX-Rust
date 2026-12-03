use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Permission {
    ReadSource,
    WriteSource,
    Network,
    WorldRead,
    WorldWrite,
    ProcessExec,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_json() {
        for p in [
            Permission::ReadSource,
            Permission::Network,
            Permission::ProcessExec,
        ] {
            let s = serde_json::to_string(&p).unwrap();
            let back: Permission = serde_json::from_str(&s).unwrap();
            assert_eq!(back, p);
        }
    }
}
