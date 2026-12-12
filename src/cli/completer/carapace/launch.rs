//! carapace プロセスの起動方法（プログラムと引数列）の組み立て。
//!
//! # なぜ zsh 経由で起動するのか（macOS 限定）
//! carapace（v1.13.0 時点）は補完のたびに `ps.DetermineShell()` で親プロセスを
//! 遡り、`bash` / `zsh` / `fish` 等の既知シェル名を探す。見つからないまま
//! 祖先を辿り切ると、macOS では pid 0（kernel_task）の親が pid 0 自身である
//! ため**無限ループ**に陥る（Linux は `/proc/0` が存在せずループを抜ける）。
//!
//! jarvish をログインシェルとして使うと祖先に既知シェルが存在しないため、
//! carapace は毎回 `external_timeout_ms` まで CPU を回し続けてタイムアウトし、
//! `ls ~/` 等で補完が一切出なくなる（実機で再現・goroutine ダンプで確認済み）。
//!
//! 回避策として、macOS では carapace を `/bin/zsh -fc '"$@"; exit $?'` の子として
//! 起動し、祖先に `zsh` を置く。`-f` で rc ファイルを読まないため起動コストは
//! 数 ms。`; exit $?` は zsh の末尾コマンド exec 最適化を防ぎ、zsh を carapace の
//! 親として残すためのもの。`DetermineShell()` が `"zsh"` を返しても export
//! モードの出力には影響しない（引数パッチを行うのは bash / nushell のみ）。

use std::path::{Path, PathBuf};

/// 祖先シェルとして挟む zsh のパス（macOS 標準搭載）。
#[cfg(target_os = "macos")]
const ANCESTOR_SHELL: &str = "/bin/zsh";

/// zsh に渡すスクリプト。位置引数（carapace 本体 + 引数）をそのまま実行する。
// 非 macOS では launch_command から呼ばれないが、ラッパーの単体テストは
// 全プラットフォームで走らせるため残す。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const WRAPPER_SCRIPT: &str = r#""$@"; exit $?"#;

/// carapace を起動するプログラムと引数列を返す。
///
/// macOS で `/bin/zsh` が存在すれば zsh 経由、それ以外は carapace を直接起動する。
pub(super) fn launch_command(carapace: &Path, args: Vec<String>) -> (PathBuf, Vec<String>) {
    #[cfg(target_os = "macos")]
    {
        let shell = Path::new(ANCESTOR_SHELL);
        if shell.is_file() {
            return wrap_with_shell(shell, carapace, args);
        }
    }
    (carapace.to_path_buf(), args)
}

/// `shell -fc '"$@"; exit $?' zsh <carapace> <args...>` の形に組み立てる。
///
/// `-c` の直後の引数は `$0` になるため `"zsh"` を置き、carapace 本体以降を
/// `$@` として渡す（引数はクォート解釈されずにそのまま渡る）。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn wrap_with_shell(shell: &Path, carapace: &Path, args: Vec<String>) -> (PathBuf, Vec<String>) {
    let mut wrapped = vec![
        "-fc".to_string(),
        WRAPPER_SCRIPT.to_string(),
        "zsh".to_string(),
        carapace.to_string_lossy().into_owned(),
    ];
    wrapped.extend(args);
    (shell.to_path_buf(), wrapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn wrap_with_shell_places_carapace_and_args_after_dollar_zero() {
        let (program, wrapped) = wrap_with_shell(
            Path::new("/bin/zsh"),
            Path::new("/usr/local/bin/carapace"),
            args(&["eza", "export", "eza", "~/"]),
        );
        assert_eq!(program, PathBuf::from("/bin/zsh"));
        assert_eq!(
            wrapped,
            args(&[
                "-fc",
                r#""$@"; exit $?"#,
                "zsh",
                "/usr/local/bin/carapace",
                "eza",
                "export",
                "eza",
                "~/",
            ])
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn launch_command_wraps_with_zsh_on_macos() {
        if !Path::new(ANCESTOR_SHELL).is_file() {
            return;
        }
        let (program, wrapped) = launch_command(
            Path::new("/usr/local/bin/carapace"),
            args(&["ls", "export"]),
        );
        assert_eq!(program, PathBuf::from(ANCESTOR_SHELL));
        assert_eq!(wrapped[3], "/usr/local/bin/carapace");
        assert_eq!(&wrapped[4..], &args(&["ls", "export"])[..]);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn launch_command_runs_carapace_directly_elsewhere() {
        let (program, wrapped) =
            launch_command(Path::new("/usr/bin/carapace"), args(&["ls", "export"]));
        assert_eq!(program, PathBuf::from("/usr/bin/carapace"));
        assert_eq!(wrapped, args(&["ls", "export"]));
    }

    /// zsh 経由でも引数（空白・`~`・`$` を含む）が展開されずにそのまま渡り、
    /// 終了コードも保持されることを実プロセスで確認する。
    #[cfg(unix)]
    #[test]
    fn wrapper_passes_args_verbatim_and_preserves_exit_status() {
        let shell = Path::new("/bin/zsh");
        if !shell.is_file() {
            return;
        }
        let (program, wrapped) = wrap_with_shell(
            shell,
            Path::new("/bin/sh"),
            args(&[
                "-c",
                r#"printf '%s|' "$@"; exit 3"#,
                "sh",
                "~/",
                "a b",
                "$HOME",
            ]),
        );
        let out = std::process::Command::new(program)
            .args(wrapped)
            .output()
            .expect("spawn zsh");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "~/|a b|$HOME|");
        assert_eq!(out.status.code(), Some(3));
    }
}
