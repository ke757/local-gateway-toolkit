# local-gateway

A lightweight local service gateway toolkit built with Rust, designed for desktop applications. Provides core capabilities including API gateway, service governance, and process management.

<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.75+-orange?style=flat-square&logo=rust" alt="Rust 1.75+" />
  <img src="https://img.shields.io/badge/Framework-Axum-blue?style=flat-square" alt="Axum Framework" />
  <img src="https://img.shields.io/badge/Config-TOML-0EA5E9?style=flat-square" alt="TOML Config" />
  <img src="https://img.shields.io/badge/Runtime-Tokio-10B981?style=flat-square" alt="Tokio Runtime" />
  <img src="https://img.shields.io/badge/License-MIT-black?style=flat-square" alt="MIT License" />
</p>

<p align="center">
  <a href="#dackground">Background</a> ·
  <a href="./README_CN.md">中文文档</a>
</p>

---

<a id="dackground"></a>

## Background

With the growing popularity of self-hosted applications, an increasing number of projects use Python, Node.js, and similar technologies as service backends. While these services are inherently cross-platform, migrating them from server container environments to desktop applications often requires abandoning essential middleware, leading to challenges in multi-service governance, gateway routing, and inter-process communication.

This project aims to provide a lightweight desktop service runtime toolkit that helps developers centrally manage multiple service processes in desktop environments, enabling smooth migration from server to desktop.

## Project Vision

local-gateway serves as **desktop service infrastructure (kernel)**, providing process management, network proxy, and service orchestration capabilities as a foundational runtime layer for business plugin servers. Through this abstraction layer, developers can seamlessly migrate business modules from self-hosted applications to desktop environments without compromising development efficiency.

Designed as a template project, it can be flexibly adjusted and extended according to specific application requirements.

## Design Principles

- **Container-Free**: Run services directly in desktop environments without containerization
- **Minimal Core**: Focus on infrastructure, decoupled from business logic
- **Development Efficiency**: Lightweight dependencies, zero burden on business development

## Core Features

### 🔌 Local Loopback Gateway
- HTTP reverse proxy and request routing
- WebSocket bidirectional forwarding (Socket.IO compatible)
- Automatic port allocation and service discovery
- Longest prefix matching routing strategy

### 🛡️ Service Governance
- Service lifecycle management (startup, monitoring, shutdown)
- Health checks and availability tracking
- Priority-based ordering and dependency orchestration
- Graceful shutdown with timeout-based force termination

### ⚙️ Configuration Management
- TOML-based configuration files
- Runtime placeholder substitution (ports, paths, etc.)
- Configuration validation and hot-reload support

## Tech Stack

- **Async Runtime**: Tokio
- **Web Framework**: Axum + Tower HTTP
- **HTTP Client**: Reqwest + Hyper
- **WebSocket**: tokio-tungstenite
- **Configuration**: Serde + TOML
- **Logging**: Tracing
- **Error Handling**: thiserror + anyhow

## Project Structure

```
local-gateway/
├── Cargo.toml                              # Project dependencies and build configuration
├── config/
│   └── gateway.toml                        # Service definitions and gateway configuration
├── src/
│   ├── main.rs                             # Entry: CLI parsing → config loading → service startup
│   ├── config.rs                           # Config deserialization, validation, placeholder substitution
│   ├── error.rs                            # Error type definitions (application + HTTP response layers)
│   ├── gateway/
│   │   ├── mod.rs                          # Gateway core: routing, server startup, graceful shutdown
│   │   ├── proxy.rs                        # HTTP reverse proxy + WebSocket bidirectional forwarding
│   │   └── state.rs                        # Gateway state: service registry, routing, availability management
│   ├── governance/
│   │   ├── mod.rs                          # ServiceManager: full lifecycle coordinator
│   │   ├── port_manager.rs                 # Port scanning and dynamic allocation
│   │   └── shutdown.rs                     # ShutdownCoordinator: graceful shutdown strategy
│   └── service/
│       ├── mod.rs                          # Service trait: extensible service abstraction
│       ├── backend.rs                      # BackendService: process management + health checks
│       └── frontend.rs                     # FrontendService: frontend app startup and monitoring
```

## Quick Start

### Prerequisites

- Rust 1.75+ (Edition 2024)
- Windows / macOS / Linux

### Build & Run

```bash
# Clone the repository
git clone <repository-url>
cd local-gateway

# Build
cargo build --release

# Run with default configuration
cargo run

# Run with custom configuration file
cargo run -- path/to/your/config.toml
```

### Configuration Example

Edit `config/gateway.toml` to define your services:

```toml
[gateway]
host = "127.0.0.1"
port = 0                              # 0 = auto-assign available port

[shutdown]
graceful_timeout_secs = 30            # Graceful shutdown timeout

# Backend services (started by priority, lower = first)
[[service]]
id = "backend-api"
name = "Backend API Service"
type = "backend"
priority = 10
executable = "./services/api-server.exe"
work_dir = "./services"
args = ["--port", "{port}"]           # {port} replaced at runtime
health_endpoint = "/health"
health_check_interval_ms = 3000
startup_timeout_secs = 30
route_prefix = "/api"

# Frontend service (always started last)
[[service]]
id = "frontend"
name = "Electron Frontend"
type = "frontend"
priority = 100
executable = "C:/electron/electron.exe"
work_dir = "./frontend"
args = ["--gateway-port", "{gateway_port}"]
```

## Architecture

```
┌─────────────────────────────────────────────────┐
│              Service Manager                     │
│                                                 │
│  1. Load config → 2. Allocate ports → 3. Start gateway
│  4. Start backends by priority → 5. Start frontend
│  6. Monitor health → 7. Graceful shutdown        │
└─────────────────────────────────────────────────┘
                    ↕
┌─────────────────────────────────────────────────┐
│              Local Gateway                       │
│                                                 │
│  127.0.0.1:{port}                               │
│  ├─ /api/*        → Backend API Service         │
│  ├─ /socket.io/*  → Realtime Service            │
│  └─ HTTP + WebSocket Proxy                      │
└─────────────────────────────────────────────────┘
```

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.
