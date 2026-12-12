//! リダイレクトヘルパー
//!
//! `>`, `>>`, `<`, `2>`, `2>>`, `2>&1`, `1>&2`, `&>` リダイレクトの処理を提供する。

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::OwnedFd;
use std::process::Stdio;

use super::parser::Redirect;
use super::CommandResult;

/// リダイレクトリストから stdin リダイレクト元ファイルを開く。
pub(super) fn find_stdin_redirect(redirects: &[Redirect]) -> Result<Option<File>, CommandResult> {
    for r in redirects {
        if let Redirect::StdinFrom(path) = r {
            return match File::open(path) {
                Ok(f) => Ok(Some(f)),
                Err(e) => {
                    let msg = format!("jarvish: {path}: {e}\n");
                    eprint!("{msg}");
                    Err(CommandResult::error(msg, 1))
                }
            };
        }
    }
    Ok(None)
}

/// fd 1 / fd 2 の現在の向き先。
enum FdTarget {
    /// 呼び出し側が渡した既定の stdout
    DefaultStdout,
    /// 呼び出し側が渡した既定の stderr
    DefaultStderr,
    /// リダイレクト先ファイル
    File(File),
}

impl FdTarget {
    /// `2>&1` / `1>&2` 用の複製。ファイルは `try_clone`（dup）する。
    fn duplicate(&self) -> io::Result<FdTarget> {
        Ok(match self {
            FdTarget::DefaultStdout => FdTarget::DefaultStdout,
            FdTarget::DefaultStderr => FdTarget::DefaultStderr,
            FdTarget::File(f) => FdTarget::File(f.try_clone()?),
        })
    }

    fn into_stdio(self, out: &OwnedFd, err: &OwnedFd) -> io::Result<Stdio> {
        Ok(match self {
            FdTarget::DefaultStdout => out.try_clone()?.into(),
            FdTarget::DefaultStderr => err.try_clone()?.into(),
            FdTarget::File(f) => f.into(),
        })
    }
}

fn open_overwrite(path: &str) -> Result<File, CommandResult> {
    File::create(path).map_err(|e| open_error(path, e))
}

fn open_append(path: &str) -> Result<File, CommandResult> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| open_error(path, e))
}

fn open_error(path: &str, e: io::Error) -> CommandResult {
    let msg = format!("jarvish: {path}: {e}\n");
    eprint!("{msg}");
    CommandResult::error(msg, 1)
}

fn dup_error(e: io::Error) -> CommandResult {
    let msg = format!("jarvish: redirect error: {e}\n");
    eprint!("{msg}");
    CommandResult::error(msg, 1)
}

/// 出力系リダイレクト（`>` `>>` `2>` `2>>` `2>&1` `1>&2`）を左から順に適用し、
/// 子プロセスの (stdout, stderr) を返す。bash と同じ意味論:
/// `> f 2>&1` は両方 f へ、`2>&1 > f` は stderr が元の stdout へ向く。
///
/// `default_stdout` / `default_stderr` はリダイレクトがない場合の向き先
/// （キャプチャ用 writer など）。使われなかった既定 fd はここで drop されるため、
/// reader 側に EOF が届く。ファイルを開けなかった場合は `jarvish: <path>: <err>` を返す。
pub(super) fn resolve_output_redirects(
    redirects: &[Redirect],
    default_stdout: OwnedFd,
    default_stderr: OwnedFd,
) -> Result<(Stdio, Stdio), CommandResult> {
    let mut stdout = FdTarget::DefaultStdout;
    let mut stderr = FdTarget::DefaultStderr;

    for r in redirects {
        match r {
            Redirect::StdoutOverwrite(p) => stdout = FdTarget::File(open_overwrite(p)?),
            Redirect::StdoutAppend(p) => stdout = FdTarget::File(open_append(p)?),
            Redirect::StderrOverwrite(p) => stderr = FdTarget::File(open_overwrite(p)?),
            Redirect::StderrAppend(p) => stderr = FdTarget::File(open_append(p)?),
            Redirect::StderrToStdout => stderr = stdout.duplicate().map_err(dup_error)?,
            Redirect::StdoutToStderr => stdout = stderr.duplicate().map_err(dup_error)?,
            Redirect::StdinFrom(_) => {}
        }
    }

    let out = stdout
        .into_stdio(&default_stdout, &default_stderr)
        .map_err(dup_error)?;
    let err = stderr
        .into_stdio(&default_stdout, &default_stderr)
        .map_err(dup_error)?;
    // 元の既定 fd はここで drop（未使用の writer を閉じて reader に EOF を伝える）
    drop(default_stdout);
    drop(default_stderr);
    Ok((out, err))
}
