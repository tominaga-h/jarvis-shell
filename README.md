<div align="center">

<img src="images/logo.png" alt="Jarvish" width="160" />

# Jarvish

**A shell that remembers everything — and answers in plain language.**

<p>
  <a href="https://crates.io/crates/jarvish"><img src="https://img.shields.io/crates/v/jarvish?logo=rust&color=orange" alt="crates.io" /></a>
  <a href="https://crates.io/crates/jarvish"><img src="https://img.shields.io/crates/d/jarvish?color=blue" alt="downloads" /></a>
  <a href="https://github.com/tominaga-h/jarvis-shell/actions"><img src="https://img.shields.io/github/actions/workflow/status/tominaga-h/jarvis-shell/ci.yml?label=CI" alt="CI" /></a>
  <a href="https://github.com/tominaga-h/jarvis-shell/releases"><img src="https://img.shields.io/github/v/release/tominaga-h/jarvis-shell?color=success" alt="release" /></a>
  <a href="#-license"><img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-lightgrey" alt="license" /></a>
  <a href="https://github.com/tominaga-h/jarvis-shell/stargazers"><img src="https://img.shields.io/github/stars/tominaga-h/jarvis-shell?style=social" alt="stars" /></a>
</p>

<p>
  <a href="#-try-it-in-30-seconds"><b>Install</b></a> ·
  <a href="#-what-makes-it-different"><b>Features</b></a> ·
  <a href="#-comparison"><b>Comparison</b></a> ·
  <a href="#%EF%B8%8F-configuration"><b>Docs</b></a> ·
  <a href="docs/README_JA.md"><b>日本語</b></a>
</p>

<img src="images/demo.gif" alt="Jarvish demo" width="800" />

</div>

<br />

> I was tired of copy-pasting build errors into a browser.
> I wanted J.A.R.V.I.S. — inside my terminal. So I built a shell around it.

**Jarvish** is a standalone interactive shell written in Rust. Not a wrapper around bash or zsh, not a chat sidebar.
Commands and natural language share the same prompt, and everything your terminal prints is remembered.

```bash
$ docker ps | ai "output container IDs and image names as JSON"
$ cargo build            # fails → Jarvish reads stderr and explains the fix before you ask
$ what did that linker error yesterday say?
```

<br />

## 🚀 Try it in 30 seconds

```bash
brew install tominaga-h/tap/jarvish      # macOS
cargo install jarvish                    # any platform with a Rust toolchain
```

```bash
export OPENAI_API_KEY="sk-..."           # or ANTHROPIC_API_KEY / OPENCODE_API_KEY
jarvish
```

That's it. Your existing zsh completions keep working ([how](docs/COMPLETION.md)), and [Starship](https://starship.rs/) prompts are supported out of the box.

<br />

## ✨ What makes it different

### 1. The pipe ends in an AI

`| ai` is a first-class operator. Command output becomes the AI's input — no copy, no paste, no context switch.
`> ai` sends the output into the conversation instead, so you can keep asking follow-up questions about it.

```bash
ls -la | ai "which file is the heaviest?"
git log --oneline -20 > ai "summarize the intent of these commits"
kubectl get pods | ai "which pods are not Running, and why might that be?"
```

### 2. Errors get investigated before you ask

When a command fails, Jarvish already has its `stdout` and `stderr`. It reads them, finds the cause, and proposes a fix.
For repairs it can do itself — edit a file, re-run a command — it acts as an agent with tool calls. You stay in control.

### 3. The Black Box: total recall

Every command, its directory, exit code, and **full output** is stored locally in content-addressable, zstd-compressed storage with a SQLite index.
Restart the shell, come back next week, and ask about last Tuesday's error. API keys and tokens are masked before anything is written.

### 4. Type what you mean

Plain language at the prompt is translated into the right command and executed.

```bash
$ show me which process is listening on port 3000
→ lsof -i :3000 -P
```

### 5. A real shell, and a fast one

