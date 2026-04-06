# rust-tracing-otel

OpenTelemetry 0.31.0ベースのテレメトリライブラリで、Rustの`tracing`ライブラリとOpenTelemetryを統合します。

## 特徴

- ✅ **OpenTelemetry Semantic Conventions v1.40.0準拠**
- ✅ **環境自動検出**: 通常のサーバー環境とAWS Lambda環境を自動検出
- ✅ **OTLP対応**: gRPC、HTTP/Protobufプロトコルをサポート
- ✅ **Lambda最適化**: 即座フラッシュモードで確実なデータエクスポート
- ✅ **包括的な属性サポート**: HTTP、Database、RPC、Messaging、Gen AI等
- ✅ **リソース検出**: プロセス、ホスト、OS、コンテナ、Kubernetes、Cloud属性を自動収集

## インストール

```toml
[dependencies]
rust-tracing-otel = "0.1"
tokio = { version = "1", features = ["full"] }
tracing = "0.1"
```

Lambda環境で使用する場合:

```toml
[dependencies]
rust-tracing-otel = { version = "0.1", features = ["lambda"] }
```

## 使用方法

### 基本的な使用例

```rust
use rust_tracing_otel::TelemetryManager;
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 環境変数から設定を読み込み
    let manager = TelemetryManager::from_env()?;
    
    // テレメトリを初期化
    manager.init().await?;

    // スパンを記録
    info!("Application started");

    // シャットダウン
    manager.shutdown().await?;
    Ok(())
}
```

### Axum HTTPサーバーでの使用

完全な例は `examples/axum_server.rs` を参照してください。

```rust
use axum::{routing::get, Router};
use rust_tracing_otel::TelemetryManager;

#[tokio::main]
async fn main() {
    let telemetry = TelemetryManager::from_env().unwrap();
    telemetry.init().await.unwrap();
    
    let app = Router::new()
        .route("/", get(|| async { "Hello, World!" }));
    
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
```

実行方法:
```bash
OTEL_SERVICE_NAME=axum-server cargo run --example axum_server
```

### Actix-web HTTPサーバーでの使用

完全な例は `examples/actix_server.rs` を参照してください。

```rust
use actix_web::{get, App, HttpServer};
use rust_tracing_otel::TelemetryManager;

#[actix_web::main]
async fn main() {
    let telemetry = TelemetryManager::from_env().unwrap();
    telemetry.init().await.unwrap();
    
    HttpServer::new(|| {
        App::new().service(index)
    })
    .bind(("0.0.0.0", 8080))
    .unwrap()
    .run()
    .await
    .unwrap();
}

#[get("/")]
async fn index() -> &'static str {
    "Hello, World!"
}
```

実行方法:
```bash
OTEL_SERVICE_NAME=actix-server cargo run --example actix_server
```

### データベースクライアントでの使用

```rust
use rust_tracing_otel::{TelemetryManager, KeyValue};
use tracing::{info_span, Instrument};

async fn query_database(manager: &TelemetryManager) {
    let span = info_span!(
        "db_query",
        db.system = "postgresql",
        db.name = "users_db",
        db.operation = "SELECT",
        db.sql.table = "users",
        server.address = "db.example.com",
        server.port = 5432,
        otel.kind = "client"
    );
    
    async {
        let start = std::time::Instant::now();
        
        // クエリ実行
        let rows = 42;
        
        // データベースメトリクスを記録
        manager.record_db_operation_duration(
            start.elapsed().as_secs_f64(),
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
    }
    .instrument(span)
    .await;
}
```

### Gen AI (LLM) での使用

```rust
use rust_tracing_otel::{TelemetryManager, KeyValue};
use tracing::{info_span, Instrument};

async fn call_llm(manager: &TelemetryManager, prompt: &str) {
    let span = info_span!(
        "chat",
        gen_ai.system = "openai",
        gen_ai.request.model = "gpt-4",
        gen_ai.operation.name = "chat",
        gen_ai.request.max_tokens = 1024,
        gen_ai.request.temperature = 0.7,
        otel.kind = "client"
    );
    
    async {
        // LLM API呼び出し
        let response = call_openai_api(prompt).await;
        
        // レスポンス情報を記録
        let current_span = tracing::Span::current();
        current_span.record("gen_ai.response.model", response.model.as_str());
        current_span.record("gen_ai.usage.input_tokens", response.usage.prompt_tokens);
        current_span.record("gen_ai.usage.output_tokens", response.usage.completion_tokens);
        current_span.record("gen_ai.response.finish_reason", response.finish_reason.as_str());
    }
    .instrument(span)
    .await;
}
```

