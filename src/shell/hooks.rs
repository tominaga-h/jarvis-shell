//! `hook` ビルトインで登録された precmd / chpwd フックの実行。

use tracing::debug;

use crate::engine::builtins::hook::HookEvent;

use super::Shell;

impl Shell {
    /// 指定イベントのフックを登録順に実行する。
    ///
    /// - 分類器・履歴記録を通さず、`last_exit_code` / `cmd_duration_ms` も更新しない
    /// - 失敗（非0終了・exit 要求）は stderr に1行警告し、残りの実行は続ける
    /// - フック実行中の再呼び出し（フック内の `cd` による chpwd 等）は無視する
    pub(super) fn run_hooks(&mut self, event: HookEvent) {
        if self.running_hooks {
            return;
        }
        let commands = self.hooks.hooks(event).to_vec();
        if commands.is_empty() {
            return;
        }
        self.running_hooks = true;
        for cmd in &commands {
            debug!(event = event.name(), command = %cmd, "Running hook");
            let (exit_code, exit_requested) = self.run_hook_line(cmd);
            if exit_code != 0 || exit_requested {
                eprintln!(
                    "jarvish: hook ({}): '{cmd}' exited with status {exit_code}",
                    event.name()
                );
            }
        }
        self.running_hooks = false;
    }
}
