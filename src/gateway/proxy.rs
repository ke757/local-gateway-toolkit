use axum::body::Body;
use axum::extract::ws::Message as AxumMessage;
use axum::extract::ws::{WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Request, State};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use tokio_tungstenite::tungstenite::Message as TungsteniteMessage;
use tracing::{debug, warn};

use crate::error::GatewayError;
use crate::gateway::state::GatewayState;

/// Unified proxy handler for all incoming requests.
///
/// Resolves the target service from the request path, then either proxies as
/// HTTP or upgrades to WebSocket depending on the request headers.
pub async fn proxy_handler(
    State(state): State<GatewayState>,
    req: Request,
) -> Result<Response, GatewayError> {
    let path = req.uri().path().to_string();
    let query = req.uri().query().map(|q| q.to_string());

    // 通过最长前缀匹配解析目标服务
    let (target, remaining_path) = state
        .resolve(&path)
        .ok_or_else(|| GatewayError::RouteNotFound(path.clone()))?;

    if !target.available {
        return Err(GatewayError::ServiceUnavailable(format!(
            "service '{}' is not available",
            target.service_id
        )));
    }

    // Check for WebSocket upgrade
    if is_websocket_upgrade(&req) {
        debug!(path = %path, "websocket upgrade request detected");
        return handle_ws_upgrade(req, &target.host, target.port, &remaining_path, query).await;
    }

    // Regular HTTP proxy
    proxy_http(req, &target.host, target.port, &remaining_path, query).await
}

/// Check if the request is a WebSocket upgrade request.
fn is_websocket_upgrade(req: &Request) -> bool {
    req.headers()
        .get("upgrade")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
}

/// Proxy a regular HTTP request to the backend service.
async fn proxy_http(
    req: Request,
    host: &str,
    port: u16,
    remaining_path: &str,
    query: Option<String>,
) -> Result<Response, GatewayError> {
    let method = req.method().clone();
    let headers = req.headers().clone();

    // Build target URI
    let target_path = if remaining_path.is_empty() {
        "/".to_string()
    } else {
        remaining_path.to_string()
    };
    let target_uri = match query {
        Some(q) => format!("http://{host}:{port}{target_path}?{q}"),
        None => format!("http://{host}:{port}{target_path}"),
    };

    debug!(target = %target_uri, method = %method, "proxying HTTP request");

    // Build the outgoing request
    let mut builder = hyper::Request::builder().method(method).uri(&target_uri);

    // Copy headers, updating Host
    for (key, value) in headers.iter() {
        if key == "host" {
            continue;
        }
        builder = builder.header(key, value);
    }
    builder = builder.header("host", format!("{host}:{port}"));

    let body = req.into_body();
    let outgoing = builder
        .body(body)
        .map_err(|e| GatewayError::Proxy(format!("failed to build proxy request: {e}")))?;

    // Send using hyper client
    let client = Client::builder(TokioExecutor::new())
        .http1_preserve_header_case(true)
        .build_http();

    let response = client
        .request(outgoing)
        .await
        .map_err(|e| GatewayError::Proxy(format!("proxy request failed: {e}")))?;

    // Convert hyper response back to axum response
    let (parts, body) = response.into_parts();
    let body = Body::new(body.map_err(|e| {
        axum::Error::new(std::io::Error::new(
            std::io::ErrorKind::Other,
            e.to_string(),
        ))
    }));
    Ok(Response::from_parts(parts, body))
}

/// Handle a WebSocket upgrade by connecting to the backend WebSocket and
/// setting up bidirectional message forwarding.
async fn handle_ws_upgrade(
    req: Request,
    host: &str,
    port: u16,
    remaining_path: &str,
    query: Option<String>,
) -> Result<Response, GatewayError> {
    let target_path = if remaining_path.is_empty() {
        "/".to_string()
    } else {
        remaining_path.to_string()
    };
    let target_uri = match query {
        Some(q) => format!("ws://{host}:{port}{target_path}?{q}"),
        None => format!("ws://{host}:{port}{target_path}"),
    };

    let target_uri_clone = target_uri.clone();

    // 提取 WebSocket 升级请求
    let (mut parts, _body) = req.into_parts();
    let ws_upgrade = WebSocketUpgrade::from_request_parts(&mut parts, &())
        .await
        .map_err(|e| GatewayError::WebSocketUpgrade(format!("upgrade extraction failed: {e}")))?;
    // on_upgrade() 返回的 Response 被 Axum 发送给客户端后, Axum 内部自动完成握手
    Ok(ws_upgrade.on_upgrade(move |client_ws| async move {
        if let Err(e) = proxy_websocket(client_ws, &target_uri_clone).await {
            warn!(error = %e, "websocket proxy session ended with error");
        }
    }))
}

