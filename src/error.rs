use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

#[derive(thiserror::Error, Debug)]
pub enum AppError {
    #[error("config error: {0}")]
    Config(String),

    #[error("port allocation error: {0}")]
    Port(String),

    #[error("service '{id}' error: {msg}")]
    Service { id: String, msg: String },

    #[error("gateway error: {0}")]
    Gateway(String),

    #[error("shutdown error: {0}")]
    Shutdown(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

/// Gateway-specific error for axum handlers, implements IntoResponse.
#[derive(thiserror::Error, Debug)]
pub enum GatewayError {
    #[error("service unavailable: {0}")]
    ServiceUnavailable(String),

    #[error("route not found: {0}")]
    RouteNotFound(String),

    #[error("proxy error: {0}")]
    Proxy(String),

    #[error("websocket upgrade error: {0}")]
    WebSocketUpgrade(String),
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        let status = match &self {
            GatewayError::ServiceUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            GatewayError::RouteNotFound(_) => StatusCode::NOT_FOUND,
            GatewayError::Proxy(_) => StatusCode::BAD_GATEWAY,
            GatewayError::WebSocketUpgrade(_) => StatusCode::BAD_REQUEST,
        };
        (status, self.to_string()).into_response()
    }
}
