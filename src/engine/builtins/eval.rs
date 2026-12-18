//! eval: 引数を bash の子プロセスで評価し、環境変数と alias の差分を取り込む。
//!
//! fish の `bass` / nushell の `bash-env` と同じ方式。`eval "$(brew shellenv)"` のように
//! bash 向けの初期化スクリプトを rc.jsh から使うためのもの。
//!
//! ダンプは一時ファイル経由で受け取る（パイプだとスクリプトが起動したバックグラウンド
//! プロセスが書込端を握り続けて EOF が来なくなる、巨大ダンプでデッドロックする、
//! といった問題があるため）。

use std::collections::{BTreeMap, HashMap};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use clap::Parser;

use crate::engine::CommandResult;

/// eval: bash でスクリプトを評価し、環境変数と alias の差分を取り込む。
#[derive(Parser)]
#[command(
    name = "eval",
    about = "Evaluate a bash script and import its environment variables and aliases",
    long_about = "Evaluate arguments (joined with spaces) as a bash script in a bash child \
process, then import the resulting environment variable and alias changes into jarvish.\n\n\
Example: eval \"$(brew shellenv)\"\n\n\
Limitations: only environment variables and aliases are imported. Shell functions, `cd` \
(working directory changes), shell options (`set`/`shopt`) and key bindings are NOT imported.\n\n\
The exit status is bash's exit status. Changes made before a failure are still applied. \
If bash is not found, exits with 127."
)]
struct EvalArgs {
    /// Script fragments (joined with a single space)
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    script: Vec<String>,
}

/// 環境変数の差分操作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EnvOp {
    Set { key: String, value: String },
    Unset { key: String },
}

/// 差分から除外する変数名（完全一致）。bash 自身が起動時・実行中に書き換える内部変数で、
/// 取り込むと jarvish 側の状態（作業ディレクトリ・シェル階層など）を壊すため。
/// これに加えて `BASH` で始まるもの（BASH, BASH_*, BASHPID, BASHOPTS, BASH_FUNC_*）も除外する。
const EXCLUDED_VARS: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_", "SHELLOPTS", "PPID"];

fn is_excluded(key: &str) -> bool {
    key.starts_with("BASH") || EXCLUDED_VARS.contains(&key)
}

/// `env -0` の出力（NUL 区切りの `KEY=VALUE`）をパースする。値は改行や `=` を含んでよい。
pub(crate) fn parse_env_dump(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for entry in bytes.split(|b| *b == 0) {
        if entry.is_empty() {
            continue;
        }
        let text = String::from_utf8_lossy(entry);
        // 先頭の `=` は無視（キーが空になるため）して最初の `=` で分割する
        if let Some(pos) = text.char_indices().skip(1).find(|(_, c)| *c == '=') {
            let (k, v) = text.split_at(pos.0);
            map.insert(k.to_string(), v[1..].to_string());
        }
    }
    map
}

/// bash の `alias -p` 出力（`alias name='value'`、`'` は `'\''`）をパースする。
pub(crate) fn parse_alias_dump(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    loop {
        // 行頭の "alias " を探す
        let mut head = String::new();
        while let Some(&c) = chars.peek() {
            if c == '\n' {
                chars.next();
                head.clear();
                continue;
            }
            if head.len() >= 6 {
                break;
            }
            head.push(c);
            chars.next();
        }
        if head != "alias " {
            // 想定外の行はスキップ
            let mut found_nl = false;
            for c in chars.by_ref() {
                if c == '\n' {
                    found_nl = true;
                    break;
                }
            }
            if !found_nl {
                break;
            }
            continue;
        }
        let mut name = String::new();
        for c in chars.by_ref() {
            if c == '=' {
                break;
            }
            name.push(c);
        }
        let mut value = String::new();
        while let Some(&c) = chars.peek() {
            match c {
                '\'' => {
                    chars.next();
                    for c in chars.by_ref() {
                        if c == '\'' {
                            break;
                        }
                        value.push(c);
                    }
                }
                '\\' => {
                    chars.next();
                    if let Some(n) = chars.next() {
                        value.push(n);
                    }
                }
                _ => break,
            }
        }
        if !name.is_empty() {
            out.push((name, value));
        }
        // 行末まで読み飛ばす
        for c in chars.by_ref() {
            if c == '\n' {
                break;
            }
        }
        if chars.peek().is_none() {
            break;
        }
    }
    out
}

