//! Client configurations.
//!
//! Configuration files are stored under `$XDG_CONFIG_HOME/celler/config.toml`.
//! Commands that modify the configuration (e.g., `celler login`) write it
//! back with [`Config::save`].

use std::collections::HashMap;
use std::fs::{self, OpenOptions, Permissions, read_to_string};
use std::io::Write;
use std::ops::{Deref, DerefMut};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use xdg::BaseDirectories;

use crate::cache::{CacheName, CacheRef, ServerName};

/// Application prefix in XDG base directories.
///
/// This will be concatenated into `$XDG_CONFIG_HOME/celler`.
const XDG_PREFIX: &str = "celler";

/// The permission the configuration file should have.
const FILE_MODE: u32 = 0o600;

/// Configuration loader.
#[derive(Debug)]
pub struct Config {
    /// Actual configuration data.
    data: ConfigData,

    /// Path to write modified configurations back to.
    path: Option<PathBuf>,
}

/// Client configurations.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ConfigData {
    /// The default server to connect to.
    #[serde(rename = "default-server")]
    pub default_server: Option<ServerName>,

    /// A set of remote servers and access credentials.
    #[serde(default = "HashMap::new")]
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub servers: HashMap<ServerName, ServerConfig>,

    /// Endpoint supplied on the command line or via `CELLER_ENDPOINT`.
    /// Overrides the configured endpoint and is never saved to disk.
    #[serde(skip)]
    pub endpoint_override: Option<String>,

    /// Token supplied on the command line or via `CELLER_TOKEN`.
    /// Overrides the configured token and is never saved to disk.
    #[serde(skip)]
    pub token_override: Option<String>,
}

/// Configuration of a server.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerConfig {
    pub endpoint: String,
    #[serde(flatten)]
    pub token: Option<ServerTokenConfig>,
}

impl ServerConfig {
    pub fn token(&self) -> Result<Option<String>> {
        self.token.as_ref().map(|token| token.get()).transpose()
    }
}

/// Configured server token
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ServerTokenConfig {
    Raw {
        token: String,
    },
    File {
        #[serde(rename = "token-file")]
        token_file: String,
    },
}

impl ServerTokenConfig {
    /// Get the token either directly from the config or through the token file
    pub fn get(&self) -> Result<String> {
        match self {
            ServerTokenConfig::Raw { token } => Ok(token.clone()),
            ServerTokenConfig::File { token_file } => Ok(read_to_string(token_file)
                .map(|t| t.trim().to_string())
                .with_context(|| format!("Failed to read token from {token_file}"))?),
        }
    }
}

impl Config {
    /// Loads the configuration from the system.
    pub fn load() -> Result<Self> {
        let path = get_config_path()
            .map_err(|e| {
                tracing::warn!("Could not get config path: {}", e);
                e
            })
            .ok();

        let data = ConfigData::load_from_path(path.as_ref())?;

        Ok(Self { data, path })
    }

    /// Loads the configuration, applying endpoint/token overrides from
    /// the command line or the environment on top of the file.
    ///
    /// Overrides are kept in memory only. They are never written to
    /// the configuration file by [`Config::save`].
    pub fn load_with_overrides(endpoint: Option<String>, token: Option<String>) -> Result<Self> {
        let mut config = Self::load()?;
        // Treat empty values (e.g. an empty CELLER_ENDPOINT in the
        // environment) as unset, so the config file is used instead
        // of failing with an invalid endpoint or token.
        config.endpoint_override = endpoint.filter(|s| !s.trim().is_empty());
        config.token_override = token.filter(|s| !s.trim().is_empty());
        Ok(config)
    }

    /// Saves the configuration back to the system.
    pub fn save(&self) -> Result<()> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| anyhow!("Could not determine the configuration file path"))?;
        let serialized = toml::to_string(&self.data)?;

        // This isn't atomic, so some other process might chmod it
        // to something else before we write. We don't handle this case.
        if path.exists() {
            let permissions = Permissions::from_mode(FILE_MODE);
            fs::set_permissions(path, permissions)?;
        }

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(FILE_MODE)
            .open(path)?;

        file.write_all(serialized.as_bytes())?;

        tracing::debug!("Saved modified configuration to {:?}", path);

        Ok(())
    }
}

impl Deref for Config {
    type Target = ConfigData;

    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

impl DerefMut for Config {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.data
    }
}

impl ConfigData {
    fn load_from_path(path: Option<&PathBuf>) -> Result<Self> {
        if let Some(path) = path
            && path.exists()
        {
            let contents = fs::read(path)?;
            let s = std::str::from_utf8(&contents)?;
            let data = toml::from_str(s)?;
            return Ok(data);
        }

        Ok(ConfigData::default())
    }

    pub fn default_server(&self) -> Result<(&ServerName, &ServerConfig)> {
        if let Some(name) = &self.default_server {
            let config = self.servers.get(name).ok_or_else(|| {
                anyhow!(
                    "Configured default server \"{}\" does not exist",
                    name.as_str()
                )
            })?;
            Ok((name, config))
        } else if let Some((name, config)) = self.servers.iter().next() {
            Ok((name, config))
        } else {
            Err(anyhow!("No servers are available."))
        }
    }

