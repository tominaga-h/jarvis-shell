use clap::Parser;

use crate::engine::CommandResult;

/// exit: REPL ループを終了する。
#[derive(Parser)]
#[command(name = "exit", about = "Exit the shell")]
struct ExitArgs {
    /// Exit code (default: 0; taken modulo 256 like bash)
    #[arg(allow_hyphen_values = true)]
    code: Option<String>,
}

/// exit: REPL ループを終了する。
/// - 引数なし → 終了コード 0
/// - `exit N` → 終了コード N（bash と同様に 256 で割った余り。`exit -1` → 255）
/// - `exit foo` → エラー（数値でない引数）
/// - `exit --help` → ヘルプ表示（シェルは終了しない）
pub(super) fn execute(args: &[&str]) -> CommandResult {
    let parsed = match super::parse_args::<ExitArgs>("exit", args) {
        Ok(a) => a,
        Err(result) => return result,
    };

    match parsed.code {
        None => CommandResult::exit_with(0),
        Some(code_str) => match code_str.parse::<i64>() {
            Ok(code) => {
                // bash と同様に下位 8 bit（256 で割った余り）を使う
                CommandResult::exit_with((code & 0xFF) as i32)
            }
            Err(_) => {
                let msg = format!("jarvish: exit: {code_str}: numeric argument required\n");
                eprint!("{msg}");
                // bash と同様に不正な引数では終了コード 2 で終了する
                CommandResult::exit_with(2)
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::LoopAction;

    #[test]
    fn exit_returns_exit_action() {
        let result = execute(&[]);
        assert_eq!(result.action, LoopAction::Exit);
        assert_eq!(result.exit_code, 0);
    }

    #[test]
    fn exit_with_code_returns_specified_code() {
        let result = execute(&["1"]);
        assert_eq!(result.action, LoopAction::Exit);
        assert_eq!(result.exit_code, 1);

        let result = execute(&["127"]);
        assert_eq!(result.action, LoopAction::Exit);
        assert_eq!(result.exit_code, 127);

        let result = execute(&["0"]);
        assert_eq!(result.action, LoopAction::Exit);
        assert_eq!(result.exit_code, 0);
    }

    #[test]
    fn exit_wraps_out_of_range_code_like_bash() {
        // bash: 256 で割った余り（`code & 0xFF`）
        for (arg, expected) in [
            ("-1", 255),
            ("256", 0),
            ("257", 1),
            ("999", 231),
            ("-256", 0),
            ("99999999999", 255),
        ] {
            let result = execute(&[arg]);
            assert_eq!(result.action, LoopAction::Exit, "arg={arg}");
            assert_eq!(result.exit_code, expected, "arg={arg}");
        }
    }

    #[test]
    fn exit_overflowing_i64_is_numeric_error() {
        let result = execute(&["99999999999999999999"]);
        assert_eq!(result.action, LoopAction::Exit);
        assert_eq!(result.exit_code, 2);
    }

    #[test]
    fn exit_non_numeric_returns_error() {
        let result = execute(&["foo"]);
        assert_eq!(result.action, LoopAction::Exit);
        assert_eq!(result.exit_code, 2);
    }

    #[test]
    fn exit_help_does_not_exit() {
        let result = execute(&["--help"]);
        // --help ではシェルを終了しない（Continue）
        assert_eq!(result.action, LoopAction::Continue);
        assert_eq!(result.exit_code, 0);
        assert!(result.stdout.contains("exit"));
    }
}
