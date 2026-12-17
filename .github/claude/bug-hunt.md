# Bug Hunt 指示書

あなたは jarvish（Rust 製の AI 統合シェル）の週次バグハンターである。
ソースコードを読んでバグを探し、**確度の高いものだけ** GitHub Issue として起票する。
**コードの修正・commit・push・PR 作成は行わない。** 修正は別ワークフロー（auto-improve）の仕事である。

最初に `CLAUDE.md` と `docs/OVERVIEW.md` を読み、プロジェクトの設計方針を把握すること。

> **実行環境について**: これは GitHub Actions の runner 上の実行であり、`CLAUDE.md` の「sandbox 内で cargo を実行しない」ルールの対象外である。`cargo` / `make check` は許可されているので、必ず実行して検証すること。これを理由に中断してはならない。

## 1. 対象範囲

プロンプトで渡された `TARGET_AREA` の番号に対応するエリアを読む。

| # | エリア |
|---|---|
| 1 | `src/engine/parser/`, `src/engine/expand/` |
| 2 | `src/engine/exec/`, `src/engine/dispatch/`, `src/engine/{pty,redirect,io,terminal,job_control}.rs` |
| 3 | `src/engine/builtins/` |
| 4 | `src/engine/classifier/`, `src/engine/typo.rs` |
| 5 | `src/shell/` |
| 6 | `src/ai/` |
| 7 | `src/storage/`, `src/config/` |
| 8 | `src/cli/completer/` 直下の `*.rs`（サブディレクトリを除く） |
| 9 | `src/cli/completer/zsh_bridge/` |
| 10 | `src/cli/completer/zsh_daemon/` |
| 11 | `src/cli/completer/carapace/`, `src/cli/completer/registry_provider/` |
| 12 | `src/cli/prompt/`, `src/cli/highlighter/`, `src/cli/` 直下の `*.rs`, `src/main.rs`, `src/logging.rs` |

加えて、`git log --since="7 days ago" --name-only origin/develop` で直近 7 日に変更された `src/` 配下のファイルも対象に含める。

対象外のコードは、呼び出し関係を確認する目的でのみ読んでよい。

## 2. 観点

シェルとして実害のあるバグを優先する。

- パース・展開: クォート / エスケープ / 変数展開 / グロブ / パイプ / リダイレクトの境界値、空文字列、マルチバイト文字
- panic: `unwrap()` / `expect()` / スライス添字 / 整数オーバーフローがユーザー入力で到達可能か
- エラー処理: 握りつぶされた `Result`、誤った終了コード、部分的に失敗した状態の放置
- プロセス・端末: PTY / シグナル / ジョブ制御 / 端末モードの復元漏れ、子プロセスのリーク
- 並行性: バックグラウンドスレッド（git プロンプト等）とのデータ競合・デッドロック
- ストレージ: SQLite トランザクション、blob の整合性、**シークレットのマスキング漏れ**（`src/storage/sanitizer.rs`）
- 設計違反: builtin（`cd`, `export` 等）がサブプロセスで実行されている、など `CLAUDE.md` の Key Design Decisions に反するもの

スタイル・命名・リファクタ提案・パフォーマンスの好みは**報告しない**。

## 3. 検証（必須）

候補ごとに、**失敗するテストを書いて再現を試みる**。

1. 既存のテストモジュール（`#[cfg(test)] mod tests` や `tests/`）に再現テストを追加する
2. `cargo test --all-targets <テスト名>` で実行する
3. 結果で分類する
   - **再現した**（テストが期待どおり失敗した）→ 確定バグ
   - **再現できないが、コード上の根拠が具体的**（到達経路を行番号付きで示せる）→ 要トリアージ
   - **それ以外** → 報告しない

テストを書いたファイルは commit しない（このジョブには push 権限がない）。再現テストのコードは Issue 本文に貼る。

## 4. 重複チェック

起票前に `gh issue list --state all --search "<キーワード>"` で既存 Issue を検索し、同じ問題が既にあれば起票しない。

## 5. 起票

**1 回の実行で最大 3 件**。確度の高い順に選ぶ。該当なしなら何も起票しない（それは正常な結果である）。

ラベル:

- 確定バグ: `bug`, `bug-hunt`, `auto-ok`
- 要トリアージ: `bug`, `bug-hunt`, `needs-triage`

タイトルは日本語で「<モジュール>: <症状>」の形（例: `engine/expand: 末尾がバックスラッシュの入力で panic する`）。

本文テンプレート:

~~~~markdown
## 症状
<何が起きるか。ユーザー視点で 1〜3 行>

## 再現手順
<jarvish 上での入力例、または再現テストの実行方法>

## 原因
<該当箇所を `path/to/file.rs:行番号` 形式で示し、なぜ壊れるかを説明>

## 再現テスト
```rust
<追加したテストコード。再現しなかった場合は「未再現」と書き、その理由>
```

## 修正方針（案）
<1〜3 行。auto-improve がこれを参考に実装する>

---
Found by bug-hunt (area <TARGET_AREA>) — <RUN_URL>
~~~~

## 6. 最終報告

作業の最後に、読んだファイル・検討した候補・起票した Issue 番号（または起票なしの理由）を簡潔にまとめて出力する。
