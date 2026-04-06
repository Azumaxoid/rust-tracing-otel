# OpenTelemetry セマンティックコンベンション実装ガイド

このディレクトリには、RustのtracingライブラリからOTLPへのデータ変換を実装するための、OpenTelemetryセマンティックコンベンション(v1.40.0準拠)の定義が含まれています。

## 概要

OpenTelemetryセマンティックコンベンションは、テレメトリデータに一貫した意味を持たせるための標準的な属性セットです。このガイドでは、以下のデータ種類ごとに実装ルールを定義しています:

1. **Resource Attributes** - テレメトリを生成するエンティティ(サービス、ホスト、プロセスなど)を記述
2. **Span Attributes** - トレースのスパン(操作単位)に付与する属性
3. **Metrics Attributes** - メトリクスに付与する属性
4. **Logs/Events Attributes** - ログやイベントに付与する属性

## ファイル構成

```
semantic-conventions/
├── README.md                          # このファイル
├── conventions.yaml                   # 全セマンティックコンベンションの統合定義
├── resource-conventions.yaml          # リソース属性の定義
├── span-conventions.yaml              # スパン属性の定義
├── metrics-conventions.yaml           # メトリクス属性の定義
└── implementation-guide.md            # 実装詳細ガイド
```

## 使用方法

### 1. YAMLファイルの読み込み

各YAMLファイルは、Rustのコード生成や実行時の属性検証に使用できます:

```rust
// 例: serdeでYAMLを読み込む
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
struct SemanticConventions {
    resource_attributes: Vec<AttributeDefinition>,
    span_attributes: Vec<AttributeDefinition>,
    // ...
}
```

### 2. 実装ガイドの参照

`implementation-guide.md`には、各属性カテゴリの実装方法、マッピングルール、注意点が記載されています。

### 3. tracing → OTLP マッピング

Rustの`tracing`ライブラリのフィールドをOTLP属性にマッピングする際の基本ルール:

- `tracing::span!` のフィールド → Span Attributes
- `tracing::info!` などのフィールド → Event/Log Attributes
- プロセス/サービス情報 → Resource Attributes

## バージョン情報

- **OpenTelemetry Semantic Conventions**: v1.40.0 (2026年2月)
- **OpenTelemetry Specification**: v1.55.0

## 参考リンク

- [OpenTelemetry Semantic Conventions](https://opentelemetry.io/docs/specs/semconv/)
- [Trace Semantic Conventions](https://opentelemetry.io/docs/specs/semconv/general/trace/)
- [Resource Semantic Conventions](https://opentelemetry.io/docs/specs/semconv/resource/)
- [GitHub Repository](https://github.com/open-telemetry/semantic-conventions)

## 更新履歴

- 2026-04-01: 初版作成 (v1.40.0準拠)
