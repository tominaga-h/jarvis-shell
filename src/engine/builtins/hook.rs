//! hook: precmd / chpwd フックの登録・一覧・削除。
//!
//! rc.jsh から `hook add precmd 'eval "$(mise hook-env -s bash)"'` のように
//! jarvish のコマンド行を登録する。フックの保持は `Shell` が持つ
//! [`HookRegistry`] で行い、実行は `src/shell/hooks.rs` が担当する。
//! このファイルは引数パースとレジストリの変更のみを担当する。

use clap::{Parser, Subcommand, ValueEnum};

use crate::engine::CommandResult;

/// フックの発火イベント。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum HookEvent {
    /// プロンプト表示の直前
    Precmd,
    /// カレントディレクトリが変わった後
    Chpwd,
}

impl HookEvent {
    pub(crate) fn name(self) -> &'static str {
        match self {
            HookEvent::Precmd => "precmd",
            HookEvent::Chpwd => "chpwd",
        }
    }
}

/// イベントごとのフック（jarvish のコマンド行）を登録順に保持する。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HookRegistry {
    precmd: Vec<String>,
    chpwd: Vec<String>,
}

impl HookRegistry {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn list_mut(&mut self, event: HookEvent) -> &mut Vec<String> {
        match event {
            HookEvent::Precmd => &mut self.precmd,
            HookEvent::Chpwd => &mut self.chpwd,
        }
    }

    /// 指定イベントのフック一覧（登録順）。
    pub(crate) fn hooks(&self, event: HookEvent) -> &[String] {
        match event {
            HookEvent::Precmd => &self.precmd,
            HookEvent::Chpwd => &self.chpwd,
        }
    }

    /// フックを追加する。同じイベントに完全一致のコマンドが既にあれば無視し `false` を返す。
    pub(crate) fn add(&mut self, event: HookEvent, command: &str) -> bool {
        let list = self.list_mut(event);
        if list.iter().any(|c| c == command) {
            return false;
        }
        list.push(command.to_string());
        true
    }

    /// フックを削除する。存在しなければ `false`。
    pub(crate) fn remove(&mut self, event: HookEvent, command: &str) -> bool {
        let list = self.list_mut(event);
        match list.iter().position(|c| c == command) {
            Some(i) => {
                list.remove(i);
                true
            }
            None => false,
        }
    }

    /// 指定イベント（`None` なら全イベント）のフックを全削除する。
    pub(crate) fn clear(&mut self, event: Option<HookEvent>) {
        match event {
            Some(e) => self.list_mut(e).clear(),
            None => {
                self.precmd.clear();
                self.chpwd.clear();
            }
        }
    }

    /// 一覧表示用テキスト（イベントごと。空なら案内文）。
    pub(crate) fn render(&self) -> String {
        let mut out = String::new();
        for event in [HookEvent::Precmd, HookEvent::Chpwd] {
            let hooks = self.hooks(event);
            if hooks.is_empty() {
                continue;
            }
            out.push_str(&format!("{}:\n", event.name()));
            for h in hooks {
                out.push_str(&format!("  {h}\n"));
            }
        }
        if out.is_empty() {
            out.push_str("No hooks registered.\n");
        }
        out
    }
}

/// hook: precmd / chpwd フックを管理する。
#[derive(Parser, Debug)]
#[command(
    name = "hook",
    about = "Register commands to run before each prompt (precmd) or after a directory change (chpwd)",
    long_about = "Register jarvish command lines that run automatically.\n\n\
Events:\n  precmd  right before each prompt is displayed\n  chpwd   after the working directory has changed (cd/pushd/popd)\n\n\
Hooks run in registration order, skip the NL classifier, are not recorded in history, \
and do not change the last exit status. A failing hook prints a warning and the rest still run. \
Hooks never trigger other hooks.\n\n\
Example: hook add precmd 'eval \"$(mise hook-env -s bash)\"'"
)]
struct HookArgs {
    #[command(subcommand)]
    action: HookAction,
}

