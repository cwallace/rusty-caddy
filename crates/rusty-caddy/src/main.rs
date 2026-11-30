// SPDX-License-Identifier: Apache-2.0
use std::{error::Error, fs::File, io::Read, num::NonZeroUsize, path::PathBuf, process::ExitCode};

use clap::{Parser, Subcommand};
use rusty_caddy_core::{Config, MAX_CONFIG_BYTES};
use rusty_caddy_http::{BoundServer, RuntimeOptions};

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Experimental Rust Caddy port; HTTP-only development preview"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Emit machine-readable JSON logs on stderr.
    #[arg(long, global = true)]
    log_json: bool,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the supported Caddy JSON configuration subset.
    Run {
        #[arg(long, default_value = "examples/hello.json")]
        config: PathBuf,
        /// Maximum admitted TCP connections across all servers (Rust extension).
        #[arg(long, default_value = "256")]
        max_connections: NonZeroUsize,
        /// Emit a structured event for each completed request handler.
        #[arg(long)]
        access_log: bool,
    },
    /// Parse and provision a configuration without opening network sockets.
    Validate {
        #[arg(long, default_value = "examples/hello.json")]
        config: PathBuf,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let logging = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr);
    if cli.log_json {
        logging.json().init();
    } else {
        logging.init();
    }
    match execute(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn execute(cli: Cli) -> Result<(), Box<dyn Error>> {
    let (Command::Run { ref config, .. } | Command::Validate { ref config }) = cli.command;
    let mut input = String::new();
    File::open(config)?
        .take((MAX_CONFIG_BYTES + 1) as u64)
        .read_to_string(&mut input)?;
    let prepared = Config::from_json(&input)?;
    match cli.command {
        Command::Validate { .. } => {
            println!(
                "configuration valid ({} HTTP server(s))",
                prepared.servers().len()
            );
        }
        Command::Run {
            max_connections,
            access_log,
            ..
        } => {
            // Register Unix signal handlers before opening listeners.
            #[cfg(unix)]
            let mut terminate =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
            #[cfg(unix)]
            let mut interrupt =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
            #[cfg(not(unix))]
            let interrupt = tokio::signal::ctrl_c();
            let server = BoundServer::bind_with_options(
                prepared,
                RuntimeOptions {
                    max_connections,
                    access_log,
                },
            )
            .await?;
            for address in server.addresses() {
                println!("listening on http://{address}");
            }
            let shutdown = async move {
                #[cfg(unix)]
                tokio::select! {
                    _ = interrupt.recv() => {},
                    _ = terminate.recv() => {},
                }
                #[cfg(not(unix))]
                if let Err(error) = interrupt.await {
                    tracing::error!(%error, "interrupt signal failed");
                }
                tracing::info!("shutting down HTTP listeners");
            };
            server.serve(shutdown).await?;
        }
    }
    Ok(())
}
