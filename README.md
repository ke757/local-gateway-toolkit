# local-gateway

一个适用于快速搭建桌面端运行的API网关+服务治理的rust模板项目；

## 背景
在将自托管的服务器应用迁移至桌面端或将脚本程序进行服务化升级时常常面临需要一个支持自定义的轻量化的服务运行基础环境。本项目是一个桌面端实现的中心化的本地简单服务网格，做为基础服务为业务脚本服务器（插件）提供桌面端进程运行支持。从而支持在不影响开发效率的情况下将自托管的服务器应用业务模块平行迁移至桌面端。作为简单的模板代码，推荐根据应用具体部署需求做调整。

## 主要功能
- 本地回环网关
- 服务治理
- 全局配置管理

## 项目结构
```
local-gateway/
├── Cargo.toml
├── config/
│   └── gateway.toml                # TOML 配置文件（服务定义 + 网关 + 关闭策略）
└── src/
    ├── main.rs                     # 入口：CLI 参数解析 → 加载配置 → 启动 ServiceManager
    ├── config.rs                   # 配置反序列化、校验、占位符替换
    ├── error.rs                    # AppError（应用层）+ GatewayError（HTTP 响应层）
    ├── governance/
    │   ├── mod.rs                  # ServiceManager：生命周期协调（网关→后端→前端→监控→关闭）
    │   ├── port_manager.rs         # 端口扫描与分配（TcpListener::bind(:0)）
    │   └── shutdown.rs             # ShutdownCoordinator：停网关→逆序停后端（信号+超时kill）
    ├── service/
    │   ├── mod.rs                  # Service trait：可扩展的服务抽象
    │   ├── backend.rs              # BackendService：进程启动 + 健康检查 + CTRL_BREAK_EVENT 关闭
    │   └── frontend.rs             # FrontendService：Electron 启动 + 进程退出监控
    └── gateway/
        ├── mod.rs                  # Gateway：axum 路由组装 + 服务器启动 + graceful shutdown
        ├── proxy.rs                # HTTP 反向代理 + WebSocket 双向转发（Socket.IO 兼容）
        └── state.rs                # GatewayState：服务注册表，最长前缀匹配，可用性标记
```