use std::path::Path;

use crate::error::{RebaserError, Result};

use super::schema::RebaseScript;

/// Parse a TOML script file into a RebaseScript
pub fn parse_script(path: &Path) -> Result<RebaseScript> {
    let content = std::fs::read_to_string(path)?;
    parse_script_str(&content)
}

/// Parse a TOML string into a RebaseScript
pub fn parse_script_str(content: &str) -> Result<RebaseScript> {
    let script: RebaseScript = toml::from_str(content)?;
    validate_script(&script)?;
    Ok(script)
}

/// Validate the parsed script for logical errors
fn validate_script(script: &RebaseScript) -> Result<()> {
    // Must have either base or from
    if script.range.base.is_none() && script.range.from.is_none() {
        return Err(RebaserError::ConfigValidation {
            message: "Range must specify either 'base' or 'from'".to_string(),
        });
    }

    // Cannot have both base and from
    if script.range.base.is_some() && script.range.from.is_some() {
        return Err(RebaserError::ConfigValidation {
            message: "Range cannot specify both 'base' and 'from'".to_string(),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_script() {
        let toml = r#"
[range]
base = "main"

[[operations]]
type = "reword"
commit = 0
message = "fix: new message"
"#;
        let script = parse_script_str(toml).unwrap();
        assert_eq!(script.range.base, Some("main".to_string()));
        assert_eq!(script.operations.len(), 1);
    }

    #[test]
    fn test_parse_squash() {
        let toml = r#"
[range]
from = "HEAD~5"

[[operations]]
type = "squash"
commits = [0, 1, 2]
message = "combined"
"#;
        let script = parse_script_str(toml).unwrap();
        assert_eq!(script.operations.len(), 1);
    }

    #[test]
    fn test_validation_error_no_range() {
        let toml = r#"
[range]

[[operations]]
type = "reword"
commit = 0
message = "test"
"#;
        let result = parse_script_str(toml);
        assert!(result.is_err());
    }
}
