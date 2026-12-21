//! Global CLI Setup.

use std::env;

use anyhow::{Result, anyhow};
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use enum_as_inner::EnumAsInner;

use crate::command::admin::{self, Admin};
use crate::command::cache::{self, Cache};
use crate::command::get_closure::{self, GetClosure};
use crate::command::login::{self, Login};
use crate::command::push::{self, Push};
use crate::command::r#use::{self, Use};
use crate::command::watch_store::{self, WatchStore};

/// Celler binary cache client.
#[derive(Debug, Parser)]
#[clap(version)]
#[clap(propagate_version = true)]
pub struct Opts {
    /// Endpoint of the Celler server to talk to.
    ///
    /// This overrides the endpoint from the configuration file, so
    /// commands can be used without a configuration file (for example,
    /// from a wrapper script). It can also be set with the
    /// `CELLER_ENDPOINT` environment variable.
    #[clap(long, env = "CELLER_ENDPOINT", global = true, value_name = "URL")]
    pub endpoint: Option<String>,

    /// Access token for the Celler server.
    ///
    /// This overrides the token from the configuration file, so
    /// commands can be used without storing a token in the
    /// configuration file. Prefer the `CELLER_TOKEN` environment
    /// variable over this option, as command-line arguments can be
    /// visible to other processes.
    #[clap(
        long,
        env = "CELLER_TOKEN",
        global = true,
        hide_env_values = true,
        value_name = "TOKEN"
    )]
    pub token: Option<String>,

    #[clap(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand, EnumAsInner)]
pub enum Command {
    Login(Login),
    Use(Use),
    Push(Push),
    Cache(Cache),
    WatchStore(WatchStore),
    Admin(Admin),

    #[clap(hide = true)]
    GetClosure(GetClosure),
}

/// Generate shell autocompletion files.
#[derive(Debug, Parser)]
pub struct GenCompletions {
    /// The shell to generate autocompletion files for.
    shell: Shell,
}

pub async fn run() -> Result<()> {
    // https://github.com/clap-rs/clap/issues/1335
    if let Some("gen-completions") = env::args().nth(1).as_deref() {
        return gen_completions(env::args().nth(2)).await;
    }

    let opts = Opts::parse();

    match opts.command {
        Command::Login(_) => login::run(opts).await,
        Command::Use(_) => r#use::run(opts).await,
        Command::Push(_) => push::run(opts).await,
        Command::Cache(_) => cache::run(opts).await,
        Command::WatchStore(_) => watch_store::run(opts).await,
        Command::GetClosure(_) => get_closure::run(opts).await,
        Command::Admin(_) => admin::run(opts).await,
    }
}

async fn gen_completions(shell: Option<String>) -> Result<()> {
    let shell: Shell = shell
        .ok_or_else(|| anyhow!("Must specify a shell."))?
        .parse()
        .unwrap();

    clap_complete::generate(
        shell,
        &mut Opts::command(),
        "celler",
        &mut std::io::stdout(),
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[test]
    fn global_endpoint_and_token_before_the_subcommand() {
        let opts = Opts::try_parse_from([
            "celler",
            "--endpoint",
            "http://example.com",
            "--token",
            "secret",
            "cache",
            "info",
            "foo",
        ])
        .unwrap();

        assert_eq!(opts.endpoint.as_deref(), Some("http://example.com"));
        assert_eq!(opts.token.as_deref(), Some("secret"));
    }

    #[test]
    fn global_endpoint_and_token_after_the_subcommand() {
        let opts = Opts::try_parse_from([
            "celler",
            "cache",
            "info",
            "foo",
            "--endpoint",
            "http://example.com",
            "--token",
            "secret",
        ])
        .unwrap();

        assert_eq!(opts.endpoint.as_deref(), Some("http://example.com"));
        assert_eq!(opts.token.as_deref(), Some("secret"));
    }
}
