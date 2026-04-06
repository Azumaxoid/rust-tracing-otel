//! テレメトリファクトリー

use std::sync::Arc;
use crate::config::TelemetryConfig;
use crate::providers::{SpanProvider, MetricsProvider};

/// 環境タイプ
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvironmentType {
    /// 通常のサーバー環境
    Standard,
}

/// テレメトリファクトリー
pub struct TelemetryFactory;

impl TelemetryFactory {
    /// 環境を自動検出
    pub fn detect_environment() -> EnvironmentType {
        tracing::info!("🔍 Environment Detection: Standard");
        EnvironmentType::Standard
    }

    /// 環境タイプを手動で指定して検出をオーバーライド
    pub fn detect_environment_with_override(override_env: Option<EnvironmentType>) -> EnvironmentType {
        match override_env {
            Some(env) => {
                tracing::info!("🔍 Environment Detection: Override to {:?}", env);
                env
            }
            None => Self::detect_environment(),
        }
    }

    /// Spanプロバイダーを作成
    pub fn create_span_provider(
        _env: EnvironmentType,
        config: &TelemetryConfig,
    ) -> Arc<dyn SpanProvider> {
        tracing::info!("🏭 Creating StandardSpanProvider");
        #[cfg(test)]
        {
            Arc::new(crate::providers::mock::MockSpanProvider)
        }
        #[cfg(not(test))]
        {
            Arc::new(crate::providers::StandardSpanProvider::new(config.clone()))
        }
    }

    /// メトリクスプロバイダーを作成
    pub fn create_metrics_provider(
        _env: EnvironmentType,
        config: &TelemetryConfig,
    ) -> Arc<dyn MetricsProvider> {
        tracing::info!("🏭 Creating StandardMetricsProvider");
        #[cfg(test)]
        {
            Arc::new(crate::providers::mock::MockMetricsProvider)
        }
        #[cfg(not(test))]
        {
            Arc::new(crate::providers::StandardMetricsProvider::new(config.clone()))
        }
    }
}