/// Bidirectional WebSocket proxy between the client and the backend.
/// 双向 WebSocket 代理，连接客户端和后端服务器。
async fn proxy_websocket(client_ws: WebSocket, backend_url: &str) -> Result<(), String> {
    // Connect to backend WebSocket
    let (backend_ws, _) = tokio_tungstenite::connect_async(backend_url)
        .await
        .map_err(|e| format!("failed to connect to backend websocket: {e}"))?;

    let (mut backend_sink, mut backend_stream) = backend_ws.split();
    let (mut client_sink, mut client_stream) = client_ws.split();

    // Client → Backend
    let client_to_backend = async {
        while let Some(msg) = client_stream.next().await {
            match msg {
                Ok(AxumMessage::Close(_)) => { break; }  // 收到 Close，优雅退出
                Ok(msg) => {
                    if let Some(tung_msg) = axum_to_tungstenite(msg) {
                        if backend_sink.send(tung_msg).await.is_err() {
                            break;
                        }
                    }
                }
                Err(e) => {
                    debug!(error = %e, "client websocket read error");
                    break;
                }
            }
        }
        // 通知对端关闭
        let _ = backend_sink.send(TungsteniteMessage::Close(None)).await;
        let _ = backend_sink.close().await;
    };

    // Backend → Client
    let backend_to_client = async {
        while let Some(msg) = backend_stream.next().await {
            match msg {
                Ok(TungsteniteMessage::Close(_)) => { break; }  // 收到 Close，优雅退出
                Ok(msg) => {
                    if let Some(axum_msg) = tungstenite_to_axum(msg) {
                        if client_sink.send(axum_msg).await.is_err() {
                            break;
                        }
                    }
                }
                Err(e) => {
                    debug!(error = %e, "backend websocket read error");
                    break;
                }
            }
        }
        // 通知对端关闭
        let _ = client_sink.send(AxumMessage::Close(None)).await;
        let _ = client_sink.close().await;
    };

    // 并发运行 both directions；当任一方向关闭时，另一个方向也会终止。
    tokio::select! {
        _ = client_to_backend => {
            debug!("client->backend stream ended");
        }
        _ = backend_to_client => {
            debug!("backend->client stream ended");
        }
    }

    Ok(())
}

/// Convert an axum WebSocket message to a tungstenite message.
fn axum_to_tungstenite(msg: AxumMessage) -> Option<TungsteniteMessage> {
    match msg {
        AxumMessage::Text(text) => {
            Some(TungsteniteMessage::Text(text.to_string().into()))
        }
        AxumMessage::Binary(data) => Some(TungsteniteMessage::Binary(data)),
        AxumMessage::Ping(data) => Some(TungsteniteMessage::Ping(data)),
        AxumMessage::Pong(data) => Some(TungsteniteMessage::Pong(data)),
        AxumMessage::Close(frame) => {
            let close_frame = frame.map(|f| tokio_tungstenite::tungstenite::protocol::CloseFrame {
                code: tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::from(
                    f.code,
                ),
                reason: f.reason.to_string().into(),
            });
            Some(TungsteniteMessage::Close(close_frame))
        }
    }
}

/// Convert a tungstenite message to an axum WebSocket message.
fn tungstenite_to_axum(msg: TungsteniteMessage) -> Option<AxumMessage> {
    match msg {
        TungsteniteMessage::Text(text) => {
            Some(AxumMessage::Text(text.to_string().into()))
        }
        TungsteniteMessage::Binary(data) => Some(AxumMessage::Binary(data)),
        TungsteniteMessage::Ping(data) => Some(AxumMessage::Ping(data)),
        TungsteniteMessage::Pong(data) => Some(AxumMessage::Pong(data)),
        TungsteniteMessage::Close(frame) => {
            let close_frame = frame.map(|f| axum::extract::ws::CloseFrame {
                code: f.code.into(),
                reason: f.reason.to_string().into(),
            });
            Some(AxumMessage::Close(close_frame))
        }
        TungsteniteMessage::Frame(_) => None,
    }
}
