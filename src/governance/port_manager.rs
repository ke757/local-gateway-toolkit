use std::collections::HashSet;
use std::net::TcpListener;
use std::sync::Mutex;

use crate::error::AppError;

/// Manages port allocation for the gateway and services.
pub struct PortManager {
    allocated: Mutex<HashSet<u16>>,
}

impl PortManager {
    pub fn new() -> Self {
        Self {
            allocated: Mutex::new(HashSet::new()),
        }
    }

    /// Allocate an available port.
    ///
    /// If `preferred` is non-zero, try that port first. If it is 0 or the
    /// preferred port is unavailable, ask the OS to assign one.
    pub fn allocate(&self, preferred: u16) -> Result<u16, AppError> {
        let mut allocated = self.allocated.lock().unwrap();

        if preferred != 0 && !allocated.contains(&preferred) {
            if Self::is_available(preferred) {
                allocated.insert(preferred);
                return Ok(preferred);
            }
        }

        // Let the OS pick a free port
        for _ in 0..10 {
            let port = Self::find_available_port()?;
            if !allocated.contains(&port) {
                allocated.insert(port);
                return Ok(port);
            }
        }

        Err(AppError::Port(
            "failed to allocate an available port after 10 attempts".into(),
        ))
    }

    /// Release a previously allocated port.
    pub fn release(&self, port: u16) {
        let mut allocated = self.allocated.lock().unwrap();
        allocated.remove(&port);
    }

    fn is_available(port: u16) -> bool {
        TcpListener::bind(("127.0.0.1", port)).is_ok()
    }

    fn find_available_port() -> Result<u16, AppError> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        // Listener drops here, releasing the port. There is a small TOCTOU
        // window, but this is acceptable for a local desktop application.
        Ok(port)
    }
}
