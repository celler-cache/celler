//! Nix configuration files.
//!
//! We automatically edit the user's `nix.conf` to add new
//! binary caches while trying to keep the formatting intact.
//!
//! The parsing of nix.conf differs slightly from Nix. For example, we split
//! values on any Unicode whitespace, while Nix only splits on ASCII whitespace.
//! In practice, this should make no difference. Also we do not consider
//! nix.conf hostile input.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    str::FromStr,
};

use anyhow::{Context, Result, anyhow};
use lazy_static::lazy_static;
use regex::Regex;
use tokio::fs;
use xdg::BaseDirectories;

lazy_static! {
    static ref COMMENT_LINE: Regex = {
        Regex::new(r"^\s*(#.*)?$").unwrap()
    };

    static ref KV_LINE: Regex = {
        // I know what you are thinking, but...
        // `key=val` is not valid, and `🔥🔥🔥very=WILD=key🔥🔥🔥 = value` is perfectly valid :)
        // Also, despite syntax highlighting of some editors, backslashes do _not_ escape the comment character.
        Regex::new(r"^(?P<whitespace_s>\s*)(?P<key>[^\s]+)(?P<whitespace_l>\s+)=(?P<whitespace_r>\s+)(?P<value>[^#]+)(?P<comment>#.*)?$").unwrap()
    };
}

#[derive(Debug)]
pub struct NixConfig {
    /// Path to write the modified configuration back to.
    path: Option<PathBuf>,

    /// Configuration lines.
    lines: Vec<Line>,
}

/// A line in the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    Comment(String),
    KV {
        key: String,
        value: String,
        whitespace_s: String,
        whitespace_l: String,
        whitespace_r: String,
        comment: Option<String>,
    },
}

impl std::fmt::Display for NixConfig {
    /// Reserialize the configuration back to a string.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(
            f,
            "{}",
            self.lines
                .iter()
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}

impl NixConfig {
    pub async fn load() -> Result<Self> {
        Self::load_from(BaseDirectories::with_prefix("nix").place_config_file("nix.conf")?).await
    }

    pub async fn load_from(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();

        let lines = match fs::read_to_string(path).await {
            Ok(content) => Line::from_lines(&content)
                .with_context(|| format!("Failed to parse {}", path.display())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e).with_context(|| format!("Failed to read {}", path.display())),
        }?;

        Ok(Self {
            path: Some(path.into()),
            lines,
        })
    }

    /// Saves the modified configuration file.
    pub async fn save(&self) -> Result<()> {
        if let Some(path) = &self.path {
            fs::write(path, self.to_string()).await?;
            Ok(())
        } else {
            Err(anyhow!("Don't know how to save the nix.conf"))
        }
    }

    /// Adds a new substituter.
    pub fn add_substituter(&mut self, substituter: &str) {
        self.prepend_to_list("extra-substituters", substituter, None);
    }

    /// Adds a new trusted public key.
    pub fn add_trusted_public_key(&mut self, public_key: &str) {
        self.prepend_to_list("extra-trusted-public-keys", public_key, None);
    }

    /// Sets the netrc-file config.
    pub fn set_netrc_file(&mut self, path: &str) {
        if let Some(kv) = self.find_key("netrc-file") {
            if let Line::KV { value, .. } = kv {
                *value = path.to_string();
            }
        } else {
            self.lines
                .push(Line::kv("netrc-file".to_string(), path.to_string()));
        }
    }

    fn prepend_to_list(&mut self, key: &str, value: &str, default_tail: Option<&str>) {
        if let Some(kv) = self.find_key(key) {
            if let Line::KV { value: list, .. } = kv {
                if !list.split_whitespace().any(|el| el == value) {
                    *list = format!("{value} {list}");
                }
                return;
            }
            unreachable!();
        } else {
            let list = match default_tail {
                Some(tail) => format!("{value} {tail}"),
                None => value.to_string(),
            };
            self.lines.push(Line::kv(key.to_string(), list));
        }
    }

    /// Returns the _first_ matching key for editing.
    fn find_key(&mut self, key: &str) -> Option<&mut Line> {
        self.lines.iter_mut().find(|l| {
            if let Line::KV { key: k, .. } = l {
                k == key
            } else {
                false
            }
        })
    }

    /// Finds the value of the _last_ line with the given name. Just as Nix
    /// would.
    pub fn get(&self, key: &str) -> Option<&str> {
        assert!(
            !key.starts_with("extra-"),
            "extra-* statements need to be merged, but we don't handle this case yet."
        );

        self.lines.iter().rev().find_map(|l| match l {
            Line::KV { key: k, value, .. } if k == key => Some(value.trim_end()),
            _ => None,
        })
    }
}

impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Comment(l) => write!(f, "{}", l),
            Self::KV {
                key,
                value,
                whitespace_s,
                whitespace_l,
                whitespace_r,
                comment,
            } => {
                let cmt = comment.as_deref().unwrap_or("");
                write!(
                    f,
                    "{whitespace_s}{key}{whitespace_l}={whitespace_r}{value}{cmt}"
                )
            }
        }
    }
}

