pub mod proxy;
pub mod state;

use std::net::SocketAddr;

use axum::Router;
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;
use tracing::info;

use crate::config::GatewayConfig;
use crate::error::AppError;
use crate::gateway::proxy::proxy_handler;
use crate::gateway::state::GatewayState;

/// The API gateway server.
///
/// Routes all incoming requests to the appropriate backend service based on
/// path prefix matching. Supports both HTTP and WebSocket (including Socket.IO)
/// transparent proxying.
pub struct Gateway {
    config: GatewayConfig,
    state: GatewayState,
}

impl Gateway {
    pub fn new(config: GatewayConfig, state: GatewayState) -> Self {
        Self { config, state }
    }

    /// Start the gateway HTTP server.
    ///
    /// Returns the actual bound address (useful when port=0 for auto-assign)
    /// and a `GatewayHandle` that can be used to trigger graceful shutdown.
    pub async fn start(self) -> Result<(SocketAddr, GatewayHandle), AppError> {
        let app = Router::new()
            .fallback(proxy_handler)
            .layer(TraceLayer::new_for_http())
            .with_state(self.state);

        let listener =
            TcpListener::bind(format!("{}:{}", self.config.host, self.config.port)).await?;
        let addr = listener.local_addr()?;

        info!(address = %addr, "gateway listening");

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();

        let handle = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await
                .ok();
        });

        Ok((
            addr,
            GatewayHandle {
                shutdown_tx: Some(shutdown_tx),
                join_handle: handle,
            },
        ))
    }
}

/// Handle for controlling the running gateway server.
pub struct GatewayHandle {
    shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
    join_handle: tokio::task::JoinHandle<()>,
}

impl GatewayHandle {
    /// Signal the gateway to stop accepting new connections and shut down
    /// gracefully.
    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        let _ = self.join_handle.await;
    }
}
