# 起動スクリプト（rc.jsh）

`rc.jsh` の仕組みと、`source` による設定再読み込み・スクリプト実行について説明します。

> [Jarvish](README.md) ドキュメントの一部です。

## 🏁 起動スクリプト（`rc.jsh`）

`~/.config/jarvish/rc.jsh` は、Jarvish が**対話的に**起動するたびに一度だけ実行されるプレーンテキストの起動スクリプトです — `config.toml` の `[startup].commands` セクションより前、かつ最初のプロンプトが表示される前に実行されます。これはまさに上記の「セッション限り」問題を解決するために存在します: `alias`/`export`/`complete` の呼び出し（や他の任意のビルトイン）を `rc.jsh` に書いておけば、シェルエイリアスやコピペを使わずに再起動のたびに自動で反映されます。

- **配置場所**: `~/.config/jarvish/rc.jsh`（`config.toml` の配置場所の慣習を踏襲）。このファイルが存在しない場合、初回の対話起動時にコメントのみのテンプレートが自動生成されます — 以降は一切上書きされないため、編集内容は安全です。（下記の明示的な `--rcfile` パスは自動生成されません。）
- **CLI オプション**:
  - `--rcfile <PATH>` — デフォルトの `~/.config/jarvish/rc.jsh` の代わりに `<PATH>` を読み込みます。存在しなくても自動生成はされません — 指定パスが見つからない場合は `jarvish: rcfile not found: <PATH>` を stderr に出し、rc スクリプトなしで起動を継続します。デフォルトパスと異なり、明示的な `--rcfile` は `-c` モードでも読み込まれます — `-c` のコマンドを実行する前にロード（実行や `exit` も可能）されます。単体の `-c`（`--rcfile` なし）は rc.jsh に一切触れません。
  - `--no-rc` — rc スクリプトの読み込みを完全にスキップします（デフォルトパスのテンプレート自動生成も含みます）。
  - `--rcfile` と `--no-rc` は同時指定できません（競合エラーになります）。
- **フォーマット**: 1行につき1コマンド。空行はスキップされます。行の先頭の非空白文字が `#` である行は行全体がコメントとしてスキップされます — 行の途中（クォート文字列の中など）に現れる `#` はコメントの開始とは**みなされません**。行継続構文は存在しないため、各コマンドは1行に収めてください。
- **分類器バイパスの保証**: すべての行は、プロンプトで直接入力した場合と同じビルトインディスパッチ経路で実行されます（先頭のエイリアス展開の後、`alias`、`export`、`complete`、`cd`、`source`、通常のコマンドはすべて対話時と全く同じように動作します）— しかし AI の自然言語分類器は**一切経由しません**。AI アシスタントへの質問や依頼のように見える行であっても特別扱いはされず、単なるコマンドとして実行され、コマンドとして存在しなければ「not found」で失敗します。`rc.jsh` は決定的なセットアップのためのものであり、会話のためのものではありません。すべての行でエイリアス展開が行われるため、スクリプトの早い行で定義した `alias` は同じスクリプトの後の行（や、そのスクリプトが `source` する別のスクリプト、その逆方向）からも使えます。
- **実行順序**: `rc.jsh` → `[startup].commands`（`config.toml`）→ 最初のプロンプト。
- **エラー処理**: 失敗した行は、そのコマンド自身のエラーに加えて `jarvish: rc.jsh:<行番号>: command exited with status <code>` というサマリー行を出力し、次の行の実行を継続します。1行の失敗によって `rc.jsh` の実行が途中で中断されることはありません。`exit <code>`（や `restart`）行は意図的なアクションであり失敗したコマンドではないため、`<code>` が非ゼロであってもこのサマリー行は出力されません。
- **スクリプトからの終了**: `exit` 行（または `bye`/`さようなら` のような別れの挨拶）は、対話プロンプトと同様にスクリプトの実行を止めて即座に Jarvish を終了させます。`restart` 行も `-c` を含むすべてのモードで同様に動作します: 「Restarting jarvish...」と出力して単に終了するのではなく、実際に Jarvish は自分自身を再 exec します。
- **history には記録されない**: `rc.jsh` や `source` 経由で実行された行は、対話時や `-c` の行がすべて記録されるのとは異なり、Black Box（`history` ビルトイン / `history.db`）には一切記録されません。これは見落としではなく意図的な仕様です — スクリプトの行は「設定の再生」であり、ユーザーが対話的に打ったコマンドではありません。もし記録すれば、Jarvish を起動するたびに同じ `alias`/`export`/`complete` の呼び出しで `history` がスパムされてしまいます（bash の `source`/`.` が history に追加されないのと同じ方針です）。

例:

```sh
# ~/.config/jarvish/rc.jsh

# エイリアスを永続化する
alias gs="git status"
alias ll="eza --icons -la"

# 社内ツール向けの補完を登録する（COMPLETION.md「カスタム補完」参照）
complete -c mycmd -s v -l verbose -d 'Verbose output'
complete -c mycmd -a 'start stop restart' -d 'Subcommand'
```

