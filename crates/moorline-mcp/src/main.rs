//! moorline-mcp (bin): the stdio MCP server Claude Desktop and Claude Code start. Logs go to
//! stderr (stdout carries MCP); `MOORLINE_MCP_LOG` sets the filter (default `warn`).

use moorline_mcp::bridge::{BridgeConfig, Command, McpBridge, USAGE, parse_args};
use rmcp::ServiceExt;
use std::process::ExitCode;
use tracing::{Level, Metadata};
use tracing_subscriber::filter::{FilterExt, filter_fn};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, fmt};

const LOG_FILTER_VARIABLE: &str = "MOORLINE_MCP_LOG";
const DEFAULT_LOG_FILTER: &str = "warn";

#[tokio::main]
async fn main() -> ExitCode {
    init_logging();
    match parse_args(std::env::args_os().skip(1)) {
        Ok(Command::Serve(config)) => serve(config).await,
        Ok(Command::Version) => {
            println!("moorline-mcp {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("moorline-mcp: {message}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

async fn serve(config: BridgeConfig) -> ExitCode {
    let running = match McpBridge::new(config)
        .serve(rmcp::transport::stdio_pipes())
        .await
    {
        Ok(running) => running,
        Err(e) => {
            tracing::error!(error = %e, "the MCP client did not start a session");
            return ExitCode::FAILURE;
        }
    };
    match running.waiting().await {
        Ok(reason) => {
            tracing::debug!(?reason, "the MCP session ended");
            ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!(error = %e, "the MCP session failed");
            ExitCode::FAILURE
        }
    }
}

fn init_logging() {
    let wanted = EnvFilter::try_from_env(LOG_FILTER_VARIABLE)
        .unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER));
    let layer = fmt::layer()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_filter(wanted.and(filter_fn(no_raw_messages)));
    tracing_subscriber::registry().with(layer).init();
}

/// rmcp logs raw messages at debug and trace: file contents and command output must not reach
/// the log, whatever level the user asks for.
fn no_raw_messages(event: &Metadata<'_>) -> bool {
    !event.target().starts_with("rmcp") || *event.level() <= Level::INFO
}
