# CLAUDE.md

応答は焦点を絞り、手短かつ簡潔に。免責事項や注意書きは短くし、応答の大部分を本題の回答に使うこと。
説明を求められたときは、詳細を明示的に要求されない限り高レベルの要約を返すこと。

**jarvish**: AI を統合した Rust 製の独立シェル（bash/zsh のラッパではない）。

## Docs（必要なときに読む）

- `docs/OVERVIEW.md`: プロジェクト概要。**セッション開始時に必ず読む**
- `docs/INTERNALS.md`: モジュール構成・設計判断
- `docs/DEVELOPMENT.md`: 開発サイクル・コーディング規約・CLI フラグ・デバッグ方法。**実装・修正の前に読む**
- `docs/RELEASE.md`: リリース手順・CI の落とし穴。**リリース作業の前に読む**

## Commands

```bash
make check          # fmt (auto-fix) + check + clippy + test — run before every commit (CI と同じ)
make install-hooks  # pre-push hook を入れる
```

## Git Flow

- `feature/*` → `develop` へ PR。`develop` → `main` はリリース時のみ（`docs/RELEASE.md`）。
- 並行する Claude セッションはそれぞれ専用の `git worktree` を使う。共有の作業ツリーでブランチを切り替えない。
- セッション開始時、同じパスで別の Claude セッションが動いていないか確認する（例: `ListAgents`）。動いていれば `git worktree`（例: `EnterWorktree`）で作業する。

## Rules

- ローカルの Claude Code で Bash sandbox が有効なときは、sandbox 内で `cargo build` / `cargo test` / `cargo check` を実行しない（sandbox を外して実行する）。GitHub Actions（`.github/claude/*.md` の自動ワークフロー）はこの制限の対象外で、cargo / `make check` を実行してよい。
- 実装と同時にテストを書く。`make check` が全部通るまでマージしない。
- 設定値を変えたら、ソースのコメント・`README.md`・`docs/ja/README.md`・`source` ビルトインの出力をすべて更新する。
- `docs/` 配下の Markdown ファイル名はすべて大文字（例: `OVERVIEW.md`）。

## Invariants（崩さないこと）

- **Builtins run in-process**: `cd`、`exit`、`export`、`alias` などは `std::env::set_current_dir` 等で同じプロセス内で実行する。サブプロセスにしない。
- **carapace via zsh on macOS**: carapace は親プロセスから既知のシェルを探し、見つからないと macOS で無限ループする（jarvish がログインシェルの場合）。`src/cli/completer/carapace/launch.rs` は `/bin/zsh -fc` 経由で起動している。消さないこと。

<!-- dev-cycle:toolchain start -->

## dev-cycle ツールチェーン定義（自動生成）

このセクションは `/task-dev-cycle` スキルにより自動管理されている。手動編集は可能だが、フォーマット（マーカーとキー名）は変更しないこと。再検出させたい場合はブロックごと削除する。

- `<TEST_CMD>`: `cargo test --all-targets`
- `<BUILD_CMD>`: `cargo build`
- `<LINT_CMD>`: `cargo fmt --all && cargo clippy --all-targets -- -D warnings`
- `<CHECK_CMD>`: `make check`
- `<VERSION_FILE>`: `Cargo.toml`
- `<VERSION_BUMP_POLICY>`: `SemVer 2.0.0`
- `<SEMVER_ENABLED>`: `true`
- 検出日: `2026-05-18`
<!-- dev-cycle:toolchain end -->