#[derive(Subcommand, Debug)]
enum HookAction {
    /// Register a hook (duplicates for the same event are ignored)
    Add {
        /// Event to hook into
        event: HookEvent,
        /// Command line to run (multiple words are joined with a space)
        #[arg(required = true, num_args = 1.., allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// List registered hooks
    List,
    /// Remove a registered hook
    Remove {
        /// Event the hook is registered for
        event: HookEvent,
        /// Exact command line that was registered
        #[arg(required = true, num_args = 1.., allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Remove all hooks (of one event, or all events)
    Clear {
        /// Event to clear (default: all)
        event: Option<HookEvent>,
    },
}

/// `Shell` が保持する実レジストリに対して `hook` を実行する。
pub(crate) fn execute_with_registry(args: &[&str], registry: &mut HookRegistry) -> CommandResult {
    let parsed = match super::parse_args::<HookArgs>("hook", args) {
        Ok(a) => a,
        Err(result) => return result,
    };

    match parsed.action {
        HookAction::Add { event, command } => {
            registry.add(event, &command.join(" "));
            CommandResult::success(String::new())
        }
        HookAction::List => {
            let out = registry.render();
            print!("{out}");
            CommandResult::success(out)
        }
        HookAction::Remove { event, command } => {
            let command = command.join(" ");
            if registry.remove(event, &command) {
                CommandResult::success(String::new())
            } else {
                let msg = format!("jarvish: hook: no such {} hook: {command}\n", event.name());
                eprint!("{msg}");
                CommandResult::error(msg, 1)
            }
        }
        HookAction::Clear { event } => {
            registry.clear(event);
            CommandResult::success(String::new())
        }
    }
}

/// `dispatch_builtin` 経由（パイプライン内など Shell 状態にアクセスできない経路）用。
/// 変更が静かに消えないよう `--help` 以外は拒否する（`help hook` は動く）。
pub(crate) fn execute_standalone_only(args: &[&str]) -> CommandResult {
    if args.iter().any(|a| matches!(*a, "--help" | "-h")) {
        return execute_with_registry(args, &mut HookRegistry::new());
    }
    let msg = "jarvish: hook: can only be used as a standalone command in the interactive shell or rc.jsh\n"
        .to_string();
    eprint!("{msg}");
    CommandResult::error(msg, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(reg: &mut HookRegistry, args: &[&str]) -> CommandResult {
        execute_with_registry(args, reg)
    }

    #[test]
    fn add_keeps_order_and_ignores_duplicates() {
        let mut r = HookRegistry::new();
        assert!(r.add(HookEvent::Precmd, "a"));
        assert!(r.add(HookEvent::Precmd, "b"));
        assert!(!r.add(HookEvent::Precmd, "a"));
        assert_eq!(r.hooks(HookEvent::Precmd), ["a", "b"]);
        // 別イベントには同じコマンドを登録できる
        assert!(r.add(HookEvent::Chpwd, "a"));
        assert_eq!(r.hooks(HookEvent::Chpwd), ["a"]);
    }

    #[test]
    fn remove_existing_and_missing() {
        let mut r = HookRegistry::new();
        r.add(HookEvent::Precmd, "a");
        assert!(r.remove(HookEvent::Precmd, "a"));
        assert!(!r.remove(HookEvent::Precmd, "a"));
        assert!(!r.remove(HookEvent::Chpwd, "a"));
    }

    #[test]
    fn clear_one_event_or_all() {
        let mut r = HookRegistry::new();
        r.add(HookEvent::Precmd, "a");
        r.add(HookEvent::Chpwd, "b");
        r.clear(Some(HookEvent::Precmd));
        assert!(r.hooks(HookEvent::Precmd).is_empty());
        assert_eq!(r.hooks(HookEvent::Chpwd), ["b"]);
        r.clear(None);
        assert!(r.hooks(HookEvent::Chpwd).is_empty());
    }

    #[test]
    fn render_groups_by_event() {
        let mut r = HookRegistry::new();
        assert_eq!(r.render(), "No hooks registered.\n");
        r.add(HookEvent::Chpwd, "echo moved");
        r.add(HookEvent::Precmd, "export N=1");
        assert_eq!(r.render(), "precmd:\n  export N=1\nchpwd:\n  echo moved\n");
    }

    #[test]
    fn cli_add_list_remove_clear() {
        let mut r = HookRegistry::new();
        let cmd = "eval \"$(mise hook-env -s bash)\"";
        assert_eq!(run(&mut r, &["add", "precmd", cmd]).exit_code, 0);
        assert_eq!(r.hooks(HookEvent::Precmd), [cmd]);
        assert_eq!(run(&mut r, &["add", "precmd", cmd]).exit_code, 0);
        assert_eq!(r.hooks(HookEvent::Precmd).len(), 1);
        assert_eq!(run(&mut r, &["list"]).exit_code, 0);
        assert_eq!(run(&mut r, &["remove", "precmd", cmd]).exit_code, 0);
        assert!(r.hooks(HookEvent::Precmd).is_empty());
        run(&mut r, &["add", "chpwd", "echo", "hi"]);
        assert_eq!(r.hooks(HookEvent::Chpwd), ["echo hi"]);
        assert_eq!(run(&mut r, &["clear"]).exit_code, 0);
        assert!(r.hooks(HookEvent::Chpwd).is_empty());
        run(&mut r, &["add", "chpwd", "x"]);
        assert_eq!(run(&mut r, &["clear", "chpwd"]).exit_code, 0);
        assert!(r.hooks(HookEvent::Chpwd).is_empty());
    }

    #[test]
    fn cli_remove_missing_is_error() {
        let mut r = HookRegistry::new();
        let res = run(&mut r, &["remove", "precmd", "nope"]);
        assert_eq!(res.exit_code, 1);
        assert!(res.stderr.contains("no such precmd hook") || res.stdout.is_empty());
    }

    #[test]
    fn cli_parse_errors() {
        let mut r = HookRegistry::new();
        assert_eq!(run(&mut r, &[]).exit_code, 2);
        assert_eq!(run(&mut r, &["add", "bogus", "x"]).exit_code, 2);
        assert_eq!(run(&mut r, &["add", "precmd"]).exit_code, 2);
        assert_eq!(run(&mut r, &["frobnicate"]).exit_code, 2);
        assert_eq!(run(&mut r, &["clear", "bogus"]).exit_code, 2);
        assert_eq!(r, HookRegistry::new());
    }

    #[test]
    fn standalone_rejects_mutation_but_allows_help() {
        assert_eq!(
            execute_standalone_only(&["add", "precmd", "x"]).exit_code,
            1
        );
        assert_eq!(execute_standalone_only(&["--help"]).exit_code, 0);
    }
}
