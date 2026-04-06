//! 基本的なサーバーアプリケーションの例

use rust_tracing_otel::{TelemetryManager, KeyValue};
use tracing::{info, info_span, Instrument};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 環境変数から設定を読み込み
    // OTEL_SERVICE_NAME=basic-server cargo run --example basic_server
    let manager = TelemetryManager::from_env()?;
    
    // テレメトリを初期化
    manager.init().await?;
    
    info!("🚀 Server starting...");
    
    // HTTPリクエストをシミュレート
    handle_request(&manager).await;
    
    // データベースクエリをシミュレート
    query_database(&manager).await;
    
    info!("✅ Server stopping...");
    
    // シャットダウン
    manager.shutdown().await?;
    
    Ok(())
}

async fn handle_request(manager: &TelemetryManager) {
    let span = info_span!(
        "http_request",
        http.request.method = "GET",
        http.route = "/api/users",
        server.address = "localhost",
        server.port = 8080,
        otel.kind = "server"
    );
    
    async {
        info!("Processing HTTP request");
        
        let start = std::time::Instant::now();
        
        // リクエスト処理をシミュレート
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        
        let status_code = 200;
        let duration_ms = start.elapsed().as_millis() as f64;
        
        // HTTPメトリクスを記録
        manager.record_request_metrics(
            "/api/users",
            "GET",
            status_code,
            duration_ms,
            None,
        );
        
        // スパンに追加情報を記録
        manager.record_http_request("GET", "/api/users", status_code);
        
        info!(
            http.response.status_code = status_code,
            duration_ms = duration_ms,
            "Request completed"
        );
    }
    .instrument(span)
    .await;
}

async fn query_database(manager: &TelemetryManager) {
    let span = info_span!(
        "db_query",
        db.system = "postgresql",
        db.name = "users_db",
        db.operation = "SELECT",
        db.sql.table = "users",
        server.address = "localhost",
        server.port = 5432,
        otel.kind = "client"
    );
    
    async {
        info!("Executing database query");
        
        let start = std::time::Instant::now();
        
        // クエリ実行をシミュレート
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
        
        let rows = 42;
        let duration_secs = start.elapsed().as_secs_f64();
        
        // データベースメトリクスを記録
        manager.record_db_operation_duration(
            duration_secs,
            vec![
                KeyValue::new("db.system", "postgresql"),
                KeyValue::new("db.operation", "SELECT"),
            ],
        );
        
        manager.record_db_response_returned_rows(
            rows,
            vec![
                KeyValue::new("db.system", "postgresql"),
                KeyValue::new("db.operation", "SELECT"),
            ],
        );
        
        info!(
            rows = rows,
            duration_ms = duration_secs * 1000.0,
            "Query completed"
        );
    }
    .instrument(span)
    .await;
}
