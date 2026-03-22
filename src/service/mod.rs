pub mod backend;
pub mod frontend;

use std::time::Duration;

use crate::config::ServiceType;
use crate::error::AppError;

/// Represents the runtime state of a managed service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceState {
    Created,
    Starting,
    Running,
    Stopping,
    Stopped,
    Failed(String),
}

/// Core abstraction for a managed service.
///
/// Different service types (backend, frontend, and future types) implement this
/// trait. The `ServiceManager` drives the lifecycle through these methods.
pub trait Service: Send {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn service_type(&self) -> ServiceType;
    fn priority(&self) -> i32;
    fn route_prefix(&self) -> Option<&str>;
    fn assigned_port(&self) -> Option<u16>;
    fn state(&self) -> &ServiceState;

    /// Start the service process.
    ///
    /// * `port` - The port allocated for this service (0 for services that
    ///   don't listen, e.g. frontend).
    /// * `gateway_port` - The gateway's listening port, passed to the service
    ///   via CLI args.
    fn start(
        &mut self,
        port: u16,
        gateway_port: u16,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Graceful stop: send a shutdown signal and wait up to `timeout`.
    fn stop(
        &mut self,
        timeout: Duration,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Force-kill the process immediately.
    fn kill(&mut self) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Check whether the service is healthy.
    ///
    /// Backend services perform an HTTP health-check; frontend services check
    /// whether the process is still alive.
    fn health_check(&mut self) -> impl Future<Output = Result<bool, AppError>> + Send;

    /// Block until the service reports healthy, or until `timeout` elapses.
    fn wait_ready(
        &mut self,
        timeout: Duration,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Check whether the underlying process is still running.
    fn is_running(&mut self) -> bool;
}
