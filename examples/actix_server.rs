//! Actix-web HTTPサーバーの例
//! 
//! OpenTelemetry Semantic Conventions v1.40.0に準拠したトレーシング実装
//! 
//! 実行方法:
//! ```bash
//! OTEL_SERVICE_NAME=actix-server \
//! OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4317 \
//! cargo run --example actix_server
//! ```
//! 
//! テスト:
//! ```bash
//! curl http://localhost:8080/
//! curl http://localhost:8080/users/123
//! curl -X POST http://localhost:8080/users -H "Content-Type: application/json" -d '{"name":"Bob"}'
//! ```

use actix_web::{
    dev::{forward_ready, Service, ServiceRequest, ServiceResponse, Transform},
    error, get, post,
    web::{self, Data, Json, Path},
    App, Error, HttpResponse, HttpServer, Result,
};
use futures_util::future::LocalBoxFuture;
use rust_tracing_otel::{KeyValue, TelemetryManager};
use serde::{Deserialize, Serialize};
use std::future::{ready, Ready};
use std::sync::Arc;
use std::time::Instant;
use tracing::{error, info, info_span, Instrument};

struct AppState {
    telemetry: Arc<TelemetryManager>,
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // テレメトリマネージャーを初期化
    let telemetry = Arc::new(
        TelemetryManager::from_env()
            .expect("Failed to create telemetry manager"),
    );
    telemetry
        .init()
        .await
        .expect("Failed to initialize telemetry");

    info!("🚀 Starting Actix-web server...");

    let state = Data::new(AppState {
        telemetry: telemetry.clone(),
    });

    let server = HttpServer::new(move || {
        App::new()
            .app_data(state.clone())
            .wrap(TelemetryMiddleware)
            .service(root_handler)
            .service(get_user_handler)
            .service(create_user_handler)
            .service(health_handler)
    })
    .bind(("0.0.0.0", 8080))?;

    info!("✅ Server listening on http://0.0.0.0:8080");

    let server_handle = server.run();
    let server_future = server_handle.clone();

    // グレースフルシャットダウン
    tokio::spawn(async move {
        shutdown_signal().await;
        info!("🛑 Shutting down server...");
        server_handle.stop(true).await;
        
        // テレメトリをシャットダウン
        if let Err(e) = telemetry.shutdown().await {
            error!("Failed to shutdown telemetry: {}", e);
        }
    });

    server_future.await
}

// ========================================
// ミドルウェア
// ========================================

/// テレメトリミドルウェア
/// 
/// OpenTelemetry Semantic Conventions v1.40.0に準拠
pub struct TelemetryMiddleware;

impl<S, B> Transform<S, ServiceRequest> for TelemetryMiddleware
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error>,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type InitError = ();
    type Transform = TelemetryMiddlewareService<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(TelemetryMiddlewareService { service }))
    }
}

pub struct TelemetryMiddlewareService<S> {
    service: S,
}

impl<S, B> Service<ServiceRequest> for TelemetryMiddlewareService<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error>,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type Future = LocalBoxFuture<'static, Result<Self::Response, Self::Error>>;

    forward_ready!(service);

    fn call(&self, req: ServiceRequest) -> Self::Future {
        let start = Instant::now();
        let method = req.method().to_string();
        let path = req.path().to_string();
        let connection_info = req.connection_info().clone();
        
        // HTTPリクエストスパンを作成
        let span = info_span!(
            "http_request",
            http.request.method = %method,
            http.route = %path,
            server.address = %connection_info.host(),
            server.port = 8080,
            url.path = %path,
            url.scheme = "http",
            otel.kind = "server",
            http.response.status_code = tracing::field::Empty,
        );

        let state = req
            .app_data::<Data<AppState>>()
            .cloned();

        let fut = self.service.call(req);

        Box::pin(
            async move {
                info!("→ {} {}", method, path);

                let res = fut.await?;
                let status = res.status();
                let status_code = status.as_u16();

                // スパンにステータスコードを記録
                span.record("http.response.status_code", status_code);

                let duration_ms = start.elapsed().as_millis() as f64;

                if let Some(state) = state {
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
                }

                info!(
                    http.response.status_code = status_code,
                    duration_ms = duration_ms,
                    "← {} {} -> {}",
                    method,
                    path,
                    status_code
                );

                Ok(res)
            }
            .instrument(span),
        )
    }
}

// ========================================
// ハンドラー
// ========================================

/// ルートハンドラー
#[get("/")]
async fn root_handler() -> Result<HttpResponse> {
    info!("Handling root request");
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "message": "Welcome to Actix-web + OpenTelemetry!",
        "version": "1.0.0"
    })))
}

/// ユーザー取得ハンドラー
#[get("/users/{id}")]
async fn get_user_handler(
    state: Data<AppState>,
    user_id: Path<String>,
) -> Result<HttpResponse> {
    let span = info_span!(
        "get_user",
        user.id = %user_id,
        otel.kind = "internal"
    );

    async move {
        info!("Fetching user: {}", user_id);

        // データベースクエリをシミュレート
        simulate_db_query(&state.telemetry, &user_id)
            .await
            .map_err(|e| error::ErrorInternalServerError(e))?;

        Ok(HttpResponse::Ok().json(User {
            id: user_id.to_string(),
            name: "Bob".to_string(),
            email: "bob@example.com".to_string(),
        }))
    }
    .instrument(span)
    .await
}

/// ユーザー作成ハンドラー
#[post("/users")]
async fn create_user_handler(
    state: Data<AppState>,
    payload: Json<CreateUserRequest>,
) -> Result<HttpResponse> {
    let span = info_span!(
        "create_user",
        user.name = %payload.name,
        otel.kind = "internal"
    );

    async move {
        info!("Creating user: {}", payload.name);

        // データベース挿入をシミュレート
        simulate_db_insert(&state.telemetry, &payload)
            .await
            .map_err(|e| error::ErrorInternalServerError(e))?;

        Ok(HttpResponse::Created().json(User {
            id: "new-user-456".to_string(),
            name: payload.name.clone(),
            email: payload
                .email
                .clone()
                .unwrap_or_else(|| "unknown@example.com".to_string()),
        }))
    }
    .instrument(span)
    .await
}

/// ヘルスチェックハンドラー
#[get("/health")]
async fn health_handler() -> Result<HttpResponse> {
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "status": "healthy",
        "timestamp": chrono::Utc::now().to_rfc3339()
    })))
}

// ========================================
// データベースシミュレーション
// ========================================

/// データベースクエリをシミュレート
async fn simulate_db_query(
    telemetry: &TelemetryManager,
    user_id: &str,
) -> Result<(), Box<dyn std::error::Error>> {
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
) -> Result<(), Box<dyn std::error::Error>> {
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

// ========================================
// ユーティリティ
// ========================================

/// グレースフルシャットダウンシグナル
async fn shutdown_signal() {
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
            info!("🛑 Received Ctrl+C");
        },
        _ = terminate => {
            info!("🛑 Received terminate signal");
        },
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