- Fish-style syntax highlighting and history autosuggestions
- Async Git prompt (Stale-While-Revalidate) — zero jitter even in huge repos
- Full PTY: `vim`, `top`, `ssh` work natively; `Ctrl+C` interrupts only the child process
- Glob and brace expansion (`cp *.{txt,md} backup/`), aliases, `export`, `rc.jsh` startup script
- Tab completion for hundreds of CLIs via [carapace](https://github.com/carapace-sh/carapace) or your existing zsh completion functions
- `cdj` fuzzy directory jumping over your real `cd` history
- `update` builtin: self-updates from GitHub Releases and restarts in place

<br />

## 🆚 Comparison

| | **Jarvish** | Warp | shell-gpt / aichat | atuin | nushell |
| :-- | :--: | :--: | :--: | :--: | :--: |
| AI inside the pipeline (`\| ai`) | ✅ | ❌ | △ manual | ❌ | ❌ |
| Full `stdout` / `stderr` persisted | ✅ | △ | ❌ | commands only | ❌ |
| Auto-investigates failed commands | ✅ | △ | ❌ | ❌ | ❌ |
| Reuses your zsh completions | ✅ | ✅ | ✅ | ✅ | ❌ |
| Works in any terminal emulator | ✅ | ❌ | ✅ | ✅ | ✅ |
| Fully local storage, open source | ✅ | ❌ | ✅ | ✅ | ✅ |
| Written in Rust | ✅ | ✅ | ❌ | ✅ | ✅ |

Jarvish is not trying to replace `atuin` or your terminal emulator. It replaces the *shell* — the thing between your keystrokes and your processes — and gives it memory and a brain.

<br />

## ⚙️ Configuration

Everything lives in `~/.config/jarvish/config.toml`, generated on first launch.

```toml
[ai]
provider = "openai"             # openai | anthropic | opencode-zen | opencode-go
model    = "gpt-4o"

[alias]
g = "git"

[prompt]
starship = true
```

| Topic | Doc |
| :-- | :-- |
| All `config.toml` options, AI providers, Starship | [docs/CONFIGURATION.md](docs/CONFIGURATION.md) |
| Completion: carapace, zsh bridge, `complete` builtin | [docs/COMPLETION.md](docs/COMPLETION.md) |
| Startup script `rc.jsh` and `source` | [docs/RC.md](docs/RC.md) |
| Self-update (`update`, `update --check`, `--local`) | [docs/UPDATING.md](docs/UPDATING.md) |
| Architecture | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| Changelog | [docs/CHANGELOG.md](docs/CHANGELOG.md) |

<br />

## 🏗️ How it works

```mermaid
graph LR
    U(["You"]) --> E["Line Editor<br/>(reedline)"]
    E --> X["Execution Engine<br/>builtins · PTY · I/O tee"]
    X --> B[("Black Box<br/>SQLite + zstd blobs")]
    X --> A["AI Brain<br/>classifier · agent loop · tools"]
    A --> B
```

Four components, kept deliberately separate: the **Line Editor**, the **Execution Engine** (which tees every byte to both the terminal and memory), the **Black Box** (local, content-addressable storage), and the **AI Brain** (intent classifier plus tool-calling agent). Details in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

<br />

## 🗺️ Roadmap

- [ ] Local models via Ollama / OpenAI-compatible endpoints
- [ ] `recall` — full-text search over the Black Box
- [ ] `fix` — one-key repair of the last failed command
- [ ] Project context from `AGENTS.md` / `CLAUDE.md`
- [ ] Linux packages (`.deb`, AUR, nix)

Have an idea? [Open an issue](https://github.com/tominaga-h/jarvis-shell/issues).

<br />

## 👩‍💻 Development

```bash
make check          # fmt + check + clippy + test (same as CI)
make install-hooks  # pre-push hook that runs the above
```

Branches flow `feature/*` → `develop` → `main`. See [CONTRIBUTING.md](CONTRIBUTING.md).

<br />

## 📄 License

MIT or Apache-2.0, at your option.

<br />

<div align="center">

If Jarvish saved you a trip to the browser, consider giving it a ⭐ — it helps others find it.

<a href="https://star-history.com/#tominaga-h/jarvis-shell&Date"><img src="https://api.star-history.com/svg?repos=tominaga-h/jarvis-shell&type=Date" alt="Star History" width="600" /></a>

</div>
