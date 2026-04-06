mod config;
mod error;
mod gateway;
mod governance;
mod service;

use std::path::PathBuf;
use tracing::info;

use crate::config::AppConfig;
use crate::gateway::state::GatewayState;
use crate::governance::port_manager::PortManager;
use crate::governance::ServiceManager;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // Parse CLI: optional config file path
    let config_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("config/gateway.toml"));

    // Read configuration and start
    info!(config = %config_path.display(), "loading configuration");
    let config = AppConfig::load(&config_path)?;

    let port_manager = PortManager::new();
    let gateway_state = GatewayState::new();

    let manager = ServiceManager::new(config, port_manager, gateway_state);
    manager.run().await?;

    Ok(())
}
