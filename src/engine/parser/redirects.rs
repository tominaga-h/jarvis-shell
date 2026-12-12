//! リダイレクト演算子のパース

use super::{ParseError, Redirect};

/// 直後のトークンをファイル名として必要とする演算子か。
pub(super) fn takes_target(token: &str) -> bool {
    matches!(
        token,
        ">>" | ">" | "<" | "1>" | "1>>" | "2>" | "2>>" | "&>" | "&>>"
    )
}

/// リダイレクト演算子トークンを Redirect 列に変換する。
/// 演算子でなければ `None`。`&>` / `&>>` は 2 つの Redirect に展開される。
pub(super) fn parse_redirect(
    token: &str,
    target: Option<String>,
) -> Result<Option<Vec<Redirect>>, ParseError> {
    // ファイル名必須の演算子は、ここで欠落を検出する。
    let need = |target: Option<String>| {
        target.ok_or_else(|| ParseError(format!("syntax error: expected filename after '{token}'")))
    };
    let redirects = match token {
        ">>" | "1>>" => vec![Redirect::StdoutAppend(need(target)?)],
        ">" | "1>" => vec![Redirect::StdoutOverwrite(need(target)?)],
        "<" => vec![Redirect::StdinFrom(need(target)?)],
        "2>" => vec![Redirect::StderrOverwrite(need(target)?)],
        "2>>" => vec![Redirect::StderrAppend(need(target)?)],
        "&>" => vec![
            Redirect::StdoutOverwrite(need(target)?),
            Redirect::StderrToStdout,
        ],
        "&>>" => vec![
            Redirect::StdoutAppend(need(target)?),
            Redirect::StderrToStdout,
        ],
        "2>&1" => vec![Redirect::StderrToStdout],
        "1>&2" | ">&2" => vec![Redirect::StdoutToStderr],
        // 自分自身への dup は何もしない
        ">&1" | "1>&1" | "2>&2" => vec![],
        _ => return Ok(None),
    };
    Ok(Some(redirects))
}