### AWS Lambdaでの使用

```rust
use lambda_runtime::{service_fn, LambdaEvent, Error};
use rust_tracing_otel::TelemetryManager;
use serde_json::Value;

#[tokio::main]
async fn main() -> Result<(), Error> {
    // テレメトリマネージャーを初期化
    let manager = TelemetryManager::from_env()?;
    manager.init().await?;
    
    // Lambda関数を実行
    lambda_runtime::run(service_fn(|event: LambdaEvent<Value>| {
        function_handler(&manager, event)
    })).await?;
    
    Ok(())
}

async fn function_handler(
    manager: &TelemetryManager,
    event: LambdaEvent<Value>,
) -> Result<Value, Error> {
    // 処理...
    
    // Lambda関数終了前に必ずフラッシュ
    manager.force_flush().await?;
    
    Ok(serde_json::json!({"statusCode": 200}))
}
```

## 環境変数

### OpenTelemetry標準環境変数

- `OTEL_SERVICE_NAME`: サービス名（必須）
- `OTEL_SERVICE_VERSION`: サービスバージョン
- `OTEL_RESOURCE_ATTRIBUTES`: リソース属性（例: `service.namespace=production,deployment.environment=prod`）
- `OTEL_EXPORTER_OTLP_ENDPOINT`: OTLPエンドポイント（デフォルト: `http://localhost:4317` for gRPC, `http://localhost:4318` for HTTP）
- `OTEL_EXPORTER_OTLP_PROTOCOL`: プロトコル（`grpc`, `http/protobuf`）
- `OTEL_EXPORTER_OTLP_TIMEOUT`: エクスポートタイムアウト（秒）
- `OTEL_EXPORTER_OTLP_HEADERS`: カスタムヘッダー（例: `api-key=secret`）

### カスタム環境変数

- `RUST_TRACING_OTEL_LAMBDA_MODE`: Lambda モード強制有効化（`true` or `1`）

### Lambda環境での自動検出

以下の環境変数が存在する場合、自動的にLambdaモードになります:

- `AWS_LAMBDA_FUNCTION_NAME`

## セマンティックコンベンション

このライブラリは、OpenTelemetry Semantic Conventions v1.40.0に準拠しています。

詳細は[semantic-conventions/](semantic-conventions/)ディレクトリを参照してください。

### 主要な属性カテゴリ

#### Resource Attributes
- `service.*`: サービス情報
- `telemetry.sdk.*`: SDK情報
- `process.*`: プロセス情報
- `host.*`: ホスト情報
- `os.*`: OS情報
- `container.*`: コンテナ情報
- `k8s.*`: Kubernetes情報
- `cloud.*`: クラウド情報
- `deployment.environment`: デプロイ環境

#### Span Attributes
- `http.*`: HTTP属性
- `db.*`: データベース属性
- `rpc.*`: RPC/gRPC属性
- `messaging.*`: メッセージング属性
- `gen_ai.*`: 生成AI/LLM属性
- `exception.*`: 例外属性
- `code.*`: コードレベル属性

#### Metrics
- `http.server.request.duration`: HTTPリクエスト処理時間
- `http.server.active_requests`: アクティブなリクエスト数
- `db.client.operation.duration`: データベース操作時間
- `db.client.connections.usage`: データベース接続数

## アーキテクチャ

```
┌─────────────────────────────────────────────────────┐
│              TelemetryManager                       │
│  (環境自動検出、プロバイダー統合管理)                  │
└───────────────┬─────────────────────────────────────┘
                │
        ┌───────┴───────┐
        │               │
┌───────▼──────┐ ┌─────▼──────────┐
│ SpanProvider │ │MetricsProvider │
└───────┬──────┘ └─────┬──────────┘
        │               │
   ┌────┴────┐     ┌────┴────┐
   │         │     │         │
┌──▼──┐  ┌──▼──┐ ┌▼───┐  ┌──▼───┐
│Std  │  │Lambda│ │Std │  │Lambda│
│Span │  │Span  │ │Metr│  │Metr  │
└─────┘  └──────┘ └────┘  └──────┘
```

## ライセンス

MIT OR Apache-2.0

## 貢献

プルリクエストを歓迎します！

## 参考

- [OpenTelemetry](https://opentelemetry.io/)
- [OpenTelemetry Semantic Conventions](https://opentelemetry.io/docs/specs/semconv/)
- [tracing](https://github.com/tokio-rs/tracing)