## `eval` と `hook`: activate 系ツール（mise、direnv、brew など）

`brew shellenv`、`pyenv init`、`mise`、`direnv` などはシェルスクリプトを出力し、シェルに評価させる前提で作られています。Jarvish はそのスクリプトを自分では解釈せず、bash に実行させて結果を取り込みます。

- **`eval <script...>`** — 引数を空白で連結し、`bash --noprofile --norc` で実行します。実行後、**環境変数**と **alias** の差分を Jarvish に反映します（`PWD`、`OLDPWD`、`SHLVL`、`_`、`SHELLOPTS`、`PPID`、`BASH*` は無視します）。スクリプト自身の出力はそのまま表示されます。終了コードは bash のものを返し、失敗してもそれまでの変更は反映されます。bash が見つからない場合はエラーを表示して 127 を返します。
  - **制限**: シェル関数、`cd`、シェルオプション、キーバインドは取り込みません。これらに頼るツール（zoxide、atuin、starship init、nvm）には対応していません。`mise activate` も関数とフックを定義するだけなので、代わりに下記の `hook add precmd` を使ってください。
- **`hook add <precmd|chpwd> <command>`** — Jarvish のコマンド行を登録します。`precmd` は毎回プロンプトを表示する直前に実行されます（`rc.jsh` と `[startup].commands` の後の最初のプロンプトから）。`chpwd` は `cd`/`cdj`/`pushd`/`popd` で実際にディレクトリが変わった後に実行されます。フックは登録順に実行され、AI 分類器を通らず、履歴にも記録されず、プロンプトに表示される終了コードも変えません。失敗したフックは警告を1行表示し、残りのフックは実行を続けます。同じフックを二重に登録しても無視されるため、`rc.jsh` を `source` し直しても安全です。
  - `hook list`、`hook remove <event> <command>`、`hook clear [event]`

```sh
# ~/.config/jarvish/rc.jsh

# 起動時に一度だけ設定する
eval "$(brew shellenv)"
eval "$(pyenv init - bash)"

# プロンプトごとに評価し直す（ディレクトリごとに切り替わる）
hook add precmd 'eval "$(mise hook-env -s bash)"'
hook add precmd 'eval "$(direnv export bash)"'
```

## `source`: 設定の再読み込み、またはスクリプトの実行

`source <path>` はファイルの拡張子で挙動が分岐します:

- **`.toml`**（大文字小文字を区別しない） — `config.toml` を再読み込みし、`[ai]`/`[alias]`/`[export]`/`[prompt]`/`[completion]` をその場で反映します。従来と完全に同一の挙動です: `source ~/.config/jarvish/config.toml` は今までどおり `Loaded ...` サマリーを出力します（上記「設定ファイル」の Tip 参照）。
- **それ以外の拡張子、または拡張子なし** — ファイルを rc スクリプトとして実行します。実行器は `rc.jsh` 本体と全く同じものを使います: 分類器バイパス、`#` コメント/空行の扱い、行番号付きの `jarvish: <file>:<lineno>: ...` エラー、continue-on-error、`exit`/goodbye の伝播、すべて同一の意味論です。大きな `rc.jsh` を複数ファイルに分割して `source` したり、プロンプトからその場限りのスクリプト（`source ./setup.jsh`）を読み込んだりできます。
- **ネスト**: source したスクリプトの中からさらに `source` することもできますが、最大深さは 8 です。これを超える（自分自身を source するケースを含む）と、ハングせずに `jarvish: <file>: source nesting too deep` で停止します。このネスト深さガードは `source` によるネストの**深さ**のみを制限するものであり、1つの深さレベルでスクリプト（やその `source` ツリー全体）が行える作業の**総量**は制限しません。同じ深さレベルで大量の `source` 呼び出しを行うスクリプトや、1行で何千ものコマンドを実行するスクリプトはこのガードでは止まりません — 幅広くファンアウトする、あるいは高コストなスクリプトを節度あるものに保つのはユーザー自身の責任です。
- **終了コード**: スクリプトとしての `source` は、全行成功なら 0、いずれかの行が失敗していれば 1 を返します。スクリプト自体に `exit`/goodbye 行が含まれていた場合はシェルそのものを終了します。
- **ファイルが存在しない場合**: 実際のメッセージ文言は分岐（通るコードパス）によって異なりますが（`.toml` 側は `source ~/.config/jarvish/config.toml` が従来から使っている設定ローダーにそのまま委譲するため、OS の I/O エラーがそのまま出ます）、どちらも終了コード 1 を返す点は共通です: 存在しない**スクリプト**パス（`.toml` 以外の拡張子、または拡張子なし）は `jarvish: source: no such file: <path>` を報告します。存在しない **`.toml`** パスは `jarvish: source: failed to read <path>: <os error>`（例: `No such file or directory (os error 2)`）を報告します。
- **`*.toml` という名前のディレクトリ**: 拡張子だけ見ると設定ファイルのように見えても、実体がディレクトリであるパスを source すると `jarvish: source: <path> is a directory` を報告し終了コード 1 を返します — 設定再読み込みの処理には一切到達しません。
