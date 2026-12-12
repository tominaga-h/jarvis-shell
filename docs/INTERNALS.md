# Internals

jarvish のモジュール構成と、崩してはいけない設計判断（開発者向け）。
ユーザー向けの概要は [ARCHITECTURE.md](ARCHITECTURE.md) を参照。

## Components

4つのコアコンポーネントは疎結合に保つ。

| Component | Module | Role |
| --- | --- | --- |
| Line Editor | `src/cli/` | reedline REPL, prompt, syntax highlighting, autocomplete |
| Execution Engine | `src/engine/` | builtins, external commands via PTY, I/O capture (tee), AI dispatch |
| Black Box | `src/storage/` | SQLite (`history.db`) + SHA-256/zstd blob store (`~/.local/share/jarvish/`) |
| AI Brain | `src/ai/` + `src/shell/` | LLM API, NL classifier, autonomous agent loop with tool calls |

## Source Layout

```
src/
├── main.rs           # Entry point (clap args, session_id, logging init)
├── logging.rs        # tracing setup, debug log dir: ./var/logs
├── ai/               # client/, tools/, prompts.rs, stream.rs, types.rs
├── engine/           # builtins/, classifier/, dispatch/, exec/, parser/
│                     # pty.rs, redirect.rs, terminal.rs, expand.rs, io.rs
├── shell/            # mod.rs (Shell struct), ai_router.rs, input.rs,
│                     # editor.rs, investigate.rs
├── storage/          # history.rs, blob.rs, cleanup.rs, context.rs, record.rs, sanitizer.rs
├── config/           # mod.rs, defaults.rs
└── cli/              # prompt/, completer/, highlighter/, banner.rs, jarvis.rs
```

## Design Decisions

- **I/O Capture (tee)**: 外部コマンドの stdout/stderr は端末へ流すと同時にメモリへ取り込み、実行後に Black Box へ保存する。
- **PTY for interactive programs**: `vim`、`top` などは PTY（`src/engine/pty.rs`）経由で実行し、ネイティブに動かす。
- **Secret masking**: `src/storage/sanitizer.rs` が Black Box へ保存する前に API キーやトークンを除去する。
- **Async Git prompt**: Git status の取得は Stale-While-Revalidate（バックグラウンドスレッド）で行い、UI のちらつきをなくす。
- **Session isolation**: シェルプロセスごとにランダムな `session_id: i64` と `session_key`（6桁 hex）を持ち、履歴 DB のグループ化とログファイルのプレフィックスに使う。
- **Builtins run in-process**: [CLAUDE.md](../CLAUDE.md) の Invariants を参照。
- **carapace via zsh on macOS**: [CLAUDE.md](../CLAUDE.md) の Invariants を参照。
