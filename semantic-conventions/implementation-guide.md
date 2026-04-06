# OpenTelemetry セマンティックコンベンション実装ガイド

このドキュメントは、RustのtracingライブラリからOTLPへのデータ変換を実装する際の詳細なガイドです。

## 目次

1. [概要](#概要)
2. [アーキテクチャ](#アーキテクチャ)
3. [リソース属性の実装](#リソース属性の実装)
4. [スパン属性の実装](#スパン属性の実装)
5. [tracing → OTLP マッピング](#tracing--otlp-マッピング)
6. [エラーハンドリング](#エラーハンドリング)
7. [パフォーマンス最適化](#パフォーマンス最適化)
8. [テスト戦略](#テスト戦略)

## 概要

### 目的

Rustの`tracing`ライブラリで記録されたテレメトリデータを、OpenTelemetryのセマンティックコンベンションに準拠した形式でOTLPプロトコル経由でエクスポートする。

### 主要コンポーネント

```
┌─────────────────┐
│  Application    │
│  (tracing)      │
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│  tracing-otel   │
│  Layer          │
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│  Semantic       │
│  Convention     │
│  Mapper         │
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│  OTLP           │
│  Exporter       │
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│  Collector /    │
│  Backend        │
└─────────────────┘
```

## アーキテクチャ

### ディレクトリ構造

```
rust-tracing-otel/
├── Cargo.toml
├── src/
│   ├── lib.rs
│   ├── layer.rs              # tracing Layer実装
│   ├── resource/
│   │   ├── mod.rs
│   │   ├── detector.rs       # リソース属性の自動検出
│   │   └── builder.rs        # リソースビルダー
│   ├── span/
│   │   ├── mod.rs
│   │   ├── mapper.rs         # スパン属性のマッピング
│   │   └── naming.rs         # スパン名の生成
│   ├── attributes/
│   │   ├── mod.rs
│   │   ├── http.rs           # HTTP属性
│   │   ├── database.rs       # データベース属性
│   │   ├── rpc.rs            # RPC属性
│   │   └── messaging.rs      # メッセージング属性
│   ├── exporter/
│   │   ├── mod.rs
│   │   └── otlp.rs           # OTLPエクスポーター
│   └── config.rs             # 設定管理
├── examples/
│   ├── http_server.rs
│   ├── http_client.rs
│   ├── database.rs
│   └── messaging.rs
└── tests/
    ├── integration/
    └── unit/
```

## リソース属性の実装

### 基本的なリソースビルダー

```rust
use opentelemetry::sdk::Resource;
use opentelemetry::KeyValue;
use std::env;

pub struct ResourceBuilder {
    attributes: Vec<KeyValue>,
}

impl ResourceBuilder {
    pub fn new() -> Self {
        Self {
            attributes: Vec::new(),
        }
    }

    /// 必須属性を設定
    pub fn with_required_attributes(mut self) -> Self {
        // service.name
        let service_name = env::var("OTEL_SERVICE_NAME")
            .unwrap_or_else(|_| "unknown_service".to_string());
        self.attributes.push(KeyValue::new("service.name", service_name));

        // telemetry.sdk.*
        self.attributes.push(KeyValue::new("telemetry.sdk.name", "opentelemetry"));
        self.attributes.push(KeyValue::new("telemetry.sdk.language", "rust"));
        self.attributes.push(KeyValue::new("telemetry.sdk.version", env!("CARGO_PKG_VERSION")));

        self
    }

    /// プロセス属性を追加
    pub fn with_process_attributes(mut self) -> Self {
        self.attributes.push(KeyValue::new("process.pid", std::process::id() as i64));
        
        if let Ok(exe) = env::current_exe() {
            if let Some(name) = exe.file_name() {
                self.attributes.push(KeyValue::new(
                    "process.executable.name",
                    name.to_string_lossy().to_string(),
                ));
            }
            self.attributes.push(KeyValue::new(
                "process.executable.path",
                exe.to_string_lossy().to_string(),
            ));
        }

        // コマンドライン引数
        let args: Vec<String> = env::args().collect();
        if !args.is_empty() {
            self.attributes.push(KeyValue::new(
                "process.command_line",
                args.join(" "),
            ));
        }

        self
    }

    /// ホスト属性を追加
    pub fn with_host_attributes(mut self) -> Self {
        self.attributes.push(KeyValue::new("host.arch", env::consts::ARCH));
        
        // hostname クレートを使用
        if let Ok(hostname) = hostname::get() {
            self.attributes.push(KeyValue::new(
                "host.name",
                hostname.to_string_lossy().to_string(),
            ));
        }

        self
    }

    /// OS属性を追加
    pub fn with_os_attributes(mut self) -> Self {
        self.attributes.push(KeyValue::new("os.type", env::consts::OS));
        
        // os_info クレートを使用
        #[cfg(feature = "os-info")]
        {
            let info = os_info::get();
            self.attributes.push(KeyValue::new("os.name", info.os_type().to_string()));
            self.attributes.push(KeyValue::new("os.version", info.version().to_string()));
            self.attributes.push(KeyValue::new("os.description", info.to_string()));
        }

        self
    }

    /// 環境変数から追加属性を読み込み
    pub fn with_env_attributes(mut self) -> Self {
        // OTEL_RESOURCE_ATTRIBUTES="key1=value1,key2=value2"
        if let Ok(attrs) = env::var("OTEL_RESOURCE_ATTRIBUTES") {
            for pair in attrs.split(',') {
                if let Some((key, value)) = pair.split_once('=') {
                    self.attributes.push(KeyValue::new(key.trim().to_string(), value.trim().to_string()));
                }
            }
        }

        self
    }

    /// カスタム属性を追加
    pub fn with_attribute(mut self, key: impl Into<String>, value: impl Into<opentelemetry::Value>) -> Self {
        self.attributes.push(KeyValue::new(key.into(), value.into()));
        self
    }

    /// Resourceを構築
    pub fn build(self) -> Resource {
        Resource::new(self.attributes)
    }
}

impl Default for ResourceBuilder {
    fn default() -> Self {
        Self::new()
            .with_required_attributes()
            .with_process_attributes()
            .with_host_attributes()
            .with_os_attributes()
            .with_env_attributes()
    }
}
```

### リソース検出器

```rust
use opentelemetry::sdk::Resource;

pub trait ResourceDetector: Send + Sync {
    fn detect(&self) -> Resource;
}

/// Kubernetes環境の検出
pub struct KubernetesDetector;

impl ResourceDetector for KubernetesDetector {
    fn detect(&self) -> Resource {
        let mut attributes = Vec::new();

        // Downward APIから環境変数を読み込み
        if let Ok(pod_name) = env::var("K8S_POD_NAME") {
            attributes.push(KeyValue::new("k8s.pod.name", pod_name));
        }
        if let Ok(namespace) = env::var("K8S_NAMESPACE_NAME") {
            attributes.push(KeyValue::new("k8s.namespace.name", namespace));
        }
        if let Ok(pod_uid) = env::var("K8S_POD_UID") {
            attributes.push(KeyValue::new("k8s.pod.uid", pod_uid));
        }
        if let Ok(node_name) = env::var("K8S_NODE_NAME") {
            attributes.push(KeyValue::new("k8s.node.name", node_name));
        }

        Resource::new(attributes)
    }
}

/// AWS環境の検出
pub struct AwsDetector;

impl ResourceDetector for AwsDetector {
    fn detect(&self) -> Resource {
        // EC2メタデータAPIから情報を取得
        // 実装例: reqwestを使用してメタデータAPIにアクセス
        let mut attributes = Vec::new();

        // 簡略化した例
        if let Ok(region) = env::var("AWS_REGION") {
            attributes.push(KeyValue::new("cloud.provider", "aws"));
            attributes.push(KeyValue::new("cloud.region", region));
        }

        Resource::new(attributes)
    }
}

/// 複数の検出器を組み合わせる
pub struct CompositeDetector {
    detectors: Vec<Box<dyn ResourceDetector>>,
}

impl CompositeDetector {
    pub fn new() -> Self {
        Self {
            detectors: Vec::new(),
        }
    }

    pub fn with_detector(mut self, detector: Box<dyn ResourceDetector>) -> Self {
        self.detectors.push(detector);
        self
    }

    pub fn detect(&self) -> Resource {
        self.detectors
            .iter()
            .map(|d| d.detect())
            .fold(Resource::empty(), |acc, r| acc.merge(&r))
    }
}
```

## スパン属性の実装

### スパン属性マッパー

```rust
use tracing::{field::{Field, Visit}, Metadata, Span};
use opentelemetry::trace::{SpanKind, Status};
use std::collections::HashMap;

pub struct SpanAttributeMapper {
    attributes: HashMap<String, opentelemetry::Value>,
}

impl SpanAttributeMapper {
    pub fn new() -> Self {
        Self {
            attributes: HashMap::new(),
        }
    }

    /// tracingのフィールドをOTLP属性にマッピング
    pub fn map_field(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let name = field.name();
        let value_str = format!("{:?}", value);

        // セマンティックコンベンションに基づいてマッピング
        match name {
            // HTTP属性
            "http.method" | "http.request.method" => {
                self.attributes.insert("http.request.method".to_string(), value_str.into());
            }
            "http.status_code" | "http.response.status_code" => {
                if let Ok(code) = value_str.parse::<i64>() {
                    self.attributes.insert("http.response.status_code".to_string(), code.into());
                }
            }
            "http.url" | "url.full" => {
                self.attributes.insert("url.full".to_string(), value_str.into());
            }
            "http.target" | "url.path" => {
                self.attributes.insert("url.path".to_string(), value_str.into());
            }
            "http.host" | "server.address" => {
                self.attributes.insert("server.address".to_string(), value_str.into());
            }
            
            // データベース属性
            "db.system" => {
                self.attributes.insert("db.system".to_string(), value_str.into());
            }
            "db.statement" => {
                self.attributes.insert("db.statement".to_string(), value_str.into());
            }
            "db.name" => {
                self.attributes.insert("db.name".to_string(), value_str.into());
            }
            
            // RPC属性
            "rpc.system" => {
                self.attributes.insert("rpc.system".to_string(), value_str.into());
            }
            "rpc.service" => {
                self.attributes.insert("rpc.service".to_string(), value_str.into());
            }
            "rpc.method" => {
                self.attributes.insert("rpc.method".to_string(), value_str.into());
            }
            
            // その他の属性はそのまま記録
            _ => {
                self.attributes.insert(name.to_string(), value_str.into());
            }
        }
    }

    /// スパンの種類を決定
    pub fn determine_span_kind(&self) -> SpanKind {
        // 属性に基づいてスパンの種類を決定
        if self.attributes.contains_key("http.request.method") {
            if self.attributes.contains_key("http.client") {
                SpanKind::Client
            } else {
                SpanKind::Server
            }
        } else if self.attributes.contains_key("db.system") {
            SpanKind::Client
        } else if self.attributes.contains_key("rpc.system") {
            if self.attributes.contains_key("rpc.client") {
                SpanKind::Client
            } else {
                SpanKind::Server
            }
        } else if self.attributes.contains_key("messaging.system") {
            if self.attributes.get("messaging.operation").map(|v| v.as_str()) == Some("publish") {
                SpanKind::Producer
            } else {
                SpanKind::Consumer
            }
        } else {
            SpanKind::Internal
        }
    }

    /// スパン名を生成
    pub fn generate_span_name(&self, metadata: &Metadata) -> String {
        // HTTP
        if let Some(method) = self.attributes.get("http.request.method") {
            if let Some(route) = self.attributes.get("http.route") {
                return format!("{} {}", method.as_str(), route.as_str());
            }
            return method.as_str().to_string();
        }

        // Database
        if let Some(operation) = self.attributes.get("db.operation") {
            if let Some(table) = self.attributes.get("db.sql.table") {
                return format!("{} {}", operation.as_str(), table.as_str());
            }
            return operation.as_str().to_string();
        }

        // RPC
        if let Some(service) = self.attributes.get("rpc.service") {
            if let Some(method) = self.attributes.get("rpc.method") {
                return format!("{}/{}", service.as_str(), method.as_str());
            }
        }

        // Messaging
        if let Some(destination) = self.attributes.get("messaging.destination.name") {
            if let Some(operation) = self.attributes.get("messaging.operation") {
                return format!("{} {}", destination.as_str(), operation.as_str());
            }
        }

        // デフォルト: tracingのスパン名を使用
        metadata.name().to_string()
    }

    /// スパンステータスを決定
    pub fn determine_span_status(&self) -> Status {
        // HTTP
        if let Some(status_code) = self.attributes.get("http.response.status_code") {
            if let Some(code) = status_code.as_i64() {
                if code >= 500 {
                    return Status::error("");
                }
            }
        }

        // gRPC
        if let Some(grpc_status) = self.attributes.get("rpc.grpc.status_code") {
            if let Some(code) = grpc_status.as_i64() {
                if code != 0 {
                    return Status::error("");
                }
            }
        }

        // エラー属性
        if self.attributes.contains_key("error.type") {
            return Status::error("");
        }

        Status::Unset
    }

    pub fn into_attributes(self) -> Vec<opentelemetry::KeyValue> {
        self.attributes
            .into_iter()
            .map(|(k, v)| opentelemetry::KeyValue::new(k, v))
            .collect()
    }
}
```

### tracing Layer実装

```rust
use tracing::{Subscriber, span, Event};
use tracing_subscriber::{layer::Context, registry::LookupSpan, Layer};
use opentelemetry::trace::{Tracer, TracerProvider};

pub struct OpenTelemetryLayer<T> {
    tracer: T,
}

impl<T> OpenTelemetryLayer<T>
where
    T: Tracer + 'static,
{
    pub fn new(tracer: T) -> Self {
        Self { tracer }
    }
}

impl<S, T> Layer<S> for OpenTelemetryLayer<T>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    T: Tracer + 'static,
{
    fn on_new_span(&self, attrs: &span::Attributes<'_>, id: &span::Id, ctx: Context<'_, S>) {
        let span = ctx.span(id).expect("Span not found");
        
        // 属性を収集
        let mut mapper = SpanAttributeMapper::new();
        attrs.record(&mut mapper);
        
        // OTelスパンを作成
        let otel_span = self.tracer
            .span_builder(mapper.generate_span_name(attrs.metadata()))
            .with_kind(mapper.determine_span_kind())
            .with_attributes(mapper.into_attributes())
            .start(&self.tracer);
        
        // スパンに関連付け
        span.extensions_mut().insert(otel_span);
    }

    fn on_record(&self, id: &span::Id, values: &span::Record<'_>, ctx: Context<'_, S>) {
        let span = ctx.span(id).expect("Span not found");
        
        if let Some(otel_span) = span.extensions_mut().get_mut::<opentelemetry::trace::Span>() {
            let mut mapper = SpanAttributeMapper::new();
            values.record(&mut mapper);
            
            for kv in mapper.into_attributes() {
                otel_span.set_attribute(kv);
            }
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        // イベントをスパンイベントとして記録
        if let Some(span) = ctx.event_span(event) {
            if let Some(otel_span) = span.extensions().get::<opentelemetry::trace::Span>() {
                let mut mapper = SpanAttributeMapper::new();
                event.record(&mut mapper);
                
                otel_span.add_event(
                    event.metadata().name().to_string(),
                    mapper.into_attributes(),
                );
            }
        }
    }

    fn on_close(&self, id: span::Id, ctx: Context<'_, S>) {
        let span = ctx.span(&id).expect("Span not found");
        
        if let Some(mut otel_span) = span.extensions_mut().remove::<opentelemetry::trace::Span>() {
            // スパンステータスを設定
            let mapper = SpanAttributeMapper::new(); // 実際には属性を収集
            otel_span.set_status(mapper.determine_span_status());
            otel_span.end();
        }
    }
}
```

## tracing → OTLP マッピング

### マッピングルール

| tracing要素 | OTLP要素 | 変換ルール |
|------------|----------|-----------|
| `span!` | Span | スパン属性とメタデータをマッピング |
| `span!` のフィールド | Span Attributes | セマンティックコンベンションに従って正規化 |
| `info!`, `error!` など | Span Event | イベント名とフィールドをマッピング |
| `span.record()` | Span Attributes | 動的に属性を追加 |
| メタデータ(target, level) | Span Attributes | `code.namespace`, `level` として記録 |

### 使用例

```rust
use tracing::{info, span, Level};

// HTTPサーバーリクエスト
let span = span!(
    Level::INFO,
    "http_request",
    http.request.method = "GET",
    http.route = "/api/users/{id}",
    server.address = "api.example.com",
    server.port = 443,
    otel.kind = "server"  // SpanKind::Serverを明示
);

let _enter = span.enter();

// リクエスト処理中に属性を追加
span.record("http.response.status_code", 200);
span.record("http.response.body.size", 1024);

info!("Request processed successfully");

// データベースクエリ
let db_span = span!(
    Level::INFO,
    "db_query",
    db.system = "postgresql",
    db.name = "users_db",
    db.statement = "SELECT * FROM users WHERE id = $1",
    db.operation = "SELECT",
    db.sql.table = "users",
    server.address = "db.example.com",
    server.port = 5432,
    otel.kind = "client"
);
```

## エラーハンドリング

### エラーの記録

```rust
use tracing::{error, Span};

pub fn record_error<E: std::error::Error>(span: &Span, error: &E) {
    span.record("error.type", std::any::type_name::<E>());
    span.record("exception.type", std::any::type_name::<E>());
    span.record("exception.message", error.to_string().as_str());
    
    // スタックトレースを取得(オプション)
    #[cfg(feature = "backtrace")]
    {
        if let Some(backtrace) = error.backtrace() {
            span.record("exception.stacktrace", backtrace.to_string().as_str());
        }
    }
}

// 使用例
match risky_operation() {
    Ok(result) => result,
    Err(e) => {
        let span = Span::current();
        record_error(&span, &e);
        error!("Operation failed: {}", e);
        return Err(e);
    }
}
```

## パフォーマンス最適化

### サンプリング

```rust
use opentelemetry::sdk::trace::{Sampler, SamplingDecision};

// 確率ベースのサンプリング(10%)
let sampler = Sampler::TraceIdRatioBased(0.1);

// 親ベースのサンプリング
let sampler = Sampler::ParentBased(Box::new(Sampler::TraceIdRatioBased(0.1)));
```

### バッチ処理

```rust
use opentelemetry::sdk::trace::BatchConfig;

let batch_config = BatchConfig::default()
    .with_max_queue_size(2048)
    .with_max_export_batch_size(512)
    .with_scheduled_delay(std::time::Duration::from_secs(5));
```

### 属性の制限

```rust
// 長い文字列を切り詰める
fn truncate_string(s: &str, max_len: usize) -> String {
    if s.len() > max_len {
        format!("{}...", &s[..max_len])
    } else {
        s.to_string()
    }
}

// 使用例
span.record("db.statement", truncate_string(&query, 2048).as_str());
```

## テスト戦略

### ユニットテスト

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_span_name_generation_http() {
        let mut mapper = SpanAttributeMapper::new();
        mapper.attributes.insert("http.request.method".to_string(), "GET".into());
        mapper.attributes.insert("http.route".to_string(), "/api/users".into());
        
        let name = mapper.generate_span_name(&metadata);
        assert_eq!(name, "GET /api/users");
    }

    #[test]
    fn test_span_status_http_error() {
        let mut mapper = SpanAttributeMapper::new();
        mapper.attributes.insert("http.response.status_code".to_string(), 500.into());
        
        let status = mapper.determine_span_status();
        assert!(matches!(status, Status::Error(_)));
    }
}
```

### 統合テスト

```rust
#[tokio::test]
async fn test_http_span_export() {
    // テスト用のエクスポーターを設定
    let (tracer, _guard) = setup_test_tracer();
    
    // tracingレイヤーを設定
    let subscriber = tracing_subscriber::registry()
        .with(OpenTelemetryLayer::new(tracer));
    
    tracing::subscriber::set_global_default(subscriber).unwrap();
    
    // HTTPリクエストをシミュレート
    let span = span!(
        Level::INFO,
        "http_request",
        http.request.method = "GET",
        http.route = "/test"
    );
    
    let _enter = span.enter();
    info!("Test request");
    
    // エクスポートされたスパンを検証
    // (実際の実装では、テスト用のエクスポーターから取得)
}
```

## まとめ

このガイドに従って実装することで、以下を実現できます:

1. **標準準拠**: OpenTelemetryセマンティックコンベンションv1.40.0に完全準拠
2. **自動マッピング**: tracingのフィールドを自動的にOTLP属性に変換
3. **拡張性**: 新しいプロトコルや属性を簡単に追加可能
4. **パフォーマンス**: サンプリングとバッチ処理による効率的なエクスポート
5. **保守性**: 明確な構造とテストによる高い保守性

次のステップ:

1. 基本的なLayerとエクスポーターの実装
2. HTTP、Database、RPCの各プロトコルサポート
3. リソース検出器の実装
4. テストとドキュメントの充実
5. パフォーマンスの最適化
