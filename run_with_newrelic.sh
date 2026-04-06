#!/bin/bash
# New Relicにテレメトリを送信するための実行スクリプト

set -e

echo "🚀 Starting application with New Relic OTLP..."
echo ""

# 環境変数を設定
export OTEL_SERVICE_NAME="rust-tracing-otel-demo"
# New RelicはHTTP/Protobufの方が安定している場合があります
export OTEL_EXPORTER_OTLP_ENDPOINT="https://otlp.nr-data.net:4318"
export OTEL_EXPORTER_OTLP_PROTOCOL="http/protobuf"
export OTEL_EXPORTER_OTLP_HEADERS="api-key=xxx"
export OTEL_RESOURCE_ATTRIBUTES="service.namespace=demo,deployment.environment=production"
export RUST_LOG="info,rust_tracing_otel=debug"
export OTEL_EXPORTER_OTLP_TIMEOUT="30"
export RUST_BACKTRACE=1

echo "📊 Configuration:"
echo "  Service Name: $OTEL_SERVICE_NAME"
echo "  Endpoint: $OTEL_EXPORTER_OTLP_ENDPOINT"
echo "  Protocol: $OTEL_EXPORTER_OTLP_PROTOCOL"
echo ""

# 引数がない場合はaxum_serverを実行
EXAMPLE="${1:-axum_server}"

echo "🎯 Running example: $EXAMPLE"
echo ""

cargo run --example "$EXAMPLE"
