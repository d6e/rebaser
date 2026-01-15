use crate::error::{RebaserError, Result};

/// Represents a range of commits to operate on
#[derive(Debug, Clone)]
pub enum CommitRange {
    /// Relative to HEAD: HEAD~5
    RelativeHead(usize),

    /// Two-dot range: base..tip
    TwoDot { base: String, tip: String },

    /// Three-dot (merge-base): base...tip
    ThreeDot { base: String, tip: String },

    /// Single commit (implies commit^..commit for reword, or commit~N..commit for operations)
    Single(String),
}

impl CommitRange {
    /// Parse a range string into a CommitRange
    pub fn parse(s: &str) -> Result<Self> {
        let s = s.trim();

        if s.contains("...") {
            let parts: Vec<&str> = s.split("...").collect();
            if parts.len() != 2 {
                return Err(RebaserError::InvalidRange(s.to_string()));
            }
            Ok(Self::ThreeDot {
                base: parts[0].to_string(),
                tip: if parts[1].is_empty() {
                    "HEAD".to_string()
                } else {
                    parts[1].to_string()
                },
            })
        } else if s.contains("..") {
            let parts: Vec<&str> = s.split("..").collect();
            if parts.len() != 2 {
                return Err(RebaserError::InvalidRange(s.to_string()));
            }
            Ok(Self::TwoDot {
                base: parts[0].to_string(),
                tip: if parts[1].is_empty() {
                    "HEAD".to_string()
                } else {
                    parts[1].to_string()
                },
            })
        } else if let Some(rest) = s.strip_prefix("HEAD~") {
            let n: usize = rest
                .parse()
                .map_err(|_| RebaserError::InvalidRange(s.to_string()))?;
            Ok(Self::RelativeHead(n))
        } else if let Some(rest) = s.strip_prefix("HEAD^") {
            // HEAD^ is equivalent to HEAD~1, HEAD^^ is HEAD~2, etc.
            let count = rest.chars().filter(|c| *c == '^').count() + 1;
            Ok(Self::RelativeHead(count))
        } else {
            Ok(Self::Single(s.to_string()))
        }
    }

    /// Convert to a two-dot range string for git
    pub fn to_range_string(&self) -> String {
        match self {
            Self::RelativeHead(n) => format!("HEAD~{}..HEAD", n),
            Self::TwoDot { base, tip } => format!("{}..{}", base, tip),
            Self::ThreeDot { base, tip } => format!("{}...{}", base, tip),
            Self::Single(s) => format!("{}^..{}", s, s),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_relative_head() {
        let range = CommitRange::parse("HEAD~5").unwrap();
        assert!(matches!(range, CommitRange::RelativeHead(5)));
    }

    #[test]
    fn test_parse_two_dot() {
        let range = CommitRange::parse("main..HEAD").unwrap();
        match range {
            CommitRange::TwoDot { base, tip } => {
                assert_eq!(base, "main");
                assert_eq!(tip, "HEAD");
            }
            _ => panic!("Expected TwoDot"),
        }
    }

    #[test]
    fn test_parse_two_dot_implicit_head() {
        let range = CommitRange::parse("main..").unwrap();
        match range {
            CommitRange::TwoDot { base, tip } => {
                assert_eq!(base, "main");
                assert_eq!(tip, "HEAD");
            }
            _ => panic!("Expected TwoDot"),
        }
    }

    #[test]
    fn test_parse_single() {
        let range = CommitRange::parse("abc123").unwrap();
        match range {
            CommitRange::Single(s) => assert_eq!(s, "abc123"),
            _ => panic!("Expected Single"),
        }
    }
}