/// 実行前後の環境を比較して、反映すべき操作を返す（除外対象は含まない）。
pub(crate) fn diff_env(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> Vec<EnvOp> {
    let mut ops = Vec::new();
    for (k, v) in after {
        if is_excluded(k) {
            continue;
        }
        if before.get(k) != Some(v) {
            ops.push(EnvOp::Set {
                key: k.clone(),
                value: v.clone(),
            });
        }
    }
    for k in before.keys() {
        if !is_excluded(k) && !after.contains_key(k) {
            ops.push(EnvOp::Unset { key: k.clone() });
        }
    }
    ops
}

/// bash に渡すラッパ。`$1`=スクリプト, `$2`=env ダンプ先, `$3`=alias ダンプ先。
/// ユーザースクリプトはシェルコードに埋め込まず位置引数として渡す。
/// ダンプは EXIT trap で行うため、スクリプト内の `exit N` でも実行される（bash 3.2 互換）。
const WRAPPER: &str = r#"__jv_env=$2; __jv_alias=$3; __jv_script=$1; shift 3
trap '/usr/bin/env -0 >"$__jv_env"; alias -p >"$__jv_alias"' EXIT
eval "$__jv_script"
"#;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_path(tag: &str) -> PathBuf {
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("jarvish-eval-{}-{n}-{tag}", std::process::id()))
}

/// 0600 で新規作成し、パスを返す。
fn create_temp(tag: &str) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = temp_path(tag);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    Ok(path)
}

fn remove_quiet(p: &Path) {
    let _ = std::fs::remove_file(p);
}

