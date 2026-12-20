use super::ToolName;
use crate::{KError, KResult};
use std::fmt;
use std::str::FromStr;

impl fmt::Display for ToolName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ToolName {
    type Err = KError;

    fn from_str(s: &str) -> KResult<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|tool| tool.as_str() == s)
            .ok_or_else(|| KError::Invalid(format!("unknown tool `{s}`")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_parses_back_from_its_serde_name() {
        for &tool in ToolName::ALL {
            let json = serde_json::to_value(tool).unwrap();
            assert_eq!(json, serde_json::Value::String(tool.as_str().to_owned()));
            assert_eq!(tool.as_str().parse::<ToolName>().unwrap(), tool);
        }
    }

    #[test]
    fn unknown_tool_name_is_invalid() {
        assert!(matches!(
            "rm_rf".parse::<ToolName>(),
            Err(KError::Invalid(_))
        ));
    }
}
