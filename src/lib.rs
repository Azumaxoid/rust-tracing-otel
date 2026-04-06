//! # rust-tracing-otel
//! 
//! OpenTelemetry 0.31.0ベースのテレメトリライブラリ
//! 
//! このクレートは、Rustの`tracing`ライブラリとOpenTelemetryを統合し、
//! OpenTelemetry Semantic Conventions v1.40.0に準拠したテレメトリデータを生成します。
//! 
//! ## 特徴
//! 
//! - **環境自動検出**: 通常のサーバー環境とAWS Lambda環境を自動検出
//! - **セマンティックコンベンション準拠**: OpenTelemetry v1.40.0の最新仕様に対応
//! - **OTLP対応**: gRPC、HTTP/Protobufプロトコルをサポート
//! - **即座フラッシュ**: Lambda環境では自動的に即座フラッシュモードを使用
//! - **包括的な属性サポート**: HTTP、Database、RPC、Messaging、Gen AI等
//! 
//! ## 使用例
//! 
//! ### 基本的な使用方法
//! 
//! ```rust,no_run
//! use rust_tracing_otel::TelemetryManager;
//! use tracing::info;
//! 
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     // 環境変数から設定を読み込み
//!     let manager = TelemetryManager::from_env()?;
//!     
//!     // テレメトリを初期化
//!     manager.init().await?;
//! 
//!     // スパンを記録
//!     info!("Application started");
//! 
//!     // シャットダウン
//!     manager.shutdown().await?;
//!     Ok(())
//! }
//! ```
//! 
//! ### HTTPサーバーでの使用
//! 
//! ```rust,no_run
//! use rust_tracing_otel::{TelemetryManager, KeyValue};
//! use tracing::{info_span, Instrument};
//! 
//! async fn handle_request(manager: &TelemetryManager) {
//!     let span = info_span!(
//!         "http_request",
//!         http.request.method = "GET",
//!         http.route = "/api/users",
//!         otel.kind = "server"
//!     );
//!     
//!     async {
//!         // リクエスト処理
//!         manager.record_http_request("GET", "/api/users", 200);
//!     }
//!     .instrument(span)
//!     .await;
//! }
//! ```
//! 
//! ### Lambda関数での使用
//! 
//! ```rust,no_run
//! use rust_tracing_otel::TelemetryManager;
//! 
//! async fn lambda_handler(manager: &TelemetryManager) {
//!     // 処理...
//!     
//!     // Lambda関数終了前に必ずフラッシュ
//!     manager.force_flush().await.ok();
//! }
//! ```
//! 
//! ## 環境変数
//! 
//! - `OTEL_SERVICE_NAME`: サービス名（必須）
//! - `OTEL_SERVICE_VERSION`: サービスバージョン
//! - `OTEL_RESOURCE_ATTRIBUTES`: リソース属性（カンマ区切り）
//! - `OTEL_EXPORTER_OTLP_ENDPOINT`: OTLPエンドポイント
//! - `OTEL_EXPORTER_OTLP_PROTOCOL`: プロトコル（grpc, http/protobuf）
//! - `OTEL_EXPORTER_OTLP_TIMEOUT`: エクスポートタイムアウト（秒）
//! - `RUST_TRACING_OTEL_LAMBDA_MODE`: Lambda モード強制有効化

pub mod config;
pub mod error;
pub mod factory;
pub mod manager;
pub mod providers;

// Re-export main types
pub use config::{TelemetryConfig, OtlpProtocol};
pub use error::TelemetryError;
pub use factory::{TelemetryFactory, EnvironmentType};
pub use manager::TelemetryManager;
pub use providers::{
    SpanProvider, StandardSpanProvider,
    MetricsProvider, StandardMetricsProvider,
    SpanGuard, AsyncSpanGuard
};

// Re-export OpenTelemetry types for convenience
pub use opentelemetry::KeyValue;
pub use opentelemetry::trace::{Span, Tracer, TracerProvider};
pub use opentelemetry::metrics::{Counter, Histogram, Meter, MeterProvider};

/// Result type for telemetry operations
pub type Result<T> = std::result::Result<T, TelemetryError>;
