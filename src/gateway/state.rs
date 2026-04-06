use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// Describes a backend service target that the gateway can proxy to.
#[derive(Debug, Clone)]
pub struct ServiceTarget {
    pub service_id: String,
    pub host: String,
    pub port: u16,
    pub available: bool,
}

/// A single route entry mapping a path prefix to a backend target.
/// 单一路由条目，将路径前缀映射到后端目标。
#[derive(Debug, Clone)]
pub struct RouteEntry {
    pub prefix: String,
    pub target: ServiceTarget,
}

/// Shared gateway state holding the routing table.
/// 网关共享状态，保存路由表。
/// 
/// The routing table is pre-populated at startup with all backend services
/// marked as unavailable. As each service passes its health check, it is marked
/// available. Requests to unavailable services receive 503.
#[derive(Debug, Clone)]
pub struct GatewayState {
    /// Routes indexed by service_id, sorted by prefix length (longest first)
    /// for longest-prefix matching.
    routes: Arc<RwLock<Vec<RouteEntry>>>,
    /// Quick lookup: service_id -> index in routes vec
    index: Arc<RwLock<HashMap<String, usize>>>,
}

impl GatewayState {
    pub fn new() -> Self {
        Self {
            routes: Arc::new(RwLock::new(Vec::new())),
            index: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// 注册一个后端服务路由。初始状态标记为 unavailable.
    pub fn register(&self, service_id: &str, prefix: &str, port: u16) {
        let mut routes = self.routes.write().unwrap();
        let mut index = self.index.write().unwrap();

        let entry = RouteEntry {
            prefix: prefix.to_string(),
            target: ServiceTarget {
                service_id: service_id.to_string(),
                host: "127.0.0.1".to_string(),
                port,
                available: false,
            },
        };

        let idx = routes.len();
        routes.push(entry);
        index.insert(service_id.to_string(), idx);

        // Keep routes sorted by prefix length descending (longest prefix first).
        routes.sort_by(|a, b| b.prefix.len().cmp(&a.prefix.len()));

        // Rebuild index after sort
        index.clear();
        for (i, route) in routes.iter().enumerate() {
            index.insert(route.target.service_id.clone(), i);
        }
    }

    /// Mark a service as available or unavailable.
    pub fn set_available(&self, service_id: &str, available: bool) {
        let index = self.index.read().unwrap();
        if let Some(&idx) = index.get(service_id) {
            let mut routes = self.routes.write().unwrap();
            if let Some(entry) = routes.get_mut(idx) {
                entry.target.available = available;
            }
        }
    }

    /// Find the backend target for a given request path using longest-prefix
    /// matching.
    ///
    /// Returns `(route_entry, remaining_path)` where `remaining_path` is the
    /// part of the path after the prefix.
    pub fn resolve(&self, path: &str) -> Option<(ServiceTarget, String)> {
        let routes = self.routes.read().unwrap();
        for entry in routes.iter() {
            if path.starts_with(&entry.prefix) {
                let remaining = &path[entry.prefix.len()..];
                // Ensure the match is at a path boundary
                if remaining.is_empty() || remaining.starts_with('/') || remaining.starts_with('?')
                {
                    return Some((entry.target.clone(), remaining.to_string()));
                }
            }
        }
        None
    }
}
