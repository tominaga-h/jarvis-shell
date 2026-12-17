# Development

jarvish の開発サイクル・コーディング規約・デバッグ方法（開発者向け）。

## Development Cycle

新機能の実装・バグ修正は以下の順序で進める。ステップを飛ばしてはならない。

1. **実装**: コードを実装し、ユニットテスト・インテグレーションテストを同時に追加する。
2. **品質検証**: レビュアーによる品質検証（コード品質、設計適合性）。
3. **テスト追加**: 検証で不足が指摘されたテストを追加する。
4. **テストチェック**: `make check`（fmt + check + clippy + test）を全パスさせる。
5. **カバレッジ調査**: 未テストの重要ロジックパスがないか確認する。不足があればステップ3に戻る。
6. **完了**: `feature/*` でコミット → `develop` へ PR / マージ → push。タグは打たない（リリースは [RELEASE.md](RELEASE.md)）。

`make check` が通らない限り、マージに進んではならない。

## Coding Conventions

- 1ファイル（モジュール）1責務（データ構造とその振る舞い、または特定のアルゴリズム）。
- 大きいファイル（`mod.rs`、`client.rs`、`exec.rs` など）は、機能ごとにサブモジュールを持つディレクトリへ再編する。
- 設定値を変えたときは、ソースコードのコメント・`README.md`・`docs/ja/README.md`・`source` ビルトインの出力をすべて更新する。

## CLI Flags

- `jarvish --debug`: tracing ログを `./var/logs/` に出力する
- `jarvish -c "<command>"`: コマンドを1つ実行して終了する
- `jarvish -v` / `--version`: バージョンを表示する
- `jarvish --rcfile <path>`: `~/.config/jarvish/rc.jsh` の代わりに `<path>` を読み込む
- `jarvish --no-rc`: rc.jsh を読み込まない
- `jarvish -l` / `--login`: ログインシェルとして起動し、`/etc/paths`・`/etc/paths.d` を PATH に反映する（argv0 が `-` 始まりでも同様）

## Configuration

- ユーザー設定: `~/.config/jarvish/config.toml`（初回起動時に自動生成）。セクションは `[ai]`、`[alias]`、`[export]`、`[prompt]`、`[completion]`、`[startup]`、`[cleanup]`。
- 起動スクリプト: `~/.config/jarvish/rc.jsh`（初回の対話起動時にコメント付きテンプレートを生成。`[startup].commands` より先に実行される）。

## Debugging Completion

ユニットテストは `external = "none"` で動くため、ユーザーの実際の alias・carapace・zsh ブリッジは本物のシェルでしか再現しない。
`./target/debug/jarvish` を tmux で動かして確認する（`send-keys` → `Tab` → `capture-pane`）。
