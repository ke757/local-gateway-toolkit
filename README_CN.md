# local-gateway

基于 Rust 构建的轻量级本地服务网关工具包，专为桌面端应用设计，提供 API 网关、服务治理和进程管理等核心能力。

## 项目背景

随着自托管应用的普及，越来越多的项目采用 Python、Node.js 等技术栈构建服务后端。这些服务虽然具备跨平台运行能力，但从服务器容器环境迁移到桌面端时，往往需要舍弃部分基础中间件，从而面临多服务治理、网关路由、进程间通信等挑战。

本项目旨在提供一个轻量化的桌面服务运行工具包，帮助开发者在桌面环境中集中管理多个服务进程，实现从服务器到桌面端的平滑迁移。

## 项目定位

local-gateway 定位为**桌面端服务基础设施（内核）**，作为基础运行层为业务插件服务器提供进程管理、网络代理和服务编排能力。通过这一抽象层，开发者可以在不影响业务开发效率的前提下，将自托管应用的业务模块无缝迁移至桌面端环境。

项目采用模板化设计，用户可根据具体应用需求进行灵活调整和扩展。

## 设计原则

- **脱离容器依赖**：让服务直接在桌面环境中运行，无需容器化部署
- **核心功能最小化**：聚焦基础设施，与业务逻辑解耦
- **保持开发效率**：依赖轻量，不增加业务开发负担

## 核心功能

### 🔌 本地回环网关
- 前端 HTTP 反向代理与请求路由
- WebSocket 双向转发（兼容 Socket.IO）
- 自动端口分配与服务发现
- 最长前缀匹配路由策略

### 🛡️ 服务治理
- 服务生命周期管理（启动、监控、关闭）
- 健康检查与可用性标记
- 优先级排序与依赖编排
- 优雅关闭与超时强制终止

### ⚙️ 配置管理
- TOML 格式配置文件
- 运行时占位符替换（端口、路径等）
- 配置校验与热加载支持

## 技术栈

- **异步运行时**：Tokio
- **Web 框架**：Axum + Tower HTTP
- **HTTP 客户端**：Reqwest + Hyper
- **WebSocket**：tokio-tungstenite
- **配置解析**：Serde + TOML
- **日志系统**：Tracing
- **错误处理**：thiserror + anyhow

## 项目结构

```
local-gateway/
├── Cargo.toml                              # 项目依赖与构建配置
├── config/
│   └── gateway.toml                        # 服务定义与网关配置
├── src/
│   ├── main.rs                             # 入口：CLI 解析 → 配置加载 → 服务启动
│   ├── config.rs                           # 配置反序列化、校验与占位符替换
│   ├── error.rs                            # 错误类型定义（应用层 + HTTP 响应层）
│   ├── gateway/
│   │   ├── mod.rs                          # 网关核心：路由组装、服务启动、优雅关闭
│   │   ├── proxy.rs                        # HTTP 反向代理 + WebSocket 双向转发
│   │   └── state.rs                        # 网关状态：服务注册表、路由匹配、可用性管理
│   ├── governance/
│   │   ├── mod.rs                          # ServiceManager：全生命周期协调器
│   │   ├── port_manager.rs                 # 端口扫描与动态分配
│   │   └── shutdown.rs                     # ShutdownCoordinator：优雅关闭策略
│   └── service/
│       ├── mod.rs                          # Service trait：可扩展的服务抽象
│       ├── backend.rs                      # BackendService：进程管理 + 健康检查
│       └── frontend.rs                     # FrontendService：前端应用启动与监控
```

## 快速开始

### 环境要求

- Rust 1.75+（Edition 2024）
- Windows / macOS / Linux

### 编译运行

```bash
# 克隆项目
git clone <repository-url>
cd local-gateway

# 编译
cargo build --release

# 运行（使用默认配置）
cargo run

# 使用自定义配置文件
cargo run -- path/to/your/config.toml
```

### 配置示例

编辑 `config/gateway.toml` 定义你的服务：

```toml
[gateway]
host = "127.0.0.1"
port = 0                              # 0 = 自动分配可用端口

[shutdown]
graceful_timeout_secs = 30            # 优雅关闭超时时间

# 后端服务（按优先级启动，数值越小越先启动）
[[service]]
id = "backend-api"
name = "Backend API Service"
type = "backend"
priority = 10
executable = "./services/api-server.exe"
work_dir = "./services"
args = ["--port", "{port}"]           # {port} 运行时自动替换
health_endpoint = "/health"
health_check_interval_ms = 3000
startup_timeout_secs = 30
route_prefix = "/api"

# 前端服务（始终最后启动）
[[service]]
id = "frontend"
name = "Electron Frontend"
type = "frontend"
priority = 100
executable = "C:/electron/electron.exe"
work_dir = "./frontend"
args = ["--gateway-port", "{gateway_port}"]
```

## 工作原理

```
┌─────────────────────────────────────────────────┐
│              Service Manager                     │
│                                                 │
│  1. 加载配置 → 2. 分配端口 → 3. 启动网关         │
│  4. 按优先级启动后端服务 → 5. 启动前端服务        │
│  6. 监控健康状态 → 7. 优雅关闭                   │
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

## 许可证

本项目采用 MIT 许可证 - 详见 [LICENSE](LICENSE) 文件

## 贡献

欢迎提交 Issue 和 Pull Request！