# CLAUDE.md

応答は焦点を絞り、手短かつ簡潔に。免責事項や注意書きは短くし、
応答の大部分を本題の回答に使うこと。何かの説明を求められたときは、
詳細な説明が明示的に要求されない限り、高レベルの要約を返すこと。

## Project Overview

**jarvish** — Next Generation AI Integrated Shell written in Rust, inspired by J.A.R.V.I.S. from Iron Man.
A standalone interactive shell (not a wrapper around bash/zsh) that natively integrates AI into the terminal workflow.

## Development Commands

```bash
make check          # fmt (auto-fix) + check + clippy + test — run before every commit
make install-hooks  # Install pre-push git hook (mirrors CI)
cargo build --release
```

CI mirrors `make check`: `cargo fmt --check`, `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets`.

## Git Flow

`feature/*` → `develop` → `main` (PRs target `develop`, not `main`)

- After a PR is merged into `main`, merge `main` back into `develop` and push.
- Parallel Claude sessions must each use their own `git worktree` — never switch branches in a shared working tree.
- At session start, check whether another Claude session is already working in this same path (e.g. `ListAgents`). If one is, do not work in this directory: create a `git worktree` (e.g. `EnterWorktree`) and work there.

### Release

- Do release work on `main` (Release commit + tag on `main`), then merge `main` into `develop`.
- Push `main` and wait for its CI to pass **before** pushing the tag.
- Tag push triggers `.github/workflows/release.yml`, which creates a draft GitHub Release with binaries. Never run `gh release create`; publish with `gh release edit <tag> --notes-file docs/release/<tag>.md --draft=false --latest`.
- `cargo publish` and the Homebrew formula (`~/lab/homebrew-tap`) are manual steps — confirm with the user first.

### CI pitfalls

- CI runs on Linux with a newer stable Rust than local macOS: `#[cfg(target_os = "macos")]`-only usage leaves items dead on Linux (`-D warnings` fails), and newer clippy lints may fire. Linux cross-check is not possible locally (openssl), so check CI on `main` before tagging.

## Architecture

Four core components — keep them well-separated:

| Component | Module | Role |
| --- | --- | --- |
| Line Editor | `src/cli/` | reedline REPL, prompt, syntax highlighting, autocomplete |
| Execution Engine | `src/engine/` | builtins, external commands via PTY, I/O capture (tee), AI dispatch |
| Black Box | `src/storage/` | SQLite (`history.db`) + SHA-256/zstd blob store (`~/.local/share/jarvish/`) |
| AI Brain | `src/ai/` + `src/shell/` | OpenAI API, NL classifier, autonomous agent loop with tool calls |

### Source Layout

```
src/
├── main.rs           # Entry point (clap args, session_id, logging init)
├── logging.rs        # tracing setup, debug log dir: ./var/logs
├── ai/               # client/, tools/, prompts.rs, stream.rs, types.rs
├── engine/           # builtins/, classifier/, dispatch/, exec/, parser/
│                     # pty.rs, redirect.rs, terminal.rs, expand.rs, io.rs
├── shell/            # mod.rs (Shell struct), ai_router.rs, input.rs,
│                     # editor.rs, investigate.rs
├── storage/          # history.rs, blob.rs, context.rs, record.rs, sanitizer.rs
├── config/           # mod.rs, defaults.rs
└── cli/              # prompt/, completer/, highlighter/, banner.rs, jarvis.rs
```

## Key Design Decisions

- **Builtins must run in-process**: `cd`, `exit`, `export`, `alias` etc. use `std::env::set_current_dir` — never spawn a subprocess for these.
- **I/O Capture (tee)**: External command stdout/stderr is simultaneously forwarded to the terminal AND captured into memory buffers, then persisted to the Black Box after execution.
- **PTY for interactive programs**: `vim`, `top`, etc. run via PTY (`src/engine/pty.rs`) so they work natively.
- **Secret masking**: `src/storage/sanitizer.rs` strips API keys/tokens before persisting to the Black Box.
- **Async Git prompt**: Git status scanning uses Stale-While-Revalidate (background thread) — zero UI jitter.
- **Session isolation**: Each shell process gets a random `session_id: i64` and `session_key: 6-char hex` used for history DB grouping and log file prefixing.
- **carapace via zsh on macOS**: carapace walks parent processes looking for a known shell and loops forever on macOS when none exists (jarvish as login shell). `src/cli/completer/carapace/launch.rs` spawns it via `/bin/zsh -fc` — do not remove.
- **Debugging completion**: unit tests run with `external = "none"`; the user's real aliases / carapace / zsh bridge only show up in the real shell. Reproduce by driving `./target/debug/jarvish` in tmux (`send-keys` + `Tab` + `capture-pane`).

## Configuration

User config: `~/.config/jarvish/config.toml` (auto-generated on first launch).
Sections: `[ai]`, `[alias]`, `[export]`, `[prompt]`, `[completion]`, `[startup]`.

Startup script: `~/.config/jarvish/rc.jsh` (commented template auto-generated on first interactive launch; runs before `[startup].commands`).

Debug mode: `jarvish --debug` writes logs to `./var/logs/`.

## CLI Flags

- `jarvish --debug` — enable tracing logs to `./var/logs/`
- `jarvish -c "<command>"` — run a single command and exit
- `jarvish -v` / `--version` — print version
- `jarvish --rcfile <path>` — load `<path>` instead of the default `~/.config/jarvish/rc.jsh`
- `jarvish --no-rc` — skip loading the rc.jsh startup script entirely

## Rules

### Critical

- Always read `docs/OVERVIEW.md` at the start of each session to understand the project overview.
- Never run `cargo build`, `cargo test`, or `cargo check` in a sandboxed environment.
- When changing a config value, always reflect the change in: source code comments, `README.md`, `docs/README_JA.md`, and the output of the `source` builtin command.

### Coding Conventions

- Each file (module) must have a single, clear responsibility (a data structure with its behavior, or a specific algorithm).
- Large files (e.g. `mod.rs`, `client.rs`, `exec.rs`) must be reorganized into directories with submodules, grouped by feature.

### Development Cycle (実装 → 完了の必須フロー)

新機能の実装・バグ修正は以下の順序で進めること。ステップを飛ばしてはならない。

1. **実装**: コードを実装し、ユニットテスト・インテグレーションテストを同時に追加する
2. **品質検証**: レビュアーによる実装の品質検証（コード品質、設計適合性）
3. **テストコード追加**: 検証で不足が指摘されたテストを追加する
4. **テストチェック**: `make check`（fmt + clippy + test）を全パスさせる
5. **テストカバレッジ調査**: 追加したテストのカバレッジを調査し、未テストの重要ロジックパスがないか確認する。不足があればステップ3に戻る
6. **完了**: コミット → develop マージ → タグ → push

- テストカバレッジ調査で不足が見つかった場合、テスト追加 → 再調査のサイクルを回すこと
- `make check` が通らない限り、マージに進んではならない

### Miscellaneous

- Markdown filenames under the `docs/` folder must always be ALL UPPERCASE (e.g. `OVERVIEW.md`, `CHANGELOG.md`).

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
