use std::time::Duration;

use tracing::{info, warn};

use crate::error::AppError;
use crate::gateway::GatewayHandle;
use crate::service::backend::BackendService;
use crate::service::Service;

/// Coordinates the graceful shutdown of all managed services.
///
/// Shutdown sequence:
/// 1. Stop the gateway (stop accepting new connections).
/// 2. Stop backend services in reverse priority order (highest priority last).
/// 3. Force-kill any process that does not exit within the timeout.
pub struct ShutdownCoordinator {
    graceful_timeout: Duration,
}

impl ShutdownCoordinator {
    pub fn new(graceful_timeout_secs: u64) -> Self {
        Self {
            graceful_timeout: Duration::from_secs(graceful_timeout_secs),
        }
    }

    /// Execute the full shutdown sequence.
    pub async fn execute(
        &self,
        gateway_handle: GatewayHandle,
        backends: &mut [BackendService],
    ) -> Result<(), AppError> {
        info!("shutdown: stopping gateway");
        gateway_handle.shutdown().await;

        // Stop backends in reverse priority order
        info!(
            count = backends.len(),
            "shutdown: stopping backend services"
        );
        for backend in backends.iter_mut().rev() {
            info!(service = backend.id(), "shutdown: stopping service");
            if let Err(e) = backend.stop(self.graceful_timeout).await {
                warn!(
                    service = backend.id(),
                    error = %e,
                    "shutdown: failed to stop service gracefully, force killing"
                );
                if let Err(e) = backend.kill().await {
                    warn!(
                        service = backend.id(),
                        error = %e,
                        "shutdown: failed to kill service"
                    );
                }
            }
        }

        info!("shutdown: all services stopped");
        Ok(())
    }
}
