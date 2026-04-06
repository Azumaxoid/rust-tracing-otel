//! テレメトリ設定
//! 
//! OpenTelemetry Semantic Conventions v1.40.0 準拠

use std::collections::HashMap;
use std::time::Duration;
use crate::error::TelemetryError;

/// OTLPプロトコル
#[derive(Debug, Clone)]
pub enum OtlpProtocol {
    Grpc,
    HttpProtobuf,
    HttpJson,
}

impl Default for OtlpProtocol {
    fn default() -> Self {
        Self::Grpc
    }
}

/// テレメトリ設定
#[derive(Debug, Clone)]
pub struct TelemetryConfig {
    // Service attributes (OpenTelemetry Semantic Conventions)
    pub service_name: String,
    pub service_version: String,
    pub service_namespace: Option<String>,
    pub service_instance_id: Option<String>,
    
    // Deployment attributes
    pub deployment_environment: String,
    
    // OTLP exporter settings
    pub otlp_endpoint: String,
    pub otlp_protocol: OtlpProtocol,
    pub export_timeout: Duration,
    pub batch_timeout: Duration,
    pub max_export_batch_size: usize,
    pub headers: HashMap<String, String>,
    
    // Resource detection
    pub enable_resource_detection: bool,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        // Lambda環境では適切なデフォルト設定を使用
        let (endpoint, protocol) = if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() {
            // Lambda環境ではHTTPプロトコルを使用
            ("http://localhost:4318".to_string(), OtlpProtocol::HttpProtobuf)
        } else {
            // 通常環境ではgRPCを使用
            ("http://localhost:4317".to_string(), OtlpProtocol::Grpc)
        };
        
        Self {
            service_name: "rust-tracing-otel".to_string(),
            service_version: env!("CARGO_PKG_VERSION").to_string(),
            service_namespace: None,
            service_instance_id: None,
            deployment_environment: "development".to_string(),
            otlp_endpoint: endpoint,
            otlp_protocol: protocol,
            export_timeout: Duration::from_secs(30),
            batch_timeout: Duration::from_secs(5),
            max_export_batch_size: 512,
            headers: HashMap::new(),
            enable_resource_detection: true,
        }
    }
}

impl TelemetryConfig {
    /// 新しいビルダーを作成
    pub fn builder() -> TelemetryConfigBuilder {
        TelemetryConfigBuilder {
            config: Self::default(),
        }
    }

    /// 環境変数から設定を読み込み
    /// 
    /// OpenTelemetry環境変数仕様に準拠:
    /// - OTEL_SERVICE_NAME
    /// - OTEL_SERVICE_VERSION (非標準だが便利)
    /// - OTEL_RESOURCE_ATTRIBUTES (service.namespace, deployment.environment等)
    /// - OTEL_EXPORTER_OTLP_ENDPOINT
    /// - OTEL_EXPORTER_OTLP_PROTOCOL
    /// - OTEL_EXPORTER_OTLP_TIMEOUT
    pub fn from_env() -> Result<Self, TelemetryError> {
        let mut config = Self::default();

        // OTEL_SERVICE_NAME (標準)
        if let Ok(service_name) = std::env::var("OTEL_SERVICE_NAME") {
            config.service_name = service_name;
        }

        // OTEL_SERVICE_VERSION (非標準だが便利)
        if let Ok(service_version) = std::env::var("OTEL_SERVICE_VERSION") {
            config.service_version = service_version;
        }

        // OTEL_RESOURCE_ATTRIBUTES からパース
        if let Ok(attrs) = std::env::var("OTEL_RESOURCE_ATTRIBUTES") {
            for pair in attrs.split(',') {
                if let Some((key, value)) = pair.split_once('=') {
                    match key.trim() {
                        "service.name" => config.service_name = value.trim().to_string(),
                        "service.version" => config.service_version = value.trim().to_string(),
                        "service.namespace" => config.service_namespace = Some(value.trim().to_string()),
                        "service.instance.id" => config.service_instance_id = Some(value.trim().to_string()),
                        "deployment.environment" => config.deployment_environment = value.trim().to_string(),
                        _ => {} // 他の属性は無視（リソース検出で処理）
                    }
                }
            }
        }

        // 後方互換性のため OTEL_ENVIRONMENT も確認
        if let Ok(environment) = std::env::var("OTEL_ENVIRONMENT") {
            config.deployment_environment = environment;
        }

        // OTEL_EXPORTER_OTLP_ENDPOINT
        if let Ok(endpoint) = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT") {
            config.otlp_endpoint = endpoint;
        }

