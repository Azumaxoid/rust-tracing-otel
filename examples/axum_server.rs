//! Axum HTTPサーバーの例
//!
//! OpenTelemetry Semantic Conventions v1.40.0に準拠したトレーシング実装
//!
//! ## 設計方針 (AOP / デコレーターパターン)
//!
//! - `business` モジュール: 純粋なビジネスロジック。OpenTelemetry非依存。
//! - `telemetry` モジュール: ビジネスtraitをラップしてスパン/メトリクスを付与する
//!   デコレーター群 (AOP的アスペクト)。ビジネスロジック側からは完全に切り離されている。
//! - ハンドラはtraitオブジェクトに委譲するだけで、テレメトリAPIを直接呼ばない。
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
    extract::{Path, State},
    http::StatusCode,
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rust_tracing_otel::TelemetryManager;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{error, info};

use business::{CoreUserService, InMemoryUserRepository, UserService};
use telemetry::{http_telemetry_middleware, TracedUserRepository, TracedUserService};

#[derive(Clone)]
struct AppState {
    telemetry: Arc<TelemetryManager>,
    user_service: Arc<dyn UserService>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // テレメトリマネージャーを初期化
    let telemetry = Arc::new(TelemetryManager::from_env()?);
    telemetry.init().await?;

    info!("🚀 Starting Axum server...");

    // ビジネスロジックをテレメトリデコレーターで包み込む (AOP的ウィービング)
    //   InMemoryUserRepository           ← 純粋なI/O層
    //   └ TracedUserRepository           ← DBスパン + DBメトリクスを注入
    //     └ CoreUserService              ← 純粋なサービス層
    //       └ TracedUserService          ← サービススパン + エラー記録を注入
    let repo = TracedUserRepository::new(InMemoryUserRepository, telemetry.clone());
    let service = TracedUserService::new(CoreUserService::new(repo), telemetry.clone());
    let user_service: Arc<dyn UserService> = Arc::new(service);

    let state = AppState {
        telemetry: telemetry.clone(),
        user_service,
    };

    let app = Router::new()
        .route("/", get(root_handler))
        .route("/users/:id", get(get_user_handler))
        .route("/users", post(create_user_handler))
        .route("/health", get(health_handler))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            http_telemetry_middleware,
        ))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    info!("✅ Server listening on http://0.0.0.0:3000");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(telemetry))
        .await?;

    Ok(())
}

// ========================================
// ハンドラ (テレメトリ非依存 — ビジネスtraitへのディスパッチのみ)
// ========================================

async fn root_handler() -> impl IntoResponse {
    Json(serde_json::json!({
        "message": "Welcome to Axum + OpenTelemetry!",
        "version": "1.0.0"
    }))
}

async fn get_user_handler(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> Result<Json<User>, AppError> {
    state.user_service.get_user(user_id).await.map(Json)
}

async fn create_user_handler(
    State(state): State<AppState>,
    Json(payload): Json<CreateUserRequest>,
) -> Result<Json<User>, AppError> {
    state.user_service.create_user(payload).await.map(Json)
}

async fn health_handler() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "healthy",
        "timestamp": chrono::Utc::now().to_rfc3339()
    }))
}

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

    info!("Shutting down telemetry (timeout: 5s)...");
    match tokio::time::timeout(
        std::time::Duration::from_secs(5),
        telemetry.shutdown(),
    )
    .await
    {
        Ok(Ok(())) => info!("Telemetry shutdown completed"),
        Ok(Err(e)) => error!("Failed to shutdown telemetry: {}", e),
        Err(_) => error!("Telemetry shutdown timed out, forcing exit"),
    }
}

// ========================================
// ビジネスロジック (OpenTelemetry非依存)
// ========================================
mod business {
    use super::{AppError, CreateUserRequest, User};
    use async_trait::async_trait;
    use std::time::Duration;

    /// ユーザーサービスのトレイト (ドメイン境界)
    #[async_trait]
    pub trait UserService: Send + Sync {
        async fn get_user(&self, id: String) -> Result<User, AppError>;
        async fn create_user(&self, req: CreateUserRequest) -> Result<User, AppError>;
    }

    /// ユーザーリポジトリのトレイト (永続化境界)
    #[async_trait]
    pub trait UserRepository: Send + Sync {
        async fn find_by_id(&self, id: &str) -> Result<User, AppError>;
        async fn insert(&self, req: &CreateUserRequest) -> Result<User, AppError>;
    }

    /// 純粋なユーザーサービス実装
    pub struct CoreUserService<R> {
        repo: R,
    }

    impl<R> CoreUserService<R> {
        pub fn new(repo: R) -> Self {
            Self { repo }
        }
    }

