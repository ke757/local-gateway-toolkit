pub mod port_manager;
pub mod shutdown;

use std::time::Duration;

use tracing::{error, info, warn};

use crate::config::AppConfig;
use crate::error::AppError;
use crate::gateway::state::GatewayState;
use crate::gateway::Gateway;
use crate::governance::port_manager::PortManager;
use crate::governance::shutdown::ShutdownCoordinator;
use crate::service::backend::BackendService;
use crate::service::frontend::FrontendService;
use crate::service::Service;

/// The central coordinator that manages the full lifecycle of all services
/// and the gateway.
///
/// Lifecycle: start gateway → start backends → start frontend → monitor →
/// shutdown.
pub struct ServiceManager {
    config: AppConfig,
    port_manager: PortManager,
    gateway_state: GatewayState,
}

impl ServiceManager {
    pub fn new(config: AppConfig, port_manager: PortManager, gateway_state: GatewayState) -> Self {
        Self {
            config,
            port_manager,
            gateway_state,
        }
    }

    /// Run the full application lifecycle. This method blocks until the
    /// frontend process exits (or all services are shut down).
    pub async fn run(self) -> Result<(), AppError> {
        // 1. Allocate gateway port & pre-register routes
        let gateway_port = self.port_manager.allocate(self.config.gateway.port)?;
        info!(port = gateway_port, "allocated gateway port");

        // Allocate ports for backend services and register routes
        let backend_configs = self.config.backend_services();
        let mut backend_ports = Vec::new();
        for svc in &backend_configs {
            let port = self.port_manager.allocate(0)?;
            info!(service = svc.id, port, "allocated port for backend service");
            self.gateway_state
                .register(&svc.id, svc.route_prefix.as_deref().unwrap(), port);
            backend_ports.push(port);
        }

        // 2. Start gateway
        let gateway = Gateway::new(
            crate::config::GatewayConfig {
                host: self.config.gateway.host.clone(),
                port: gateway_port,
            },
            self.gateway_state.clone(),
        );
        let (addr, gateway_handle) = gateway.start().await?;
        info!(address = %addr, "gateway started");

        // 3. Start backend services in priority order
        let mut backends: Vec<BackendService> = Vec::new();
        for (i, svc_config) in backend_configs.iter().enumerate() {
            let port = backend_ports[i];
            let mut backend = BackendService::new((*svc_config).clone());

            if let Err(e) = backend.start(port, gateway_port).await {
                error!(service = svc_config.id, error = %e, "failed to start backend service");
                // Continue starting other services
                backends.push(backend);
                continue;
            }

            let timeout = Duration::from_secs(svc_config.startup_timeout_secs.unwrap_or(30));
            match backend.wait_ready(timeout).await {
                Ok(()) => {
                    self.gateway_state.set_available(&svc_config.id, true);
                    info!(service = svc_config.id, "backend service is ready");
                }
                Err(e) => {
                    warn!(
                        service = svc_config.id,
                        error = %e,
                        "backend service failed health check, marked unavailable"
                    );
                }
            }

            backends.push(backend);
        }

        // 4. Start health check background tasks
        let gateway_state_clone = self.gateway_state.clone();
        let health_check_handle = Self::spawn_health_checks(&backends, gateway_state_clone);

        // 5. Start frontend
        let frontend_config = self.config.frontend_service();
        let mut frontend = match frontend_config {
            Some(cfg) => {
                let mut frontend = FrontendService::new(cfg.clone());
                frontend.start(0, gateway_port).await?;
                info!("frontend started, monitoring for exit");
                Some(frontend)
            }
            None => {
                info!("no frontend service configured, waiting for ctrl-c");
                None
            }
        };

        // 6. Wait for shutdown trigger
        if let Some(ref mut fe) = frontend {
            // Wait for frontend to exit
            let status = fe.wait_for_exit().await;
            info!(status = ?status, "frontend exited, initiating shutdown");
        } else {
            // No frontend: wait for ctrl-c
            tokio::signal::ctrl_c()
                .await
                .expect("failed to listen for ctrl-c");
            info!("ctrl-c received, initiating shutdown");
        }

        // 7. Cancel health checks
        health_check_handle.abort();

        // 8. Graceful shutdown
        let coordinator =
            ShutdownCoordinator::new(self.config.shutdown.graceful_timeout_secs);
        coordinator.execute(gateway_handle, &mut backends).await?;

        info!("application shutdown complete");
        Ok(())
    }

    /// Spawn periodic health check tasks for all running backends.
    fn spawn_health_checks(
        backends: &[BackendService],
        gateway_state: GatewayState,
    ) -> tokio::task::JoinHandle<()> {
        // Collect the info we need to do health checks without borrowing
        // the BackendService instances.
        let check_targets: Vec<(String, String)> = backends
            .iter()
            .filter_map(|b| {
                let port = b.assigned_port()?;
                let url = format!("http://127.0.0.1:{port}/health");
                let id = b.id().to_string();
                Some((id, url))
            })
            .collect();

        tokio::spawn(async move {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap();
            let mut interval = tokio::time::interval(Duration::from_secs(5));

            loop {
                interval.tick().await;
                for (id, url) in &check_targets {
                    let available = match client.get(url).send().await {
                        Ok(resp) => resp.status().is_success(),
                        Err(_) => false,
                    };
                    gateway_state.set_available(id, available);
                }
            }
        })
    }
}