fn current_env() -> BTreeMap<String, String> {
    std::env::vars_os()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

fn apply_env_ops(ops: Vec<EnvOp>) {
    for op in ops {
        match op {
            EnvOp::Set { key, value } => {
                if key.is_empty() || key.contains(['=', '\0']) || value.contains('\0') {
                    continue;
                }
                // SAFETY: シェルプロセス内でシングルスレッドで呼ばれるため安全
                unsafe {
                    std::env::set_var(key, value);
                }
            }
            EnvOp::Unset { key } => {
                if key.is_empty() || key.contains(['=', '\0']) {
                    continue;
                }
                // SAFETY: 同上
                unsafe {
                    std::env::remove_var(key);
                }
            }
        }
    }
}

/// eval を実行する。Shell 側から `&mut aliases` を渡して呼び出す。
pub(crate) fn execute_with_aliases(
    args: &[&str],
    aliases: &mut HashMap<String, String>,
) -> CommandResult {
    let parsed = match super::parse_args::<EvalArgs>("eval", args) {
        Ok(a) => a,
        Err(result) => return result,
    };
    let script = parsed.script.join(" ");
    if script.trim().is_empty() {
        return CommandResult::success(String::new());
    }
    run_eval(&script, aliases)
}

fn run_eval(script: &str, aliases: &mut HashMap<String, String>) -> CommandResult {
    let fail = |msg: String, code: i32| {
        eprint!("{msg}");
        CommandResult::error(msg, code)
    };

    let env_file = match create_temp("env") {
        Ok(p) => p,
        Err(e) => return fail(format!("jarvish: eval: cannot create temp file: {e}\n"), 1),
    };
    let alias_file = match create_temp("alias") {
        Ok(p) => p,
        Err(e) => {
            remove_quiet(&env_file);
            return fail(format!("jarvish: eval: cannot create temp file: {e}\n"), 1);
        }
    };
    let cleanup = || {
        remove_quiet(&env_file);
        remove_quiet(&alias_file);
    };

    let before = current_env();
    let status = Command::new("bash")
        .args(["--noprofile", "--norc", "-c", WRAPPER, "jarvish-eval"])
        .arg(script)
        .arg(&env_file)
        .arg(&alias_file)
        .status();

    let status = match status {
        Ok(s) => s,
        Err(e) => {
            cleanup();
            return if e.kind() == ErrorKind::NotFound {
                fail("jarvish: eval: bash: not found\n".to_string(), 127)
            } else {
                fail(format!("jarvish: eval: failed to run bash: {e}\n"), 1)
            };
        }
    };
    // シグナル終了時は 128+signal（POSIX シェル慣習）
    let code = status.code().unwrap_or_else(|| {
        use std::os::unix::process::ExitStatusExt;
        128 + status.signal().unwrap_or(0)
    });

    let env_bytes = std::fs::read(&env_file).unwrap_or_default();
    let alias_text = std::fs::read(&alias_file)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    cleanup();

    // ダンプが空（bash が trap 前に殺された、Linux で 128KB 超の変数があり
    // `env` の exec が E2BIG で失敗した等）の場合は何も反映せず警告する
    if env_bytes.is_empty() {
        eprintln!("jarvish: eval: could not read the environment from bash; no changes applied");
    } else {
        let after = parse_env_dump(&env_bytes);
        apply_env_ops(diff_env(&before, &after));
        for (name, value) in parse_alias_dump(&alias_text) {
            if aliases.get(&name) != Some(&value) {
                aliases.insert(name, value);
            }
        }
    }

    if code == 0 {
        CommandResult::success(String::new())
    } else {
        // スクリプト自身の出力は既にユーザーへ表示済みのため stderr は追加しない
        CommandResult::error(String::new(), code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_test::serial;

    fn m(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    // ---- parse_env_dump ----

    #[test]
    fn parse_env_dump_basic() {
        let d = parse_env_dump(b"A=1\0B=two\0");
        assert_eq!(d, m(&[("A", "1"), ("B", "two")]));
    }

    #[test]
    fn parse_env_dump_newline_and_equals_in_value() {
        let d = parse_env_dump(b"A=line1\nline2\0B=x=y=z\0C=\0");
        assert_eq!(d.get("A").unwrap(), "line1\nline2");
        assert_eq!(d.get("B").unwrap(), "x=y=z");
        assert_eq!(d.get("C").unwrap(), "");
    }

    #[test]
    fn parse_env_dump_empty() {
        assert!(parse_env_dump(b"").is_empty());
    }

    // ---- parse_alias_dump ----

    #[test]
    fn parse_alias_dump_basic() {
        let v = parse_alias_dump("alias ll='ls -l'\nalias g='git'\n");
        assert_eq!(
            v,
            vec![
                ("ll".to_string(), "ls -l".to_string()),
                ("g".to_string(), "git".to_string())
            ]
        );
    }

    #[test]
    fn parse_alias_dump_quote_escape() {
        let v = parse_alias_dump("alias say='echo '\\''hi'\\'''\n");
        assert_eq!(v, vec![("say".to_string(), "echo 'hi'".to_string())]);
    }

    #[test]
    fn parse_alias_dump_empty_and_garbage() {
        assert!(parse_alias_dump("").is_empty());
        let v = parse_alias_dump("junk\nalias a='b'\n");
        assert_eq!(v, vec![("a".to_string(), "b".to_string())]);
    }

    // ---- diff_env ----

    #[test]
    fn diff_env_add_change_remove() {
        let before = m(&[("KEEP", "1"), ("CHG", "old"), ("DEL", "x")]);
        let after = m(&[("KEEP", "1"), ("CHG", "new"), ("ADD", "v")]);
        let ops = diff_env(&before, &after);
        assert!(ops.contains(&EnvOp::Set {
            key: "ADD".into(),
            value: "v".into()
        }));
        assert!(ops.contains(&EnvOp::Set {
            key: "CHG".into(),
            value: "new".into()
        }));
        assert!(ops.contains(&EnvOp::Unset { key: "DEL".into() }));
        assert_eq!(ops.len(), 3);
    }

    #[test]
    fn diff_env_excludes_internal_vars() {
        let before = m(&[("PWD", "/a"), ("OLDPWD", "/b")]);
        let after = m(&[
            ("PWD", "/c"),
            ("SHLVL", "2"),
            ("_", "/usr/bin/env"),
            ("SHELLOPTS", "x"),
            ("BASHOPTS", "y"),
            ("BASH_VERSION", "5"),
            ("BASHPID", "1"),
            ("PPID", "2"),
        ]);
        assert!(diff_env(&before, &after).is_empty());
    }

    #[test]
    fn diff_env_values_with_newline_and_equals() {
        let before = m(&[]);
        let after = m(&[("X", "a=b\nc")]);
        assert_eq!(
            diff_env(&before, &after),
            vec![EnvOp::Set {
                key: "X".into(),
                value: "a=b\nc".into()
            }]
        );
    }

    // ---- bash 実行の統合テスト ----

    fn run(script: &str) -> (i32, HashMap<String, String>) {
        let mut aliases = HashMap::new();
        let r = execute_with_aliases(&[script], &mut aliases);
        (r.exit_code, aliases)
    }

    fn has_bash() -> bool {
        Command::new("bash").arg("--version").output().is_ok()
    }

    fn clear(keys: &[&str]) {
        for k in keys {
            unsafe { std::env::remove_var(k) }
        }
    }

    #[test]
    fn eval_no_args_is_noop() {
        let (code, _) = run("");
        assert_eq!(code, 0);
        let mut a = HashMap::new();
        assert_eq!(execute_with_aliases(&[], &mut a).exit_code, 0);
    }

    #[test]
    #[serial]
    fn eval_export_applied() {
        if !has_bash() {
            return;
        }
        clear(&["JV_EVAL_A"]);
        let (code, _) = run("export JV_EVAL_A=bar");
        assert_eq!(code, 0);
        assert_eq!(std::env::var("JV_EVAL_A").unwrap(), "bar");
        clear(&["JV_EVAL_A"]);
    }

    #[test]
    #[serial]
    fn eval_unset_removes() {
        if !has_bash() {
            return;
        }
        unsafe { std::env::set_var("JV_EVAL_B", "x") };
        let (code, _) = run("unset JV_EVAL_B");
        assert_eq!(code, 0);
        assert!(std::env::var("JV_EVAL_B").is_err());
    }

    #[test]
    #[serial]
    fn eval_multiple_exports_and_path_concat() {
        if !has_bash() {
            return;
        }
        let old_path = std::env::var("PATH").unwrap_or_default();
        clear(&["JV_EVAL_C", "JV_EVAL_D"]);
        let (code, _) =
            run("export JV_EVAL_C=1\nexport JV_EVAL_D='a b=c'\nexport PATH=\"/jv/eval/bin:$PATH\"");
        assert_eq!(code, 0);
        assert_eq!(std::env::var("JV_EVAL_C").unwrap(), "1");
        assert_eq!(std::env::var("JV_EVAL_D").unwrap(), "a b=c");
        assert!(std::env::var("PATH").unwrap().starts_with("/jv/eval/bin:"));
        unsafe { std::env::set_var("PATH", old_path) };
        clear(&["JV_EVAL_C", "JV_EVAL_D"]);
    }

    #[test]
    #[serial]
    fn eval_args_joined_with_space() {
        if !has_bash() {
            return;
        }
        clear(&["JV_EVAL_E"]);
        let mut a = HashMap::new();
        let r = execute_with_aliases(&["export", "JV_EVAL_E=joined"], &mut a);
        assert_eq!(r.exit_code, 0);
        assert_eq!(std::env::var("JV_EVAL_E").unwrap(), "joined");
        clear(&["JV_EVAL_E"]);
    }

    #[test]
    #[serial]
    fn eval_alias_imported() {
        if !has_bash() {
            return;
        }
        let (code, aliases) = run("alias jvll='ls -l'; alias jvq=\"echo 'x'\"");
        assert_eq!(code, 0);
        assert_eq!(aliases.get("jvll").unwrap(), "ls -l");
        assert_eq!(aliases.get("jvq").unwrap(), "echo 'x'");
    }

    #[test]
    #[serial]
    fn eval_stdout_not_mixed_into_dump() {
        if !has_bash() {
            return;
        }
        clear(&["JV_EVAL_F"]);
        let (code, _) = run("echo hello-from-script; echo err >&2; export JV_EVAL_F=ok");
        assert_eq!(code, 0);
        assert_eq!(std::env::var("JV_EVAL_F").unwrap(), "ok");
        // stdout の文字列が変数として取り込まれていない
        assert!(std::env::var("hello-from-script").is_err());
        clear(&["JV_EVAL_F"]);
    }

    #[test]
    #[serial]
    fn eval_does_not_overwrite_pwd() {
        if !has_bash() {
            return;
        }
        let before_pwd = std::env::var("PWD").ok();
        let (code, _) = run("cd /; export PWD=/nonexistent-jv; export OLDPWD=/zzz");
        assert_eq!(code, 0);
        assert_eq!(std::env::var("PWD").ok(), before_pwd);
        assert_ne!(std::env::var("OLDPWD").ok().as_deref(), Some("/zzz"));
    }

    #[test]
    #[serial]
    fn eval_exit_code_propagated_and_exports_applied() {
        if !has_bash() {
            return;
        }
        clear(&["JV_EVAL_G", "JV_EVAL_H"]);
        let (code, _) = run("export JV_EVAL_G=1; false");
        assert_eq!(code, 1);
        assert_eq!(std::env::var("JV_EVAL_G").unwrap(), "1");

        let (code, _) = run("export JV_EVAL_H=2; exit 3; export JV_EVAL_NEVER=1");
        assert_eq!(code, 3);
        assert_eq!(std::env::var("JV_EVAL_H").unwrap(), "2");
        assert!(std::env::var("JV_EVAL_NEVER").is_err());
        clear(&["JV_EVAL_G", "JV_EVAL_H"]);
    }

    #[test]
    #[serial]
    fn eval_large_dump_does_not_hang() {
        if !has_bash() {
            return;
        }
        clear(&["JV_EVAL_BIG"]);
        // パイプバッファ（64KB）を超えつつ、Linux の 1 文字列上限
        // MAX_ARG_STRLEN（128KB）未満に収める。超えると `env` の exec が失敗する。
        let (code, _) = run("export JV_EVAL_BIG=$(head -c 100000 /dev/zero | tr '\\0' x)");
        assert_eq!(code, 0);
        assert_eq!(std::env::var("JV_EVAL_BIG").unwrap().len(), 100000);
        clear(&["JV_EVAL_BIG"]);
    }
}
