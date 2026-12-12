# Configuration

How to set up API keys, `config.toml`, and Starship prompt integration.

> Part of the [Jarvish](../README.md) documentation.

## ⚙️ Setup and Configuration

Set the API key for your selected provider as an environment variable:

```bash
export OPENAI_API_KEY="sk-..."
# For Anthropic: export ANTHROPIC_API_KEY="sk-ant-..."
# For OpenCode Zen/Go: export OPENCODE_API_KEY="..."
```

> You can also configure this in the `[export]` section of `~/.config/jarvish/config.toml` for automatic setup.

### Configuration File (`config.toml`)

A default config file is automatically generated at `~/.config/jarvish/config.toml` on first launch.

```toml
[ai]
provider = "openai"           # "openai", "anthropic", "opencode-zen", or "opencode-go"
model = "gpt-4o"              # AI model to use
max_tokens = 8192              # Anthropic uses 16384 when omitted
base_url = "https://..."      # Optional provider endpoint override
api_key_env = "MY_API_KEY"    # Optional API key environment variable override
max_rounds = 10               # Max agent loop rounds
markdown_rendering = true     # Render AI responses as Markdown
ai_pipe_max_chars = 50000     # Max characters for AI Pipe input (fail-fast on overflow)
ai_redirect_max_chars = 50000 # Max characters for AI Redirect input (fail-fast on overflow)
temperature = 0.5             # Response randomness
ignore_auto_investigation_cmds = ["git log", "git diff"]  # Skip auto-investigation for these commands

[alias]
g = "git"                     # Command aliases (also manageable via builtins)
ll = "eza --icons -la"

[export]
PATH = "/usr/local/bin:$PATH" # Environment variables expanded on startup
# ⚠️ Caution: Setting SHELL = "/usr/local/bin/jarvish" causes external tools
# (Cursor, VS Code, etc.) to use jarvish as their subshell, which may trigger
# mass AI auto-investigations on tool hook failures.
# Keep SHELL set to bash/zsh if you only use jarvish as an interactive shell.

[prompt]
nerd_font = true              # Set to false if NerdFont is not installed
starship = false              # Set to true to use Starship prompt (requires: starship command + ~/.config/starship.toml)

[completion]
git_branch_commands = ["checkout", "switch", "merge", "rebase", "branch", "diff", "log", "cherry-pick", "reset", "push", "fetch"]
external = "auto"             # "auto" | "carapace" | "zsh" | "none" | ["carapace", "zsh"] — external completion policy (string or array)
external_timeout_ms = 400     # Timeout for the external completion process (milliseconds)
external_zsh_daemon = true    # Keep the zsh bridge warm in a persistent daemon (see "zsh Completion Bridge" below)

[startup]
commands = [                      # Commands to run on shell startup (skipped with -c option)
    "echo 'Welcome to jarvish!'",
    "export JAVA_HOME=/usr/lib/jvm/default",
]

[cleanup]
enabled = true                    # Run the startup cleanup in the background (at most once per 24 hours)
log_retention_days = 14           # Delete log files older than this many days (0 = keep forever)
blob_success_retention_days = 30  # Delete output blobs of successful commands (exit 0) after this many days (0 = keep forever)
blob_failure_retention_days = 365 # Delete output blobs of failed commands after this many days (0 = keep forever)
```

The cleanup never deletes command history rows, only their stored stdout/stderr blobs. A blob shared by several rows is kept until every row referencing it has expired. Logs default to the `info` level; set `JARVISH_LOG=debug` for verbose logging.

#### AI provider settings

| Field | Description | Default |
| :--- | :--- | :--- |
| `provider` | `openai`, `anthropic`, `opencode-zen`, or `opencode-go` | `"openai"` |
| `model` | Provider-specific model identifier | `"gpt-4o"` |
| `max_tokens` | Maximum response tokens; omitted values use provider-aware defaults | OpenAI/OpenCode: `8192`, Anthropic: `16384` |
| `base_url` | Optional API endpoint override, useful for proxies and tests | Provider-specific endpoint |
| `api_key_env` | Optional environment variable containing the provider API key | Provider-specific API key variable |

OpenAI uses `OPENAI_API_KEY`, Anthropic uses `ANTHROPIC_API_KEY`, and OpenCode Zen/Go use `OPENCODE_API_KEY` unless `api_key_env` overrides the default. `source ~/.config/jarvish/config.toml` rebuilds the AI client when provider, model, endpoint, or key-environment configuration changes.

> **Tip**: After changing settings, you can apply them without restarting using the `source` command:
>
> ```bash
> source ~/.config/jarvish/config.toml
> ```

### Starship Prompt Integration

Jarvish natively supports [Starship](https://starship.rs/) as an alternative prompt. When enabled, Jarvish calls `starship prompt` directly — no init scripts needed.

**Prerequisites:**

1. The `starship` command is installed and available in your PATH
2. A Starship config file exists at `~/.config/starship.toml` (or the path specified by the `STARSHIP_CONFIG` environment variable)

**Setup:**

```toml
# ~/.config/jarvish/config.toml
[prompt]
starship = true
```

Jarvish passes `--status`, `--cmd-duration`, and `--terminal-width` to `starship prompt`, so modules like `character`, `cmd_duration`, and `status` work as expected.

If `starship = true` is set but the prerequisites are not met, Jarvish falls back to the built-in prompt with a warning.
