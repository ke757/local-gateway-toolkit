use std::path::Path;

use serde::Deserialize;

use crate::error::AppError;

#[derive(Debug, Deserialize)]
pub struct AppConfig {
    pub gateway: GatewayConfig,
    pub shutdown: ShutdownConfig,
    #[serde(rename = "service")]
    pub services: Vec<ServiceConfig>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct GatewayConfig {
    pub host: String,
    /// Port for the gateway to listen on. 0 means auto-assign.
    pub port: u16,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ShutdownConfig {
    pub graceful_timeout_secs: u64,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ServiceConfig {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub service_type: ServiceType,
    /// Startup priority. Lower values start first. Only affects ordering among
    /// backend services; the gateway always starts before all services and the
    /// frontend always starts last.
    pub priority: i32,
    pub executable: String,
    pub work_dir: String,
    /// Command-line arguments. Supports placeholders: `{port}`, `{gateway_port}`.
    #[serde(default)]
    pub args: Vec<String>,

    // -- backend specific --
    pub health_endpoint: Option<String>,
    pub health_check_interval_ms: Option<u64>,
    pub startup_timeout_secs: Option<u64>,

    // -- routing --
    pub route_prefix: Option<String>,

    // -- frontend specific --
    pub app_directory: Option<String>,
}

#[derive(Debug, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ServiceType {
    Backend,
    Frontend,
}

impl AppConfig {
    pub fn load(path: &Path) -> Result<Self, AppError> {
        let content = std::fs::read_to_string(path).map_err(|e| {
            AppError::Config(format!("failed to read config file {}: {e}", path.display()))
        })?;
        let config: AppConfig = toml::from_str(&content)
            .map_err(|e| AppError::Config(format!("failed to parse config: {e}")))?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), AppError> {
        // Ensure at most one frontend service
        let frontend_count = self
            .services
            .iter()
            .filter(|s| s.service_type == ServiceType::Frontend)
            .count();
        if frontend_count > 1 {
            return Err(AppError::Config(
                "at most one frontend service is allowed".into(),
            ));
        }

        // Ensure route_prefix values are unique among backend services
        let mut prefixes = std::collections::HashSet::new();
        for svc in &self.services {
            if let Some(prefix) = &svc.route_prefix {
                if !prefixes.insert(prefix.as_str()) {
                    return Err(AppError::Config(format!(
                        "duplicate route_prefix: {prefix}"
                    )));
                }
            }
        }

        // Validate backend services have required fields
        for svc in &self.services {
            if svc.service_type == ServiceType::Backend {
                if svc.health_endpoint.is_none() {
                    return Err(AppError::Config(format!(
                        "backend service '{}' must have health_endpoint",
                        svc.id
                    )));
                }
                if svc.route_prefix.is_none() {
                    return Err(AppError::Config(format!(
                        "backend service '{}' must have route_prefix",
                        svc.id
                    )));
                }
            }
            if svc.service_type == ServiceType::Frontend && svc.app_directory.is_none() {
                return Err(AppError::Config(format!(
                    "frontend service '{}' must have app_directory",
                    svc.id
                )));
            }
        }

        Ok(())
    }

    /// Return backend service configs sorted by priority (ascending).
    pub fn backend_services(&self) -> Vec<&ServiceConfig> {
        let mut backends: Vec<&ServiceConfig> = self
            .services
            .iter()
            .filter(|s| s.service_type == ServiceType::Backend)
            .collect();
        backends.sort_by_key(|s| s.priority);
        return backends;
    }

    /// Return the frontend service config, if any.
    pub fn frontend_service(&self) -> Option<&ServiceConfig> {
        self.services
            .iter()
            .find(|s| s.service_type == ServiceType::Frontend)
    }
}

/// Replace placeholders in args with actual runtime values.
/// 将参数中的占位符替换为实际的运行时值
pub fn resolve_args(args: &[String], port: u16, gateway_port: u16) -> Vec<String> {
    args.iter()
        .map(|arg| {
            arg.replace("{port}", &port.to_string())
                .replace("{gateway_port}", &gateway_port.to_string())
        })
        .collect()
}
