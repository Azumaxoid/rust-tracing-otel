//! Axum HTTPサーバーの例
//! 
//! OpenTelemetry Semantic Conventions v1.40.0に準拠したトレーシング実装
//! 
//! 実行方法:
//! ```bash
//! OTEL_SERVICE_NAME=axum-server \
//! OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4317 \
//! cargo run --example axum_server
//! ```
//! 
//! テスト:
//! ```bash
//! curl http://localhost:3000/
//! curl http://localhost:3000/users/123
//! curl -X POST http://localhost:3000/users -H "Content-Type: application/json" -d '{"name":"Alice"}'
//! ```

use axum::{
    body::Body,
    extract::{Path, State},
    http::{Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rust_tracing_otel::{KeyValue, TelemetryManager};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Instant;
use tracing::{error, info, info_span, Instrument};

#[derive(Clone)]
struct AppState {
    telemetry: Arc<TelemetryManager>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // テレメトリマネージャーを初期化
    let telemetry = Arc::new(TelemetryManager::from_env()?);
    telemetry.init().await?;

    info!("🚀 Starting Axum server...");

    let state = AppState { telemetry };

    // ルーターを構築
    let app = Router::new()
        .route("/", get(root_handler))
        .route("/users/:id", get(get_user_handler))
        .route("/users", post(create_user_handler))
        .route("/health", get(health_handler))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            telemetry_middleware,
        ))
        .with_state(state.clone());

    // サーバーを起動
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    info!("✅ Server listening on http://0.0.0.0:3000");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(state.telemetry.clone()))
        .await?;

    Ok(())
}

/// テレメトリミドルウェア
/// 
/// OpenTelemetry Semantic Conventions v1.40.0に準拠:
/// - http.request.method
/// - http.route
/// - http.response.status_code
/// - server.address
/// - server.port
async fn telemetry_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let start = Instant::now();
    let method = req.method().to_string();
    let uri = req.uri().clone();
    let path = uri.path().to_string();
    
    // HTTPリクエストスパンを作成
    let span = info_span!(
        "http_request",
        http.request.method = %method,
        http.route = %path,
        server.address = "localhost",
        server.port = 3000,
        url.path = %path,
        url.scheme = "http",
        otel.kind = "server",
        http.response.status_code = tracing::field::Empty,
    );
    
    let span_clone = span.clone();

    async move {
        info!("→ {} {}", method, path);

        // リクエストを処理
        let response = next.run(req).await;
        let status = response.status();
        let status_code = status.as_u16();

        // スパンにステータスコードを記録
        span_clone.record("http.response.status_code", status_code);

        let duration_ms = start.elapsed().as_millis() as f64;

        // HTTPメトリクスを記録
        state.telemetry.record_request_metrics(
            &path,
            &method,
            status_code,
            duration_ms,
            None,
        );

        // スパンに追加情報を記録
        state
            .telemetry
            .record_http_request(&method, &path, status_code);

        info!(
            http.response.status_code = status_code,
            duration_ms = duration_ms,
            "← {} {} -> {}",
            method,
            path,
            status_code
        );

        response
    }
    .instrument(span)
    .await
}

/// ルートハンドラー
async fn root_handler() -> impl IntoResponse {
    info!("Handling root request");
    Json(serde_json::json!({
        "message": "Welcome to Axum + OpenTelemetry!",
        "version": "1.0.0"
    }))
}

/// ユーザー取得ハンドラー
async fn get_user_handler(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> Result<Json<User>, AppError> {
    let span = info_span!(
        "get_user",
        user.id = %user_id,
        otel.kind = "internal"
    );

    async move {
        info!("Fetching user: {}", user_id);

        // 特定のIDでエラーを発生させる（テスト用）
        if user_id == "error" {
            let error = AppError::InternalError("Database connection failed".to_string());
            state.telemetry.record_error_in_span(&error);
            return Err(error);
        }
        
        if user_id == "notfound" {
            let error = AppError::NotFound(format!("User {} not found", user_id));
            state.telemetry.record_error_in_span(&error);
            return Err(error);
        }

        // データベースクエリをシミュレート
        simulate_db_query(&state.telemetry, &user_id).await?;

        Ok(Json(User {
            id: user_id,
            name: "Alice".to_string(),
            email: "alice@example.com".to_string(),
        }))
    }
    .instrument(span)
    .await
}

/// ユーザー作成ハンドラー
async fn create_user_handler(
    State(state): State<AppState>,
    Json(payload): Json<CreateUserRequest>,
) -> Result<Json<User>, AppError> {
    let span = info_span!(
        "create_user",
        user.name = %payload.name,
        otel.kind = "internal"
    );

    async move {
        info!("Creating user: {}", payload.name);

        // データベース挿入をシミュレート
        simulate_db_insert(&state.telemetry, &payload).await?;

        Ok(Json(User {
            id: "new-user-123".to_string(),
            name: payload.name,
            email: payload.email.unwrap_or_else(|| "unknown@example.com".to_string()),
        }))
    }
    .instrument(span)
    .await
}

/// ヘルスチェックハンドラー
async fn health_handler() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "healthy",
        "timestamp": chrono::Utc::now().to_rfc3339()
    }))
}

