use std::time::Duration;

use tokio::process::{Child, Command};
use tracing::info;

use crate::config::{self, ServiceConfig, ServiceType};
use crate::error::AppError;
use crate::service::{Service, ServiceState};

/// A frontend service: an Electron application launched via `electron.exe` with
/// an app directory. The process's exit signals the entire application to shut
/// down.
pub struct FrontendService {
    config: ServiceConfig,
    state: ServiceState,
    child: Option<Child>,
}

impl FrontendService {
    pub fn new(config: ServiceConfig) -> Self {
        Self {
            config,
            state: ServiceState::Created,
            child: None,
        }
    }

    /// Wait for the Electron process to exit and return its exit status.
    /// This is the primary mechanism for detecting that the user closed the
    /// frontend window.
    pub async fn wait_for_exit(&mut self) -> Result<std::process::ExitStatus, AppError> {
        if let Some(ref mut child) = self.child {
            let status = child.wait().await.map_err(|e| AppError::Service {
                id: self.config.id.clone(),
                msg: format!("failed to wait for frontend process: {e}"),
            })?;
            self.state = ServiceState::Stopped;
            Ok(status)
        } else {
            Err(AppError::Service {
                id: self.config.id.clone(),
                msg: "frontend process not started".into(),
            })
        }
    }
}

impl Service for FrontendService {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn name(&self) -> &str {
        &self.config.name
    }

    fn service_type(&self) -> ServiceType {
        ServiceType::Frontend
    }

    fn priority(&self) -> i32 {
        self.config.priority
    }

    fn route_prefix(&self) -> Option<&str> {
        self.config.route_prefix.as_deref()
    }

    fn assigned_port(&self) -> Option<u16> {
        // Frontend (Electron) does not listen on a port.
        None
    }

    fn state(&self) -> &ServiceState {
        &self.state
    }

    async fn start(&mut self, _port: u16, gateway_port: u16) -> Result<(), AppError> {
        info!(
            service = self.config.id,
            "starting frontend service: {}", self.config.name
        );
        self.state = ServiceState::Starting;

        let args = config::resolve_args(&self.config.args, 0, gateway_port);

        let mut cmd_args = Vec::new();
        // First argument is the app directory for Electron
        if let Some(ref app_dir) = self.config.app_directory {
            cmd_args.push(app_dir.clone());
        }
        cmd_args.extend(args);

        let child = Command::new(&self.config.executable)
            .args(&cmd_args)
            .current_dir(&self.config.work_dir)
            .spawn()
            .map_err(|e| AppError::Service {
                id: self.config.id.clone(),
                msg: format!("failed to spawn electron process: {e}"),
            })?;

        self.child = Some(child);
        self.state = ServiceState::Running;

        info!(service = self.config.id, "frontend process started");
        Ok(())
    }

    async fn stop(&mut self, timeout: Duration) -> Result<(), AppError> {
        info!(service = self.config.id, "stopping frontend service");
        self.state = ServiceState::Stopping;

        // Wait for a brief period for the process to exit naturally
        let exited = tokio::time::timeout(timeout, async {
            loop {
                if !self.is_running() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })
        .await;

        if exited.is_err() {
            self.kill().await?;
        }

        self.state = ServiceState::Stopped;
        Ok(())
    }

    async fn kill(&mut self) -> Result<(), AppError> {
        if let Some(ref mut child) = self.child {
            child.kill().await.map_err(|e| AppError::Service {
                id: self.config.id.clone(),
                msg: format!("failed to kill frontend process: {e}"),
            })?;
        }
        self.state = ServiceState::Stopped;
        Ok(())
    }

    async fn health_check(&mut self) -> Result<bool, AppError> {
        // Frontend health is simply whether the process is alive.
        Ok(self.is_running())
    }

    async fn wait_ready(&mut self, _timeout: Duration) -> Result<(), AppError> {
        // Frontend is considered ready as soon as its process is spawned.
        Ok(())
    }

    fn is_running(&mut self) -> bool {
        if let Some(ref mut child) = self.child {
            matches!(child.try_wait(), Ok(None))
        } else {
            false
        }
    }
}
