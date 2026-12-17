//! ログインシェル起動時の PATH 初期化（macOS `path_helper` 相当）
//!
//! zsh は `/etc/zprofile` 経由で `/usr/libexec/path_helper -s` を実行し、
//! `/etc/paths` と `/etc/paths.d/*` を PATH に反映する。jarvish がログインシェル
//! のときはこれが行われないため、同等の処理をここで行う。

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;

use tracing::info;

/// path_helper 相当の PATH 合成。
///
/// システムエントリ（重複・空除去、順序維持）の後ろに、`current_path` の
/// うちまだ含まれていないエントリを順に連結する。
pub fn build_path(system_entries: &[String], current_path: &str) -> String {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out: Vec<&str> = Vec::new();
    for e in system_entries
        .iter()
        .map(String::as_str)
        .chain(current_path.split(':'))
    {
        if !e.is_empty() && seen.insert(e) {
            out.push(e);
        }
    }
    out.join(":")
}

/// `root/etc/paths` と `root/etc/paths.d/*`（ファイル名順）を読み込む。
/// 空行・`#` 始まりの行は無視し、存在しないファイル/ディレクトリはスキップする。
fn read_system_entries(root: &Path) -> Vec<String> {
    let mut files = vec![root.join("etc/paths")];
    if let Ok(rd) = std::fs::read_dir(root.join("etc/paths.d")) {
        let mut ds: Vec<_> = rd
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| e.path())
            .collect();
        ds.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        files.extend(ds);
    }
    let mut entries = Vec::new();
    for f in files {
        let Ok(content) = std::fs::read_to_string(&f) else {
            continue;
        };
        entries.extend(
            content
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(String::from),
        );
    }
    entries
}

/// `/etc/paths` と `/etc/paths.d` を現在の PATH に反映する。
///
/// 何も読み取れなければ no-op。`config.toml` の `[export]` より前に呼ぶこと
/// （ユーザー設定の prepend を優先させる。zsh の `.zprofile` 順と同じ）。
pub fn apply_login_path() {
    let entries = read_system_entries(Path::new("/"));
    if entries.is_empty() {
        return;
    }
    let current = std::env::var("PATH").unwrap_or_default();
    let new_path = build_path(&entries, &current);
    info!(path = %new_path, "Applying login shell PATH from /etc/paths{{,.d}}");
    // SAFETY: main の先頭でタスク生成前（実質シングルスレッド）に呼ばれるため安全
    unsafe {
        std::env::set_var("PATH", new_path);
    }
}

/// ログインシェルとして起動されたか。
/// `--login` 指定、または argv[0] が `-` 始まり（login(1) / `exec -l`）なら true。
pub fn is_login_shell(argv0: &OsStr, login_flag: bool) -> bool {
    login_flag || argv0.to_string_lossy().starts_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn build_path_system_first_then_current() {
        assert_eq!(build_path(&v(&["/a", "/b"]), "/c:/d"), "/a:/b:/c:/d");
    }

    #[test]
    fn build_path_dedupes_system_and_against_current() {
        assert_eq!(
            build_path(&v(&["/a", "/b", "/a"]), "/c:/b:/c:/a"),
            "/a:/b:/c"
        );
    }

    #[test]
    fn build_path_skips_empty_segments() {
        assert_eq!(build_path(&v(&["", "/a"]), ":/b::/c:"), "/a:/b:/c");
    }

    #[test]
    fn build_path_empty_current() {
        assert_eq!(build_path(&v(&["/a", "/b"]), ""), "/a:/b");
    }

    #[test]
    fn build_path_empty_everything() {
        assert_eq!(build_path(&[], ""), "");
    }

    #[test]
    fn read_system_entries_paths_then_sorted_paths_d() {
        let t = tempfile::tempdir().unwrap();
        let etc = t.path().join("etc");
        fs::create_dir_all(etc.join("paths.d")).unwrap();
        fs::write(etc.join("paths"), "/usr/local/bin\n/usr/bin\n").unwrap();
        fs::write(etc.join("paths.d/20-b"), "/b\n").unwrap();
        fs::write(etc.join("paths.d/10-a"), "/a\n").unwrap();
        fs::create_dir(etc.join("paths.d/00-dir")).unwrap();
        assert_eq!(
            read_system_entries(t.path()),
            v(&["/usr/local/bin", "/usr/bin", "/a", "/b"])
        );
    }

    #[test]
    fn read_system_entries_skips_comments_blanks_and_trims() {
        let t = tempfile::tempdir().unwrap();
        let etc = t.path().join("etc");
        fs::create_dir_all(&etc).unwrap();
        fs::write(etc.join("paths"), "# c\n\n  /a  \n\t\n#/x\n/b\n").unwrap();
        assert_eq!(read_system_entries(t.path()), v(&["/a", "/b"]));
    }

    #[test]
    fn read_system_entries_missing_files_and_dirs() {
        let t = tempfile::tempdir().unwrap();
        assert!(read_system_entries(t.path()).is_empty());
        fs::create_dir_all(t.path().join("etc/paths.d")).unwrap();
        fs::write(t.path().join("etc/paths.d/x"), "/x\n").unwrap();
        assert_eq!(read_system_entries(t.path()), v(&["/x"]));
    }

    #[test]
    fn is_login_shell_cases() {
        assert!(is_login_shell(OsStr::new("-jarvish"), false));
        assert!(is_login_shell(OsStr::new("jarvish"), true));
        assert!(is_login_shell(OsStr::new("/usr/local/bin/jarvish"), true));
        assert!(!is_login_shell(OsStr::new("jarvish"), false));
        assert!(!is_login_shell(OsStr::new("/usr/local/bin/jarvish"), false));
        assert!(!is_login_shell(OsStr::new(""), false));
    }
}
