<div align="center">

<img src="../images/logo.png" alt="Jarvish" width="160" />

# Jarvish

**すべてを記憶し、自然言語で答えるシェル。**

<p>
  <a href="https://crates.io/crates/jarvish"><img src="https://img.shields.io/crates/v/jarvish?logo=rust&color=orange" alt="crates.io" /></a>
  <a href="https://github.com/tominaga-h/jarvis-shell/actions"><img src="https://img.shields.io/github/actions/workflow/status/tominaga-h/jarvis-shell/ci.yml?label=CI" alt="CI" /></a>
  <a href="#ライセンス"><img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-lightgrey" alt="license" /></a>
</p>

<p>
  <a href="#30-秒で試す"><b>インストール</b></a> ·
  <a href="#何が違うのか"><b>機能</b></a> ·
  <a href="#比較"><b>比較</b></a> ·
  <a href="#設定"><b>ドキュメント</b></a> ·
  <a href="../README.md"><b>English</b></a>
</p>

<img src="../images/demo.gif" alt="Jarvish demo" width="800" />

</div>

> アイアンマンの J.A.R.V.I.S. のような相棒が欲しい。ただし、ターミナルの中で。

**Jarvish** は Rust 製の対話型シェルです。bash や zsh を包むのではなくコマンドを自分で実行するため、出力を 1 バイト残らず見ていて、それをもとに動けます。
コマンドと自然言語を同じプロンプトにそのまま打て、ターミナルに流れたものはすべて残ります。

```bash
$ docker ps | ai "コンテナ ID とイメージ名を JSON で出して"
$ cargo build            # 失敗すると、聞く前に Jarvish が stderr を読んで原因と修正案を出す
$ 昨日のリンカエラー、何て言ってたっけ？
```

## 30 秒で試す

```bash
brew install tominaga-h/tap/jarvish      # macOS
cargo install jarvish                    # Rust ツールチェーンがあればどこでも
```

```bash
export OPENAI_API_KEY="sk-..."           # または ANTHROPIC_API_KEY / OPENCODE_API_KEY
jarvish
```