/// データベースクエリをシミュレート
async fn simulate_db_query(
    telemetry: &TelemetryManager,
    user_id: &str,
) -> Result<(), AppError> {
    let span = info_span!(
        "db_query",
        db.system = "postgresql",
        db.name = "users_db",
        db.operation = "SELECT",
        db.sql.table = "users",
        db.statement = "SELECT * FROM users WHERE id = $1",
        server.address = "localhost",
        server.port = 5432,
        otel.kind = "client"
    );

    async move {
        let start = Instant::now();

        // クエリ実行をシミュレート
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

        let duration_secs = start.elapsed().as_secs_f64();

        // データベースメトリクスを記録
        telemetry.record_db_operation_duration(
            duration_secs,
            vec![
                KeyValue::new("db.system", "postgresql"),
                KeyValue::new("db.operation", "SELECT"),
                KeyValue::new("db.sql.table", "users"),
            ],
        );

        telemetry.record_db_response_returned_rows(
            1,
            vec![
                KeyValue::new("db.system", "postgresql"),
                KeyValue::new("db.operation", "SELECT"),
            ],
        );

        info!(
            user.id = %user_id,
            duration_ms = duration_secs * 1000.0,
            "User fetched from database"
        );

        Ok(())
    }
    .instrument(span)
    .await
}

/// データベース挿入をシミュレート
async fn simulate_db_insert(
    telemetry: &TelemetryManager,
    user: &CreateUserRequest,
) -> Result<(), AppError> {
    let span = info_span!(
        "db_insert",
        db.system = "postgresql",
        db.name = "users_db",
        db.operation = "INSERT",
        db.sql.table = "users",
        db.statement = "INSERT INTO users (name, email) VALUES ($1, $2)",
        server.address = "localhost",
        server.port = 5432,
        otel.kind = "client"
    );

    async move {
        let start = Instant::now();

        // 挿入をシミュレート
        tokio::time::sleep(tokio::time::Duration::from_millis(30)).await;

        let duration_secs = start.elapsed().as_secs_f64();

        // データベースメトリクスを記録
        telemetry.record_db_operation_duration(
            duration_secs,
            vec![
                KeyValue::new("db.system", "postgresql"),
                KeyValue::new("db.operation", "INSERT"),
                KeyValue::new("db.sql.table", "users"),
            ],
        );

        info!(
            user.name = %user.name,
            duration_ms = duration_secs * 1000.0,
            "User inserted into database"
        );

        Ok(())
    }
    .instrument(span)
    .await
}

/// グレースフルシャットダウンシグナル
async fn shutdown_signal(telemetry: Arc<TelemetryManager>) {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {
            info!("🛑 Received Ctrl+C, shutting down...");
        },
        _ = terminate => {
            info!("🛑 Received terminate signal, shutting down...");
        },
    }

    // テレメトリをシャットダウン
    if let Err(e) = telemetry.shutdown().await {
        error!("Failed to shutdown telemetry: {}", e);
    }
}

// ========================================
// データ型定義
// ========================================

#[derive(Debug, Serialize, Deserialize)]
struct User {
    id: String,
    name: String,
    email: String,
}

#[derive(Debug, Deserialize)]
struct CreateUserRequest {
    name: String,
    email: Option<String>,
}

// ========================================
// エラーハンドリング
// ========================================

#[derive(Debug)]
enum AppError {
    InternalError(String),
    NotFound(String),
    ValidationError(String),
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::InternalError(msg) => write!(f, "Internal Error: {}", msg),
            AppError::NotFound(msg) => write!(f, "Not Found: {}", msg),
            AppError::ValidationError(msg) => write!(f, "Validation Error: {}", msg),
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        None
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, error_type) = match &self {
            AppError::InternalError(_) => (StatusCode::INTERNAL_SERVER_ERROR, "InternalError"),
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "NotFound"),
            AppError::ValidationError(_) => (StatusCode::BAD_REQUEST, "ValidationError"),
        };
        
        error!(
            error.type = error_type,
            error.message = %self,
            "Request failed with error"
        );
        
        (
            status,
            Json(serde_json::json!({
                "error": {
                    "type": error_type,
                    "message": self.to_string()
                }
            })),
        )
            .into_response()
    }
}
