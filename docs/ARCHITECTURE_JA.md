# アーキテクチャ

Jarvish を構成する4つのコアコンポーネントとその関係を説明します。

> [Jarvish](README_JA.md) ドキュメントの一部です。

## 🏗️ アーキテクチャ

Jarvish は、高度にモジュール化された4つのコアコンポーネントで構成されています。

```mermaid
graph TB
    User(["ユーザー"]) --> A["Line Editor (reedline)"]
    A --> B["Execution Engine"]
    B --> B1["ビルトインコマンド (cd, exit, alias...)"]
    B --> B2["外部コマンド (PTY + I/O キャプチャ)"]
    B --> D["AI Brain (OpenAI / Anthropic / OpenCode / Tools)"]
    B2 --> C["Black Box"]
    D --> C
    C --> C1[("history.db (SQLite)")]
    C --> C2[("blobs/ (SHA-256 + zstd)")]
```

| コンポーネント       | 役割                                                                                   |
| :------------------- | :------------------------------------------------------------------------------------- |
| **Line Editor**      | `reedline` ベースのREPL。非同期Gitプロンプト、ハイライト、履歴サジェストを提供。       |
| **Execution Engine** | コマンドのパース、ディスパッチ、そしてPTYセッションを用いた確実なI/Oキャプチャを実行。 |
| **Black Box**        | ターミナルの全記憶を司るストレージエンジン。SQLiteと圧縮Blobのハイブリッド構造。       |
| **AI Brain**         | 自然言語/コマンドの意図分類と、コンテキストを理解した自律的エージェントループを駆動。  |
