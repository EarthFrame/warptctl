#![allow(clippy::uninlined_format_args)]

use clap::{Parser, Subcommand};
use std::env;
use std::process;

use warptctl::client;
use warptctl::server;

#[derive(Parser, Debug)]
#[command(
    name = "warptctl",
    about = "Node-level power measurement daemon and CLI for Warpt",
    version = env!("CARGO_PKG_VERSION")
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Run the background power measurement daemon directly
    #[arg(long, global = true)]
    daemon: bool,

    /// Target warpt daemon URL (default: http://127.0.0.1:8088 or $POWER_DAEMON_URL)
    #[arg(long, global = true)]
    daemon_url: Option<String>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Start the background power sampling and telemetry daemon
    Daemon {
        /// Listen address (overrides config, default: 127.0.0.1:8088)
        #[arg(long)]
        addr: Option<String>,
    },

    /// Show current power draw, energy since reset, and active hardware sources
    Status {
        /// Output raw JSON instead of human-readable text
        #[arg(long)]
        json: bool,
    },

    /// Run a command and measure its energy consumption (joules, Wh, kWh, cost)
    Measure {
        /// Electricity rate in $/kWh (default: 0.12)
        #[arg(long, default_value = "0.12")]
        rate: f64,

        /// Output JSON summary to stdout
        #[arg(long)]
        json: bool,

        /// Command and arguments to execute
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        cmd: Vec<String>,
    },

    /// Track persistent energy measurement sessions across multi-step jobs
    Session {
        #[command(subcommand)]
        action: SessionCommands,
    },

    /// Register this node with a self-hosted fleet aggregator
    Join {
        /// Fleet aggregator base URL (e.g. https://power.example.com)
        #[arg(long)]
        aggregator: String,

        /// One-time enrollment token issued by aggregator admin
        #[arg(long)]
        token: String,

        /// Optional stable node identifier (e.g. rack-a-01)
        #[arg(long)]
        node_id: Option<String>,
    },

    /// Inspect or modify local configuration (/etc/warpt/config.toml)
    Config {
        /// Action: show, get, or set
        action: String,

        /// Key name (e.g. daemon.sample_interval_ms, fleet.push_interval_secs)
        key: Option<String>,

        /// Value to assign (when action is 'set')
        val: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum SessionCommands {
    /// Start a persistent energy tracking session
    Start {
        /// Unique session identifier (e.g. job-123)
        session_id: String,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Query progress of an active session without ending it
    Status {
        /// Session identifier
        session_id: String,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// End a session, compute energy delta and cost, and emit JSON
    End {
        /// Session identifier
        session_id: String,
        /// Electricity rate in $/kWh (default: 0.12)
        #[arg(long, default_value = "0.12")]
        rate: f64,
        /// Keep checkpoint file after ending session
        #[arg(long)]
        keep: bool,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Clean up old session checkpoints
    Cleanup {
        /// Delete checkpoints older than N days (default: all)
        #[arg(long)]
        days: Option<u64>,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let prog = args.first().cloned().unwrap_or_default();

    // Compatibility check: invoked via 'powermeasure' symlink or alias
    if prog.ends_with("powermeasure") {
        return client::run_measure_compat().await;
    }

    // Compatibility check: invoked via 'power-client' or 'power_client' symlink or alias
    if prog.ends_with("power-client") || prog.ends_with("power_client") {
        return client::run_power_client_compat().await;
    }

    // Compatibility check: invoked via 'warpt-power-daemon' symlink or alias
    if prog.ends_with("warpt-power-daemon") {
        init_tracing();
        return server::run_daemon(None).await;
    }

    let cli = Cli::parse();
    let default_daemon_url = cli
        .daemon_url
        .or_else(|| env::var("POWER_DAEMON_URL").ok())
        .unwrap_or_else(|| "http://127.0.0.1:8088".to_string());

    if cli.daemon {
        init_tracing();
        return server::run_daemon(None).await;
    }

    match cli.command {
        Some(Commands::Daemon { addr }) => {
            init_tracing();
            server::run_daemon(addr).await
        }
        Some(Commands::Status { json }) => client::run_status(&default_daemon_url, json).await,
        Some(Commands::Measure { rate, json, cmd }) => {
            let code = client::run_measure(&default_daemon_url, rate, json, &cmd).await?;
            process::exit(code);
        }
        Some(Commands::Session { action }) => match action {
            SessionCommands::Start { session_id, json } => {
                client::run_session_start(&default_daemon_url, &session_id, json).await
            }
            SessionCommands::Status { session_id, json } => {
                client::run_session_status(&default_daemon_url, &session_id, json).await
            }
            SessionCommands::End {
                session_id,
                rate,
                keep,
                json,
            } => client::run_session_end(&default_daemon_url, &session_id, rate, keep, json).await,
            SessionCommands::Cleanup { days } => client::run_session_cleanup(days),
        },
        Some(Commands::Join {
            aggregator,
            token,
            node_id,
        }) => client::run_join(&aggregator, &token, node_id.as_deref()).await,
        Some(Commands::Config { action, key, val }) => {
            client::run_config_cmd(&action, key.as_deref(), val.as_deref())
        }
        None => {
            // Default: try status; if daemon is offline, print status error with help
            if client::run_status(&default_daemon_url, false)
                .await
                .is_err()
            {
                println!(
                    "warptctl v{} — Node-level power measurement daemon & CLI\n",
                    env!("CARGO_PKG_VERSION")
                );
                println!("Daemon not reachable at {}.", default_daemon_url);
                println!("  Run daemon:     warptctl daemon");
                println!("  Measure job:    warptctl measure -- <cmd...>");
                println!("  Track session:  warptctl session start <id>");
                println!("  Join fleet:     warptctl join --aggregator <URL> --token <TOKEN>");
                println!("  Help:           warptctl --help");
            }
            Ok(())
        }
    }
}

fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_env("RUST_LOG")
                .add_directive("info".parse().unwrap()),
        )
        .init();
}