    #[async_trait]
    impl<R: UserRepository> UserService for CoreUserService<R> {
        async fn get_user(&self, id: String) -> Result<User, AppError> {
            if id == "error" {
                return Err(AppError::internal("Database connection failed"));
            }
            if id == "notfound" {
                return Err(AppError::not_found(format!("User {} not found", id)));
            }
            self.repo.find_by_id(&id).await
        }

        async fn create_user(&self, req: CreateUserRequest) -> Result<User, AppError> {
            self.repo.insert(&req).await
        }
    }

    /// DBシミュレーション付きのインメモリリポジトリ
    pub struct InMemoryUserRepository;

    #[async_trait]
    impl UserRepository for InMemoryUserRepository {
        async fn find_by_id(&self, id: &str) -> Result<User, AppError> {
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok(User {
                id: id.to_string(),
                name: "Alice".to_string(),
                email: "alice@example.com".to_string(),
            })
        }

        async fn insert(&self, req: &CreateUserRequest) -> Result<User, AppError> {
            tokio::time::sleep(Duration::from_millis(30)).await;
            Ok(User {
                id: "new-user-123".to_string(),
                name: req.name.clone(),
                email: req
                    .email
                    .clone()
                    .unwrap_or_else(|| "unknown@example.com".to_string()),
            })
        }
    }
}

// ========================================
// テレメトリアスペクト (ビジネスロジックへのAOP的ウィービング)
// ========================================
mod telemetry {
    use super::business::{UserRepository, UserService};
    use super::{AppError, AppState, CreateUserRequest, User};
    use async_trait::async_trait;
    use axum::{body::Body, extract::State, http::Request, middleware::Next, response::Response};
    use opentelemetry::trace::{Status, TraceContextExt};
    use rust_tracing_otel::{KeyValue, TelemetryManager};
    use std::sync::Arc;
    use std::time::Instant;
    use tracing::{info, info_span, Instrument};
    use tracing_opentelemetry::OpenTelemetrySpanExt;

    /// HTTPリクエストを横断的に計測するミドルウェア (アスペクト)
    ///
    /// OpenTelemetry Semantic Conventions v1.40.0:
    /// - http.request.method / http.route / http.response.status_code
    /// - server.address / server.port
    pub async fn http_telemetry_middleware(
        State(state): State<AppState>,
        req: Request<Body>,
        next: Next,
    ) -> Response {
        let start = Instant::now();
        let method = req.method().to_string();
        let path = req.uri().path().to_string();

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
        let span_for_error = span.clone();

        async move {
            info!("→ {} {}", method, path);

            let response = next.run(req).await;
            let status_code = response.status().as_u16();
            span_for_error.record("http.response.status_code", status_code);

            // error_propagation.http_4xx_and_5xx_are_errors:
            // entry span (span.kind = SERVER) で 4xx/5xx は otel.status_code = ERROR
            if status_code >= 400 {
                span_for_error.context().span().set_status(Status::Error {
                    description: format!("HTTP {}", status_code).into(),
                });
            }

            // error_propagation.aggregate_to_root:
            // ハンドラが Response::extensions に挿入した Arc<Error> を entry span に集約
            if let Some(err) = response
                .extensions()
                .get::<Arc<dyn std::error::Error + Send + Sync>>()
                .cloned()
            {
                state
                    .telemetry
                    .record_error_in(&span_for_error, err.as_ref());
            }

            let duration_ms = start.elapsed().as_millis() as f64;

            state
                .telemetry
                .record_request_metrics(&path, &method, status_code, duration_ms, None);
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

    /// UserServiceデコレーター: サービス境界にスパンとエラー記録を注入
    pub struct TracedUserService<S> {
        inner: S,
        telemetry: Arc<TelemetryManager>,
    }

    impl<S> TracedUserService<S> {
        pub fn new(inner: S, telemetry: Arc<TelemetryManager>) -> Self {
            Self { inner, telemetry }
        }
    }

    #[async_trait]
    impl<S: UserService> UserService for TracedUserService<S> {
        async fn get_user(&self, id: String) -> Result<User, AppError> {
            let span = info_span!("get_user", user.id = %id, otel.kind = "internal");
            async move {
                info!("Fetching user: {}", id);
                let result = self.inner.get_user(id).await;
                if let Err(ref e) = result {
                    self.telemetry.record_error_in_span(e);
                }
                result
            }
            .instrument(span)
            .await
        }

        async fn create_user(&self, req: CreateUserRequest) -> Result<User, AppError> {
            let span = info_span!("create_user", user.name = %req.name, otel.kind = "internal");
            async move {
                info!("Creating user: {}", req.name);
                let result = self.inner.create_user(req).await;
                if let Err(ref e) = result {
                    self.telemetry.record_error_in_span(e);
                }
                result
            }
            .instrument(span)
            .await
        }
    }

    /// UserRepositoryデコレーター: DB境界にDBスパンとDBメトリクスを注入
    pub struct TracedUserRepository<R> {
        inner: R,
        telemetry: Arc<TelemetryManager>,
    }

    impl<R> TracedUserRepository<R> {
        pub fn new(inner: R, telemetry: Arc<TelemetryManager>) -> Self {
            Self { inner, telemetry }
        }

        fn db_attrs(operation: &'static str) -> Vec<KeyValue> {
            vec![
                KeyValue::new("db.system", "postgresql"),
                KeyValue::new("db.operation", operation),
                KeyValue::new("db.sql.table", "users"),
            ]
        }
    }

    #[async_trait]
    impl<R: UserRepository> UserRepository for TracedUserRepository<R> {
        async fn find_by_id(&self, id: &str) -> Result<User, AppError> {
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
                let result = self.inner.find_by_id(id).await;
                let duration_secs = start.elapsed().as_secs_f64();

                self.telemetry
                    .record_db_operation_duration(duration_secs, Self::db_attrs("SELECT"));

                if result.is_ok() {
                    self.telemetry.record_db_response_returned_rows(
                        1,
                        vec![
                            KeyValue::new("db.system", "postgresql"),
                            KeyValue::new("db.operation", "SELECT"),
                        ],
                    );
                    info!(
                        user.id = %id,
                        duration_ms = duration_secs * 1000.0,
                        "User fetched from database"
                    );
                }

                result
            }
            .instrument(span)
            .await
        }

        async fn insert(&self, req: &CreateUserRequest) -> Result<User, AppError> {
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
                let result = self.inner.insert(req).await;
                let duration_secs = start.elapsed().as_secs_f64();

                self.telemetry
                    .record_db_operation_duration(duration_secs, Self::db_attrs("INSERT"));

                info!(
                    user.name = %req.name,
                    duration_ms = duration_secs * 1000.0,
                    "User inserted into database"
                );

                result
            }
            .instrument(span)
            .await
        }
    }
}