impl FromStr for Line {
    type Err = anyhow::Error;

    fn from_str(line: &str) -> Result<Self> {
        if COMMENT_LINE.is_match(line) {
            return Ok(Self::Comment(line.to_string()));
        }

        if let Some(matches) = KV_LINE.captures(line) {
            return Ok(Self::KV {
                key: matches.name("key").unwrap().as_str().to_owned(),
                value: matches.name("value").unwrap().as_str().to_owned(),
                whitespace_s: matches.name("whitespace_s").unwrap().as_str().to_owned(),
                whitespace_l: matches.name("whitespace_l").unwrap().as_str().to_owned(),
                whitespace_r: matches.name("whitespace_r").unwrap().as_str().to_owned(),
                comment: matches.name("comment").map(|s| s.as_str().to_owned()),
            });
        }

        Err(anyhow!("Line \"{}\" isn't valid", line))
    }
}

impl Line {
    fn from_lines(s: &str) -> Result<Vec<Self>> {
        let mut lines: Vec<Line> = Vec::new();

        for line in s.lines() {
            lines.push(Line::from_str(line)?);
        }

        Ok(lines)
    }

    fn kv(key: String, value: String) -> Self {
        Self::KV {
            key,
            value,
            whitespace_s: String::new(),
            whitespace_l: " ".to_string(),
            whitespace_r: " ".to_string(),
            comment: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_from_str(config_str: &str) -> Result<NixConfig> {
        Ok(NixConfig {
            path: None,
            lines: Line::from_lines(config_str)?,
        })
    }

    #[test]
    fn test_get_config_values() {
        let config = config_from_str(
            "
            # A Comment
            substituters = https://example.com
            duplicated = first
            duplicated = second
            comment =  value  # comment
 ",
        )
        .unwrap();

        assert_eq!(config.get("no-such-key"), None);
        assert_eq!(config.get("substituters"), Some("https://example.com"));
        assert_eq!(config.get("duplicated"), Some("second"));
        assert_eq!(config.get("comment"), Some("value"));
    }

    #[test]
    fn test_add_substituter_and_public_key() {
        let mut config = config_from_str("
            # A Comment
            substituters = https://example.com
            extra-substituters = https://cache.example.com
            trusted-public-keys = cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=
            extra-trusted-public-keys = cache.example.com-1:7NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=
").unwrap();

        config.add_substituter("https://cache2.example.com");
        config.add_trusted_public_key(
            "cache2.example.com-1:8NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=",
        );

        assert_eq!(
            config.to_string(), "
            # A Comment
            substituters = https://example.com
            extra-substituters = https://cache2.example.com https://cache.example.com
            trusted-public-keys = cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=
            extra-trusted-public-keys = cache2.example.com-1:8NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY= cache.example.com-1:7NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=
"
        );
    }

    #[test]
    fn test_add_substituter_does_not_duplicate() {
        let mut config = config_from_str("extra-substituters = https://cache.example.com").unwrap();
        config.add_substituter("https://cache.example.com");

        assert_eq!(
            config.to_string(),
            "extra-substituters = https://cache.example.com\n"
        );
    }

    #[test]
    fn test_nix_config_parse_line() {
        assert_eq!(
            Line::from_str("# some comment").unwrap(),
            Line::Comment("# some comment".to_string()),
        );

        assert_eq!(
            Line::from_str("    # some indented comment").unwrap(),
            Line::Comment("    # some indented comment".to_string()),
        );

        assert_eq!(
            Line::from_str(" 		 		 	 		  	 	 		 				 			 			").unwrap(),
            Line::Comment(" 		 		 	 		  	 	 		 				 			 			".to_string()),
        );

        assert_eq!(
            Line::from_str("key = value").unwrap(),
            Line::KV {
                key: "key".to_string(),
                value: "value".to_string(),
                whitespace_s: "".to_string(),
                whitespace_l: " ".to_string(),
                whitespace_r: " ".to_string(),
                comment: None,
            }
        );

        assert_eq!(
            Line::from_str("	 🔥🔥🔥very=WILD=key🔥🔥🔥 =	value = #comment").unwrap(),
            Line::KV {
                key: "🔥🔥🔥very=WILD=key🔥🔥🔥".to_string(),
                value: "value = ".to_string(),
                whitespace_s: "\t ".to_string(),
                whitespace_l: " ".to_string(),
                whitespace_r: "\t".to_string(),
                comment: Some("#comment".to_string()),
            }
        );
    }

    #[test]
    fn test_nix_config_line_roundtrip() {
        let cases = [
            "# some comment",
            "    # some indented comment",
            " 		 		 	 		  	 	 		 				 			 			",
            "key = value",
            "	 🔥🔥🔥very=WILD=key🔥🔥🔥 =	value = #comment",
        ];

        for case in cases {
            let line = Line::from_str(case).unwrap();
            assert_eq!(case, line.to_string());
        }
    }
}