    /// Resolves a cache reference to its server configuration.
    ///
    /// The returned configuration is owned because an endpoint
    /// override can describe a server that is not in the
    /// configuration file at all. Overrides take precedence over
    /// the configuration file:
    ///
    /// - An endpoint override replaces the endpoint of the resolved
    ///   server. If the named server is not configured, the
    ///   override itself defines it, so no configuration file (and
    ///   no prior `celler login`) is needed.
    /// - A token override replaces the resolved server's token.
    ///   Without an endpoint override the server must still exist
    ///   in the configuration file.
    pub fn resolve_cache(&self, r: &CacheRef) -> Result<(ServerName, ServerConfig, CacheName)> {
        let (cache, mut server_config, server_name) = match r {
            CacheRef::DefaultServer(cache) => match self.default_server() {
                Ok((name, config)) => (cache, config.clone(), name.clone()),
                Err(_) if self.endpoint_override.is_some() => {
                    let config = ServerConfig {
                        endpoint: self.endpoint_override.clone().unwrap(),
                        token: None,
                    };
                    // The name is only used in messages to the user;
                    // no server of this name needs to be configured.
                    (cache, config, "default".parse()?)
                }
                Err(e) => return Err(e),
            },
            CacheRef::ServerQualified(server, cache) => match self.servers.get(server) {
                Some(config) => (cache, config.clone(), server.clone()),
                None if self.endpoint_override.is_some() => {
                    let config = ServerConfig {
                        endpoint: self.endpoint_override.clone().unwrap(),
                        token: None,
                    };
                    (cache, config, server.clone())
                }
                None => {
                    return Err(anyhow!("Server \"{}\" does not exist", server.as_str()));
                }
            },
        };

        if let Some(endpoint) = &self.endpoint_override {
            server_config.endpoint = endpoint.clone();
        }

        if let Some(token) = &self.token_override {
            server_config.token = Some(ServerTokenConfig::Raw {
                token: token.clone(),
            });
        }

        Ok((server_name, server_config, cache.clone()))
    }
}

fn get_config_path() -> Result<PathBuf> {
    let xdg_dirs = BaseDirectories::with_prefix(XDG_PREFIX);
    let config_path = xdg_dirs.place_config_file("config.toml")?;

    Ok(config_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configured() -> ConfigData {
        let mut servers = HashMap::new();
        servers.insert(
            "srv".parse().unwrap(),
            ServerConfig {
                endpoint: "http://configured.example.com".to_owned(),
                token: Some(ServerTokenConfig::Raw {
                    token: "configured-token".to_owned(),
                }),
            },
        );
        ConfigData {
            default_server: Some("srv".parse().unwrap()),
            servers,
            endpoint_override: None,
            token_override: None,
        }
    }

    fn bare_cache() -> CacheRef {
        CacheRef::DefaultServer(CacheName::new("foo".to_owned()).unwrap())
    }

    fn qualified_cache() -> CacheRef {
        CacheRef::ServerQualified(
            "srv".parse().unwrap(),
            CacheName::new("foo".to_owned()).unwrap(),
        )
    }

    #[test]
    fn endpoint_and_token_overrides_work_without_a_config_file() {
        let data = ConfigData {
            endpoint_override: Some("http://override.example.com".to_owned()),
            token_override: Some("override-token".to_owned()),
            ..Default::default()
        };

        let (name, config, cache) = data.resolve_cache(&bare_cache()).unwrap();
        assert_eq!(name.as_str(), "default");
        assert_eq!(config.endpoint, "http://override.example.com");
        assert_eq!(config.token().unwrap().as_deref(), Some("override-token"));
        assert_eq!(cache.as_str(), "foo");
    }

    #[test]
    fn endpoint_override_defines_an_unconfigured_qualified_server() {
        let data = ConfigData {
            endpoint_override: Some("http://override.example.com".to_owned()),
            ..Default::default()
        };

        let (name, config, _) = data.resolve_cache(&qualified_cache()).unwrap();
        assert_eq!(name.as_str(), "srv");
        assert_eq!(config.endpoint, "http://override.example.com");
        assert_eq!(config.token().unwrap(), None);
    }

    #[test]
    fn overrides_take_precedence_over_the_config_file() {
        let mut data = configured();
        data.endpoint_override = Some("http://override.example.com".to_owned());
        data.token_override = Some("override-token".to_owned());

        let (name, config, _) = data.resolve_cache(&bare_cache()).unwrap();
        assert_eq!(name.as_str(), "srv");
        assert_eq!(config.endpoint, "http://override.example.com");
        assert_eq!(config.token().unwrap().as_deref(), Some("override-token"));
    }

    #[test]
    fn endpoint_override_keeps_the_configured_token() {
        let mut data = configured();
        data.endpoint_override = Some("http://override.example.com".to_owned());

        let (_, config, _) = data.resolve_cache(&qualified_cache()).unwrap();
        assert_eq!(config.endpoint, "http://override.example.com");
        assert_eq!(config.token().unwrap().as_deref(), Some("configured-token"));
    }

    #[test]
    fn token_override_alone_still_requires_a_configured_server() {
        let data = ConfigData {
            token_override: Some("override-token".to_owned()),
            ..Default::default()
        };

        assert!(data.resolve_cache(&bare_cache()).is_err());
        assert!(data.resolve_cache(&qualified_cache()).is_err());
    }

    #[test]
    fn overrides_are_not_serialized_to_the_config_file() {
        let mut data = configured();
        data.endpoint_override = Some("http://override.example.com".to_owned());
        data.token_override = Some("override-token".to_owned());

        let serialized = toml::to_string(&data).unwrap();
        assert!(!serialized.contains("override.example.com"));
        assert!(!serialized.contains("override-token"));
        assert!(serialized.contains("configured-token"));
    }
}