// ========================================
// データ型定義
// ========================================

#[derive(Debug, Clone, Serialize, Deserialize)]
struct User {
    id: String,
    name: String,
    email: String,
}

#[derive(Debug, Clone, Deserialize)]
struct CreateUserRequest {
    name: String,
    email: Option<String>,
}

// ========================================
// エラーハンドリング
// ========================================

enum AppError {
    InternalError {
        message: String,
        backtrace: std::backtrace::Backtrace,
    },
    NotFound {
        message: String,
        backtrace: std::backtrace::Backtrace,
    },
    ValidationError {
        message: String,
        backtrace: std::backtrace::Backtrace,
    },
}

impl AppError {
    #[track_caller]
    fn internal(message: impl Into<String>) -> Self {
        Self::InternalError {
            message: message.into(),
            backtrace: std::backtrace::Backtrace::force_capture(),
        }
    }

    #[track_caller]
    fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound {
            message: message.into(),
            backtrace: std::backtrace::Backtrace::force_capture(),
        }
    }

    #[allow(dead_code)]
    #[track_caller]
    fn validation(message: impl Into<String>) -> Self {
        Self::ValidationError {
            message: message.into(),
            backtrace: std::backtrace::Backtrace::force_capture(),
        }
    }

    fn backtrace(&self) -> &std::backtrace::Backtrace {
        match self {
            Self::InternalError { backtrace, .. }
            | Self::NotFound { backtrace, .. }
            | Self::ValidationError { backtrace, .. } => backtrace,
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::InternalError { message, .. } => write!(f, "Internal Error: {}", message),
            AppError::NotFound { message, .. } => write!(f, "Not Found: {}", message),
            AppError::ValidationError { message, .. } => write!(f, "Validation Error: {}", message),
        }
    }
}

/// ライブラリ側の `extract_stacktrace_from_error` は `"Stack backtrace:"` マーカーが
/// Debug 表現に含まれていればそれを採用する。ここでエラー生成時点で捕捉した
/// バックトレース (ビジネスロジックのフレームを含む) を差し込む。
impl std::fmt::Debug for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}\n\nStack backtrace:\n{}", self, self.backtrace())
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
            AppError::InternalError { .. } => (StatusCode::INTERNAL_SERVER_ERROR, "InternalError"),
            AppError::NotFound { .. } => (StatusCode::NOT_FOUND, "NotFound"),
            AppError::ValidationError { .. } => (StatusCode::BAD_REQUEST, "ValidationError"),
        };

        error!(
            error.type = error_type,
            error.message = %self,
            "Request failed with error"
        );

        let err_arc: Arc<dyn std::error::Error + Send + Sync> = Arc::new(self);
        let body = Json(serde_json::json!({
            "error": {
                "type": error_type,
                "message": err_arc.to_string(),
            }
        }));
        let mut response = (status, body).into_response();
        // ミドルウェアが entry span へ集約するために Arc<Error> を載せる
        // (error_propagation.aggregate_to_root / 実装ノート パターンA)
        response.extensions_mut().insert(err_arc);
        response
    }
}