        // OTEL_EXPORTER_OTLP_PROTOCOL
        if let Ok(protocol) = std::env::var("OTEL_EXPORTER_OTLP_PROTOCOL") {
            config.otlp_protocol = match protocol.as_str() {
                "grpc" => OtlpProtocol::Grpc,
                "http/protobuf" => OtlpProtocol::HttpProtobuf,
                "http/json" => OtlpProtocol::HttpJson,
                _ => return Err(TelemetryError::configuration_error(
                    "OTEL_EXPORTER_OTLP_PROTOCOL",
                    format!("Unsupported protocol: {}", protocol),
                )),
            };
        }

        // OTEL_EXPORTER_OTLP_TIMEOUT
        if let Ok(timeout) = std::env::var("OTEL_EXPORTER_OTLP_TIMEOUT") {
            match timeout.parse::<u64>() {
                Ok(seconds) => config.export_timeout = Duration::from_secs(seconds),
                Err(_) => return Err(TelemetryError::configuration_error(
                    "OTEL_EXPORTER_OTLP_TIMEOUT",
                    "Invalid timeout value",
                )),
            }
        }

        // OTEL_EXPORTER_OTLP_HEADERS
        if let Ok(headers) = std::env::var("OTEL_EXPORTER_OTLP_HEADERS") {
            for pair in headers.split(',') {
                if let Some((key, value)) = pair.split_once('=') {
                    config.headers.insert(key.trim().to_string(), value.trim().to_string());
                }
            }
        }

        Ok(config)
    }

    /// 設定を検証
    pub fn validate(&self) -> Result<(), TelemetryError> {
        if self.service_name.is_empty() {
            return Err(TelemetryError::configuration_error(
                "service_name",
                "Service name cannot be empty (required by OpenTelemetry Semantic Conventions)",
            ));
        }

        if self.otlp_endpoint.is_empty() {
            return Err(TelemetryError::configuration_error(
                "otlp_endpoint",
                "OTLP endpoint cannot be empty",
            ));
        }

        if self.export_timeout.is_zero() {
            return Err(TelemetryError::configuration_error(
                "export_timeout",
                "Export timeout must be greater than zero",
            ));
        }

        if self.max_export_batch_size == 0 {
            return Err(TelemetryError::configuration_error(
                "max_export_batch_size",
                "Max export batch size must be greater than zero",
            ));
        }

        Ok(())
    }
}

/// テレメトリ設定ビルダー
pub struct TelemetryConfigBuilder {
    config: TelemetryConfig,
}

impl TelemetryConfigBuilder {
    /// サービス名を設定 (service.name)
    pub fn service_name(mut self, name: impl Into<String>) -> Self {
        self.config.service_name = name.into();
        self
    }

    /// サービスバージョンを設定 (service.version)
    pub fn service_version(mut self, version: impl Into<String>) -> Self {
        self.config.service_version = version.into();
        self
    }

    /// サービス名前空間を設定 (service.namespace)
    pub fn service_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.config.service_namespace = Some(namespace.into());
        self
    }

    /// サービスインスタンスIDを設定 (service.instance.id)
    pub fn service_instance_id(mut self, instance_id: impl Into<String>) -> Self {
        self.config.service_instance_id = Some(instance_id.into());
        self
    }

    /// デプロイメント環境を設定 (deployment.environment)
    pub fn deployment_environment(mut self, env: impl Into<String>) -> Self {
        self.config.deployment_environment = env.into();
        self
    }

    /// 環境を設定（後方互換性のため）
    #[deprecated(note = "Use deployment_environment instead")]
    pub fn environment(self, env: impl Into<String>) -> Self {
        self.deployment_environment(env)
    }

    /// OTLPエンドポイントを設定
    pub fn otlp_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.config.otlp_endpoint = endpoint.into();
        self
    }

    /// OTLPプロトコルを設定
    pub fn otlp_protocol(mut self, protocol: OtlpProtocol) -> Self {
        self.config.otlp_protocol = protocol;
        self
    }

    /// エクスポートタイムアウトを設定
    pub fn export_timeout(mut self, timeout: Duration) -> Self {
        self.config.export_timeout = timeout;
        self
    }

    /// バッチタイムアウトを設定
    pub fn batch_timeout(mut self, timeout: Duration) -> Self {
        self.config.batch_timeout = timeout;
        self
    }

    /// 最大エクスポートバッチサイズを設定
    pub fn max_export_batch_size(mut self, size: usize) -> Self {
        self.config.max_export_batch_size = size;
        self
    }

    /// ヘッダーを追加
    pub fn header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.insert(key.into(), value.into());
        self
    }

    /// リソース検出を有効/無効化
    pub fn enable_resource_detection(mut self, enable: bool) -> Self {
        self.config.enable_resource_detection = enable;
        self
    }

    /// 設定をビルド
    pub fn build(self) -> Result<TelemetryConfig, TelemetryError> {
        self.config.validate()?;
        Ok(self.config)
    }
}
