# 設定

API キーの設定、`config.toml`、Starship プロンプト連携について説明します。

> [Jarvish](README.md) ドキュメントの一部です。

## ⚙️ セットアップと設定

選択したプロバイダの API キーを環境変数に設定してください：

```bash
export OPENAI_API_KEY="sk-..."
# Anthropic の場合: export ANTHROPIC_API_KEY="sk-ant-..."
# OpenCode Zen/Go の場合: export OPENCODE_API_KEY="..."
```

> ※ `~/.config/jarvish/config.toml` の `[export]` セクションに記述することで自動設定も可能です。

### 設定ファイル (`config.toml`)

初回起動時に `~/.config/jarvish/config.toml` にデフォルト設定が自動生成されます。

```toml
[ai]
provider = "openai"           # "openai" / "anthropic" / "opencode-zen" / "opencode-go"
model = "gpt-4o"              # 使用する AI モデル
max_tokens = 8192              # Anthropic の省略時は 16384
base_url = "https://..."      # API エンドポイントの任意上書き
api_key_env = "MY_API_KEY"    # API キー環境変数名の任意上書き
max_rounds = 10               # エージェントの自律ループ最大回数
markdown_rendering = true     # AIの回答をMarkdownで綺麗に表示
ai_pipe_max_chars = 50000     # AIパイプへの入力文字数上限（超過時は安全にFail-fast）
ai_redirect_max_chars = 50000 # AIリダイレクトへの入力文字数上限（超過時は安全にFail-fast）
temperature = 0.5             # 回答のランダム性
ignore_auto_investigation_cmds = ["git log", "git diff"]  # 自動調査をスキップするコマンド

[alias]
g = "git"                     # コマンドエイリアス（ビルトインでも管理可）
ll = "eza --icons -la"

[export]
PATH = "/usr/local/bin:$PATH" # 起動時に展開される環境変数
# ⚠️ SHELL = "/usr/local/bin/jarvish" の設定に注意:
# 外部ツール（Cursor, VS Code 等）がサブシェルとして jarvish を使用するようになり、
# ツール呼び出しフックの失敗が AI 自動調査を大量発火させる可能性があります。
# 対話的シェルとしてのみ jarvish を使用する場合は SHELL を bash/zsh のままにしてください。

[prompt]
nerd_font = true              # NerdFont 未インストールの場合は false に設定
starship = false              # true にすると Starship プロンプトを使用（要: starship コマンド + ~/.config/starship.toml）

[completion]
git_branch_commands = ["checkout", "switch", "merge", "rebase", "branch", "diff", "log", "cherry-pick", "reset", "push", "fetch"]
external = "auto"             # "auto" | "carapace" | "zsh" | "none" | ["carapace", "zsh"] — 外部補完の使用方針（文字列 or 配列）
external_timeout_ms = 400     # 外部補完プロセスのタイムアウト（ミリ秒）
external_zsh_daemon = true    # zsh ブリッジを常駐デーモン化するか（下記「zsh 補完ブリッジ」参照）

[startup]
commands = [                      # シェル起動時に順次実行するコマンド（-c オプション実行時はスキップ）
    "echo 'Welcome to jarvish!'",
    "export JAVA_HOME=/usr/lib/jvm/default",
]

[cleanup]
enabled = true                    # 起動時クリーンアップをバックグラウンドで実行（24 時間に 1 回まで）
log_retention_days = 14           # この日数より古いログファイルを削除（0 で削除しない）
blob_success_retention_days = 30  # 成功コマンド（exit 0）の出力 blob をこの日数後に削除（0 で削除しない）
blob_failure_retention_days = 365 # 失敗コマンドの出力 blob をこの日数後に削除（0 で削除しない）
```

クリーンアップはコマンド履歴の行は削除せず、保存された stdout/stderr の blob のみを削除する。複数の行から参照される blob は、参照する全ての行が期限切れになるまで残る。ログの既定レベルは `info`。詳細ログは `JARVISH_LOG=debug` で有効にする。

#### AI プロバイダ設定

| 項目 | 説明 | デフォルト |
| :--- | :--- | :--- |
| `provider` | `openai`、`anthropic`、`opencode-zen`、`opencode-go` | `"openai"` |
| `model` | プロバイダ固有のモデル識別子 | `"gpt-4o"` |
| `max_tokens` | 最大出力トークン数。省略時はプロバイダごとの既定値 | OpenAI/OpenCode: `8192`、Anthropic: `16384` |
| `base_url` | API エンドポイントの任意上書き（プロキシ・テスト用） | プロバイダごとの URL |
| `api_key_env` | API キーを格納する環境変数名の任意上書き | プロバイダごとの環境変数 |

デフォルトでは OpenAI は `OPENAI_API_KEY`、Anthropic は `ANTHROPIC_API_KEY`、OpenCode Zen/Go は `OPENCODE_API_KEY` を使用します。`api_key_env` で変更可能です。`source ~/.config/jarvish/config.toml` は、プロバイダ、モデル、エンドポイント、API キー環境変数の設定が変わった場合に AI クライアントを再構築します。

> **ヒント**: 設定を変更した後は、`source` コマンドで再起動せずに適用できます。
>
> ```bash
> source ~/.config/jarvish/config.toml
> ```

### Starship プロンプト連携

Jarvish は [Starship](https://starship.rs/) をプロンプトのカスタマイズ手段としてネイティブにサポートしています。有効化すると、初期化スクリプトなしで `starship prompt` を直接呼び出します。

**前提条件:**

1. `starship` コマンドが PATH 上にインストールされていること
2. `~/.config/starship.toml`（または `STARSHIP_CONFIG` 環境変数で指定したパス）が存在すること

**設定方法:**

```toml
# ~/.config/jarvish/config.toml
[prompt]
starship = true
```

Jarvish は `starship prompt` に `--status`、`--cmd-duration`、`--terminal-width` を渡すため、`character`、`cmd_duration`、`status` などの Starship モジュールが正しく動作します。

`starship = true` を設定しているが前提条件を満たしていない場合は、警告を表示してビルトインプロンプトにフォールバックします。
