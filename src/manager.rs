//! テレメトリマネージャー

use std::sync::Arc;
use opentelemetry::KeyValue;
use crate::config::TelemetryConfig;
use crate::error::TelemetryError;
use crate::factory::TelemetryFactory;
use crate::providers::{SpanProvider, MetricsProvider};

/// テレメトリマネージャー
/// 
/// スパンプロバイダーとメトリクスプロバイダーを統合管理します。
/// 環境（Standard/Lambda）に応じて適切なプロバイダーを自動選択します。
pub struct TelemetryManager {
    span_provider: Arc<dyn SpanProvider>,
    metrics_provider: Arc<dyn MetricsProvider>,
    config: TelemetryConfig,
}

impl TelemetryManager {
    /// 新しいマネージャーを作成
    /// 
    /// 環境を自動検出し、適切なプロバイダーを作成します。
    pub fn new(config: TelemetryConfig) -> Self {
        let env = TelemetryFactory::detect_environment();
        
        let span_provider = TelemetryFactory::create_span_provider(env, &config);
        let metrics_provider = TelemetryFactory::create_metrics_provider(env, &config);

        Self {
            span_provider,
            metrics_provider,
            config,
        }
    }

    /// 環境変数から設定を読み込んでマネージャーを作成
    pub fn from_env() -> Result<Self, TelemetryError> {
        let config = TelemetryConfig::from_env()?;
        Ok(Self::new(config))
    }

    /// マネージャーを初期化
    /// 
    /// スパンプロバイダーとメトリクスプロバイダーを初期化します。
    /// この関数は、テレメトリを使用する前に必ず呼び出す必要があります。
    pub async fn init(&self) -> Result<(), TelemetryError> {
        tracing::info!("🚀 Initializing TelemetryManager");
        self.span_provider.init().await?;
        self.metrics_provider.init().await?;
        tracing::info!("✅ TelemetryManager initialized successfully");
        Ok(())
    }

    /// マネージャーをシャットダウン
    /// 
    /// すべてのプロバイダーをシャットダウンし、バッファリングされたデータをフラッシュします。
    pub async fn shutdown(&self) -> Result<(), TelemetryError> {
        tracing::info!("🛑 Shutting down TelemetryManager");
        // 逆順でシャットダウン
        let _ = self.metrics_provider.shutdown().await;
        let _ = self.span_provider.shutdown().await;
        tracing::info!("✅ TelemetryManager shutdown completed");
        Ok(())
    }

    /// 強制フラッシュ（Lambda環境用）
    /// 
    /// すべてのプロバイダーのバッファリングされたデータを即座にエクスポートします。
    /// Lambda関数の終了前に呼び出すことで、データの損失を防ぎます。
    pub async fn force_flush(&self) -> Result<(), TelemetryError> {
        tracing::info!("🚀 TelemetryManager: Starting force flush of all providers");
        
        // スパンプロバイダーをフラッシュ
        tracing::info!("📊 TelemetryManager: Flushing span provider...");
        if let Err(e) = self.span_provider.force_flush().await {
            tracing::error!("❌ TelemetryManager: Span flush failed: {}", e);
            return Err(e);
        }
        tracing::info!("✅ TelemetryManager: Span provider flushed successfully");
        
        // メトリクスプロバイダーをフラッシュ
        tracing::info!("📊 TelemetryManager: Flushing metrics provider...");
        if let Err(e) = self.metrics_provider.force_flush().await {
            tracing::error!("❌ TelemetryManager: Metrics flush failed: {}", e);
            return Err(e);
        }
        tracing::info!("✅ TelemetryManager: Metrics provider flushed successfully");
        
        tracing::info!("🏁 TelemetryManager: Force flush completed");
        Ok(())
    }

    // ========================================
    // Span関連メソッド
    // ========================================

    /// spanにエラー情報を記録
    /// 
    /// OpenTelemetry Semantic Conventions v1.40.0に準拠:
    /// - exception.type
    /// - exception.message
    /// - exception.stacktrace
    pub fn record_error_in_span(&self, error: &dyn std::error::Error) {
        self.span_provider.record_error_in_span(error);
    }

    /// 指定した span にエラー情報を記録 (entry span 集約用)
    ///
    /// `error_propagation.aggregate_to_root` ルールに基づき、HTTP ミドルウェア等から
    /// ルートスパン (span.kind = SERVER / CONSUMER) に対して明示的にエラーを記録する際に使用する。
    pub fn record_error_in(&self, span: &tracing::Span, error: &dyn std::error::Error) {
        self.span_provider.record_error_in(span, error);
    }

    /// ユーザー・テナント情報を記録
    /// 
    /// カスタム属性:
    /// - user.id
    /// - tenant.id
    pub fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        self.span_provider.record_user_info(user_id, tenant_id);
    }

    /// HTTPリクエスト情報を記録
    /// 
    /// OpenTelemetry Semantic Conventions v1.40.0に準拠:
    /// - http.request.method
    /// - http.route
    /// - http.response.status_code
    pub fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        self.span_provider.record_http_request(method, path, status_code);
    }

    // ========================================
    // メトリクス関連メソッド
    // ========================================

    /// HTTPリクエストメトリクスを記録
    /// 
    /// OpenTelemetry Semantic Conventions v1.40.0に準拠:
    /// - http.server.request.duration (Histogram)
    /// - http.server.active_requests (UpDownCounter)
    pub fn record_request_metrics(
        &self,
        endpoint: &str,
        method: &str,
        status_code: u16,
        duration_ms: f64,
        error: Option<&dyn std::error::Error>,
    ) {
        self.metrics_provider.record_request_metrics(endpoint, method, status_code, duration_ms, error);
    }

    /// カスタムメトリクスを記録
    pub fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>) {
        self.metrics_provider.record_custom_metric(name, value, attributes);
    }

    /// データベース操作の継続時間メトリクスを記録
    /// 
    /// OpenTelemetry Semantic Conventions v1.40.0に準拠:
    /// - db.client.operation.duration (Histogram)
    /// 
    /// # 引数
    /// * `duration_secs` - データベース操作の継続時間（秒）
    /// * `attributes` - メトリクス属性（db.system, db.operation等）
    pub fn record_db_operation_duration(&self, duration_secs: f64, attributes: Vec<KeyValue>) {
        self.metrics_provider.record_db_operation_duration(duration_secs, attributes);
    }

    /// データベース操作で返された行数メトリクスを記録
    /// 
    /// OpenTelemetry Semantic Conventions v1.40.0に準拠:
    /// - db.client.response.returned_rows (Histogram)
    /// 
    /// # 引数
    /// * `rows` - 返された行数
    /// * `attributes` - メトリクス属性（db.system, db.operation等）
    pub fn record_db_response_returned_rows(&self, rows: u64, attributes: Vec<KeyValue>) {
        self.metrics_provider.record_db_response_returned_rows(rows, attributes);
    }

    // ========================================
    // アクセサー
    // ========================================

    /// 設定を取得
    pub fn config(&self) -> &TelemetryConfig {
        &self.config
    }

    /// スパンプロバイダーを取得
    pub fn span_provider(&self) -> &Arc<dyn SpanProvider> {
        &self.span_provider
    }

    /// メトリクスプロバイダーを取得
    pub fn metrics_provider(&self) -> &Arc<dyn MetricsProvider> {
        &self.metrics_provider
    }
}