既存の zsh 補完はそのまま使え（[方法](COMPLETION_JA.md)）、[Starship](https://starship.rs/) プロンプトにも標準対応しています。

## 何が違うのか

### 1. パイプの先が AI

`| ai` はシェルの演算子です。左側のコマンドの出力が指示文と一緒にモデルへ渡り、結果が他のフィルタと同じように出力されます。
`> ai` は出力を会話コンテキストに送るので、続けて質問を重ねられます。

```bash
ls -la | ai "一番重いファイルはどれ？"
git log --oneline -20 > ai "このコミット群の意図を要約して"
kubectl get pods | ai "Running じゃない Pod と、考えられる原因は？"
```

### 2. 聞く前にエラーを調査する

コマンドが非ゼロで終了したとき、Jarvish はすでにその `stdout` と `stderr` を持っています。それを読み、原因を特定し、修正案を提示します。
ファイル編集やコマンド再実行など自分でできる修復は、ツール呼び出しを使うエージェントとして実行します。主導権はあなたにあります。

### 3. Black Box：完全記憶

すべてのコマンド、実行ディレクトリ、終了コード、出力の全文が、コンテンツアドレッサブルな zstd 圧縮ストレージと SQLite インデックスにローカル保存されます。
シェルを再起動しても、翌週になっても、「先週火曜のあのエラー」について聞けます。API キーやトークンは保存前にマスクされます。

### 4. やりたいことをそのまま打つ

プロンプトに自然言語を打てば、適切なコマンドに翻訳して実行します。

```bash
$ ポート 3000 を使っているプロセスを見せて
→ lsof -i :3000 -P
```

### 5. シェルとしての基本

- Fish 風のシンタックスハイライトと履歴オートサジェスト
- 非同期 Git プロンプト（Stale-While-Revalidate）。巨大リポジトリでもプロンプトが止まらない
- フル PTY 対応。`vim`、`top`、`ssh` がそのまま動き、`Ctrl+C` は子プロセスだけを止める
- グロブ・ブレース展開（`cp *.{txt,md} backup/`）、alias、`export`、起動スクリプト `rc.jsh`
- [carapace](https://github.com/carapace-sh/carapace) または既存の zsh 補完関数による数百 CLI の Tab 補完
- 実際の `cd` 履歴からファジー検索でジャンプする `cdj`
- `update` ビルトインで GitHub Releases から自己更新し、その場で再起動

## 比較

| | Jarvish | Warp | shell-gpt / aichat | atuin | nushell |
| :-- | :--: | :--: | :--: | :--: | :--: |
| パイプラインの中に AI（`\| ai`） | あり | なし | 手動 | なし | なし |
| `stdout` / `stderr` の全文を永続化 | あり | 一部 | なし | コマンドのみ | なし |
| 失敗コマンドを自動調査 | あり | 一部 | なし | なし | なし |
| 既存の zsh 補完を再利用 | あり | あり | あり | あり | なし |
| どのターミナルエミュレータでも動く | あり | なし | あり | あり | あり |
| 完全ローカル保存・オープンソース | あり | なし | あり | あり | あり |
| Rust 製 | あり | あり | なし | あり | あり |

Jarvish は `atuin` やターミナルエミュレータの代替ではありません。置き換えるのはシェルで、そのシェルに記憶と、相談できるモデルを持たせます。

## 設定

設定はすべて `~/.config/jarvish/config.toml` にあり、初回起動時に自動生成されます。

```toml
[ai]
provider = "openai"             # openai | anthropic | opencode-zen | opencode-go
model    = "gpt-4o"

[alias]
g = "git"

[prompt]
starship = true
```

| トピック | ドキュメント |
| :-- | :-- |
| `config.toml` の全項目、AI プロバイダ、Starship | [CONFIGURATION_JA.md](CONFIGURATION_JA.md) |
| 補完：carapace、zsh ブリッジ、`complete` ビルトイン | [COMPLETION_JA.md](COMPLETION_JA.md) |
| 起動スクリプト `rc.jsh` と `source` | [RC_JA.md](RC_JA.md) |
| 自己更新（`update`、`update --check`、`--local`） | [UPDATING_JA.md](UPDATING_JA.md) |
| アーキテクチャ | [ARCHITECTURE_JA.md](ARCHITECTURE_JA.md) |
| 変更履歴 | [CHANGELOG.md](CHANGELOG.md) |

## 仕組み

```mermaid
graph LR
    U(["You"]) --> E["Line Editor<br/>(reedline)"]
    E --> X["Execution Engine<br/>builtins · PTY · I/O tee"]
    X --> B[("Black Box<br/>SQLite + zstd blobs")]
    X --> A["AI Brain<br/>classifier · agent loop · tools"]
    A --> B
```

分離された 4 つのコンポーネントで構成されています。Line Editor、Execution Engine（すべてのバイトをターミナルとメモリの両方に tee する）、Black Box（ローカルのコンテンツアドレッサブルストレージ）、AI Brain（意図分類器とツール呼び出しエージェント）。詳細は [ARCHITECTURE_JA.md](ARCHITECTURE_JA.md) を参照してください。

## ロードマップ

- [ ] Ollama / OpenAI 互換エンドポイント経由のローカルモデル対応
- [ ] `recall`：Black Box の全文検索
- [ ] `fix`：直前の失敗コマンドをワンキーで修復
- [ ] `AGENTS.md` / `CLAUDE.md` からのプロジェクトコンテキスト読み込み
- [ ] Linux パッケージ（`.deb`、AUR、nix）

アイデアがあれば [Issue を開いてください](https://github.com/tominaga-h/jarvis-shell/issues)。

## 開発

```bash
make check          # fmt + check + clippy + test（CI と同じ）
make install-hooks  # 上記を実行する pre-push フック
```

ブランチは `feature/*` → `develop` → `main` の流れです。[CONTRIBUTING.md](../CONTRIBUTING.md) を参照してください。

## ライセンス

MIT または Apache-2.0 のいずれかを選択できます。
