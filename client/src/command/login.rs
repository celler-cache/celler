use anyhow::Result;
use clap::Parser;

use crate::cache::ServerName;
use crate::cli::Opts;
use crate::config::{Config, ServerConfig, ServerTokenConfig};

/// Log into a Celler server.
#[derive(Debug, Parser)]
pub struct Login {
    /// Name of the server.
    name: ServerName,

    /// Endpoint of the server.
    endpoint: String,

    /// Access token.
    #[clap(env = "CELLER_TOKEN", hide_env_values = true)]
    token: Option<String>,

    /// Set the server as the default.
    #[clap(long)]
    set_default: bool,
}

pub async fn run(opts: Opts) -> Result<()> {
    let sub = opts.command.as_login().unwrap();
    let mut config = Config::load()?;

    // The token may also be given with the global --token option
    // (which reads CELLER_TOKEN like the argument below).
    let token = sub.token.clone().or_else(|| opts.token.clone());
    let endpoint = sub.endpoint.clone();

    if let Some(server) = config.servers.get_mut(&sub.name) {
        eprintln!("✍️ Overwriting server \"{}\"", sub.name.as_str());

        server.endpoint = endpoint;

        if let Some(token) = &token {
            server.token = Some(ServerTokenConfig::Raw {
                token: token.clone(),
            });
        }
    } else {
        eprintln!("✍️ Configuring server \"{}\"", sub.name.as_str());

        config.servers.insert(
            sub.name.to_owned(),
            ServerConfig {
                endpoint,
                token: token.map(|token| ServerTokenConfig::Raw { token }),
            },
        );
    }

    if sub.set_default || config.servers.len() == 1 {
        config.default_server = Some(sub.name.to_owned());
    }

    config.save()
}
