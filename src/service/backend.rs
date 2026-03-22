use std::time::Duration;

use tokio::process::{Child, Command};
use tracing::{debug, info, warn};

use crate::config::{self, ServiceConfig, ServiceType};
use crate::error::AppError;
use crate::service::{Service, ServiceState};

/// A backend service: a standalone `.exe` process that listens on an assigned
/// port and exposes an HTTP health-check endpoint.
pub struct BackendService {
    config: ServiceConfig,
    state: ServiceState,
    port: Option<u16>,
    child: Option<Child>,
    http_client: reqwest::Client,
}

impl BackendService {
    pub fn new(config: ServiceConfig) -> Self {
        Self {
            config,
            state: ServiceState::Created,
            port: None,
            child: None,
            http_client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .expect("failed to build reqwest client"),
        }
    }

    fn health_url(&self) -> String {
        let endpoint = self.config.health_endpoint.as_deref().unwrap_or("/health");
        format!("http://127.0.0.1:{}{endpoint}", self.port.unwrap_or(0))
    }

    fn health_interval(&self) -> Duration {
        Duration::from_millis(self.config.health_check_interval_ms.unwrap_or(3000))
    }

    fn startup_timeout(&self) -> Duration {
        Duration::from_secs(self.config.startup_timeout_secs.unwrap_or(30))
    }
}

impl Service for BackendService {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn name(&self) -> &str {
        &self.config.name
    }

    fn service_type(&self) -> ServiceType {
        ServiceType::Backend
    }

    fn priority(&self) -> i32 {
        self.config.priority
    }

    fn route_prefix(&self) -> Option<&str> {
        self.config.route_prefix.as_deref()
    }

    fn assigned_port(&self) -> Option<u16> {
        self.port
    }

    fn state(&self) -> &ServiceState {
        &self.state
    }

    async fn start(&mut self, port: u16, gateway_port: u16) -> Result<(), AppError> {
        info!(
            service = self.config.id,
            port, "starting backend service: {}", self.config.name
        );
        self.state = ServiceState::Starting;
        self.port = Some(port);

        let args = config::resolve_args(&self.config.args, port, gateway_port);

        let mut cmd = Command::new(&self.config.executable);
        cmd.args(&args).current_dir(&self.config.work_dir);

        // On Windows, create a new process group so we can send CTRL_BREAK_EVENT
        // to this process without affecting ourselves.
        #[cfg(windows)]
        {
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
        }

        let child = cmd.spawn().map_err(|e| AppError::Service {
            id: self.config.id.clone(),
            msg: format!("failed to spawn process: {e}"),
        })?;

        self.child = Some(child);
        self.state = ServiceState::Running;

        info!(service = self.config.id, "process spawned, waiting for health check");
        Ok(())
    }

    async fn stop(&mut self, timeout: Duration) -> Result<(), AppError> {
        info!(service = self.config.id, "stopping backend service");
        self.state = ServiceState::Stopping;

        if let Some(ref child) = self.child {
            // Send CTRL_BREAK_EVENT on Windows
            #[cfg(windows)]
            {
                if let Some(pid) = child.id() {
                    send_ctrl_break(pid);
                }
            }

            // Wait for the process to exit within timeout
            let wait_result = tokio::time::timeout(timeout, async {
                // We need mutable access — take ownership temporarily
                loop {
                    if !self.is_running() {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            })
            .await;

            if wait_result.is_err() {
                warn!(service = self.config.id, "graceful shutdown timed out, force killing");
                self.kill().await?;
            }
        }

        self.state = ServiceState::Stopped;
        Ok(())
    }

    async fn kill(&mut self) -> Result<(), AppError> {
        if let Some(ref mut child) = self.child {
            child.kill().await.map_err(|e| AppError::Service {
                id: self.config.id.clone(),
                msg: format!("failed to kill process: {e}"),
            })?;
        }
        self.state = ServiceState::Stopped;
        Ok(())
    }

    async fn health_check(&mut self) -> Result<bool, AppError> {
        let url = self.health_url();
        match self.http_client.get(&url).send().await {
            Ok(resp) => Ok(resp.status().is_success()),
            Err(_) => Ok(false),
        }
    }

    async fn wait_ready(&mut self, timeout: Duration) -> Result<(), AppError> {
        let interval = self.health_interval();
        let deadline = tokio::time::Instant::now() + timeout;

        loop {
            if tokio::time::Instant::now() >= deadline {
                self.state = ServiceState::Failed("health check timeout".into());
                return Err(AppError::Service {
                    id: self.config.id.clone(),
                    msg: format!(
                        "service did not become healthy within {}s",
                        timeout.as_secs()
                    ),
                });
            }

            // If the process has already exited, fail immediately
            if !self.is_running() {
                self.state = ServiceState::Failed("process exited unexpectedly".into());
                return Err(AppError::Service {
                    id: self.config.id.clone(),
                    msg: "process exited before becoming healthy".into(),
                });
            }

            match self.health_check().await {
                Ok(true) => {
                    info!(service = self.config.id, "health check passed");
                    return Ok(());
                }
                _ => {
                    debug!(service = self.config.id, "health check not ready, retrying...");
                    tokio::time::sleep(interval).await;
                }
            }
        }
    }

    fn is_running(&mut self) -> bool {
        if let Some(ref mut child) = self.child {
            // try_wait returns Ok(Some(status)) if exited, Ok(None) if still running
            matches!(child.try_wait(), Ok(None))
        } else {
            false
        }
    }
}

/// Send CTRL_BREAK_EVENT to a process group on Windows.
#[cfg(windows)]
fn send_ctrl_break(pid: u32) {
    use tracing::error;
    unsafe {
        let result = windows_sys::Win32::System::Console::GenerateConsoleCtrlEvent(
            windows_sys::Win32::System::Console::CTRL_BREAK_EVENT,
            pid,
        );
        if result == 0 {
            error!(pid, "failed to send CTRL_BREAK_EVENT");
        } else {
            info!(pid, "sent CTRL_BREAK_EVENT");
        }
    }
}
