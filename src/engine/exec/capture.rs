//! AI パイプ用キャプチャ実行
//!
//! stdout をターミナルに表示せず、メモリ上にキャプチャして返す。
//! AI パイプ (`cmd | ai "..."`) の手前パイプライン実行に使用する。

use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread;

use tracing::debug;

use crate::engine::job_control::{
    job_control_enabled, pipeline_pgid, pre_exec_setpgid, TerminalForegroundGuard,
};
use crate::engine::parser::{Pipeline, SimpleCommand};
use crate::engine::redirect::{find_stdin_redirect, resolve_output_redirects};
use crate::engine::{CommandResult, LoopAction};

/// パイプラインを実行し、stdout をターミナルに表示せずキャプチャして返す。
///
/// UNIX パイプのセマンティクスに従い:
/// - stdout: os_pipe でキャプチャ（ターミナルに表示しない）
/// - stderr: 親の stderr を dup して渡す（ターミナルに直接表示）
/// - `2>&1` / `2> f` / `> f` 等のリダイレクトは左から順に適用される
pub(super) fn run_pipeline_captured(pipeline: &Pipeline) -> CommandResult {
    let n = pipeline.commands.len();
    debug!(pipeline_length = n, "Running pipeline (captured mode)");

    if n == 0 {
        return CommandResult::success(String::new());
    }

    run_piped_commands_captured(&pipeline.commands)
}

fn pipe_error(e: impl std::fmt::Display) -> CommandResult {
    let msg = format!("jarvish: pipe error: {e}\n");
    eprint!("{msg}");
    CommandResult::error(msg, 1)
}

/// 1 コマンド以上のパイプラインを stdout キャプチャモードで実行する。
/// 各段の stdout は os_pipe で次段（最終段ではキャプチャ用スレッド）へ繋ぐ。
fn run_piped_commands_captured(commands: &[SimpleCommand]) -> CommandResult {
    let n = commands.len();
    let mut children: Vec<std::process::Child> = Vec::new();
    let mut prev_stdout: Option<os_pipe::PipeReader> = None;

    // ジョブ制御: 全段を 1 つのプロセスグループにまとめる。先頭プロセスの
    // pid をジョブ pgid とし、後続段は同じ pgid に join する。
    let enable_job_control = job_control_enabled();
    let mut job_pgid: Option<libc::pid_t> = None;
    let mut fg_guard: Option<TerminalForegroundGuard> = None;

    for (i, simple) in commands.iter().enumerate() {
        let is_last = i == n - 1;
        let cmd = &simple.cmd;
        let args: Vec<&str> = simple.args.iter().map(|s| s.as_str()).collect();

        debug!(command = %cmd, args = ?args, stage = i + 1, total = n, "Pipeline stage (captured mode)");

        let stdin_cfg: Stdio = if let Some(prev) = prev_stdout.take() {
            prev.into()
        } else {
            match find_stdin_redirect(&simple.redirects) {
                Ok(Some(file)) => file.into(),
                Ok(None) => Stdio::inherit(),
                Err(e) => {
                    for mut c in children {
                        super::kill_and_wait(&mut c);
                    }
                    return e;
                }
            }
        };

        // 既定の stdout は次段/キャプチャ用パイプ、既定の stderr は親の stderr の dup。
        let (stage_reader, stage_writer) = match os_pipe::pipe() {
            Ok(pair) => pair,
            Err(e) => {
                for mut c in children {
                    super::kill_and_wait(&mut c);
                }
                return pipe_error(e);
            }
        };
        let default_stderr: OwnedFd = match std::io::stderr().as_fd().try_clone_to_owned() {
            Ok(fd) => fd,
            Err(e) => {
                for mut c in children {
                    super::kill_and_wait(&mut c);
                }
                return pipe_error(e);
            }
        };
        let (final_stdout, final_stderr) = match resolve_output_redirects(
            &simple.redirects,
            stage_writer.into(),
            default_stderr,
        ) {
            Ok(pair) => pair,
            Err(e) => {
                for mut c in children {
                    super::kill_and_wait(&mut c);
                }
                return e;
            }
        };

        let mut command = Command::new(cmd);
        command
            .args(&args)
            .stdin(stdin_cfg)
            .stdout(final_stdout)
            .stderr(final_stderr);

        if enable_job_control {
            let pgid = job_pgid.unwrap_or(0);
            unsafe {
                command.pre_exec(move || pre_exec_setpgid(pgid));
            }
        }

        let spawned = command.spawn();
        // 親側に残る writer（Stdio）を閉じる。閉じないと reader が EOF にならない。
        drop(command);

        match spawned {
            Ok(mut child) => {
                if enable_job_control && job_pgid.is_none() {
                    let pgid = pipeline_pgid(child.id() as libc::pid_t);
                    job_pgid = Some(pgid);
                    fg_guard = TerminalForegroundGuard::new(pgid);
                }
                if is_last {
                    // 端末フォアグラウンドガードは wait 完了後にドロップさせる。
                    let _fg_guard = fg_guard.take();
                    // wait 中にパイプが満杯で子が詰まらないよう、別スレッドで読む。
                    let mut reader = stage_reader;
                    let reader_handle = thread::spawn(move || {
                        let mut buf = Vec::new();
                        let _ = reader.read_to_end(&mut buf);
                        buf
                    });
                    let status = child.wait();
                    for mut c in children {
                        let _ = c.wait();
                    }
                    let stdout_bytes = reader_handle.join().unwrap_or_default();
                    return match status {
                        Ok(status) => {
                            let exit_code = status.code().unwrap_or(1);
                            debug!(
                                command = %cmd,
                                exit_code = exit_code,
                                stdout_size = stdout_bytes.len(),
                                "Pipeline final stage completed (captured mode)"
                            );
                            CommandResult {
                                stdout: String::from_utf8_lossy(&stdout_bytes).to_string(),
                                stderr: String::new(),
                                exit_code,
                                action: LoopAction::Continue,
                                used_alt_screen: false,
                            }
                        }
                        Err(e) => {
                            let msg = format!("jarvish: wait error: {e}\n");
                            eprint!("{msg}");
                            CommandResult::error(msg, 1)
                        }
                    };
                } else {
                    prev_stdout = Some(stage_reader);
                    children.push(child);
                }
            }
            Err(e) => {
                for mut c in children {
                    super::kill_and_wait(&mut c);
                }
                return super::spawn_error(cmd, e);
            }
        }
    }

    CommandResult::error("jarvish: internal error: empty pipeline".to_string(), 1)
}
