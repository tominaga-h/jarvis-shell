//! 起動時クリーンアップ: 古いログファイルと Black Box blob の削除。
//!
//! すべて `data_dir` / `now` を引数に取る純粋寄りの関数で構成し、
//! テストでは tempdir と固定時刻で動かす。コマンド履歴の行は削除せず、
//! 期限切れ行の `stdout_hash` / `stderr_hash` を NULL にするだけに留める。

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, FixedOffset, NaiveDate, Utc};
use rusqlite::{params, Connection};
use tracing::{debug, info};

use super::blob::BlobStore;
use crate::config::CleanupConfig;

/// 実行間隔（24 時間）。
const INTERVAL_SECS: i64 = 24 * 60 * 60;
/// 最終実行時刻（UNIX 秒）を保存するスタンプファイル名（データディレクトリ直下）。
const STAMP_FILE: &str = "cleanup_stamp";
/// ログファイル名の接頭辞・拡張子（`logging.rs` の `jarvish_YYYY-MM-DD.log`）。
const LOG_PREFIX: &str = "jarvish_";
const LOG_SUFFIX: &str = ".log";

/// クリーンアップ結果の件数。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub logs_deleted: usize,
    pub blobs_deleted: usize,
    pub rows_cleared: usize,
}

/// 前回実行から 24 時間以上経過していればクリーンアップを実行する。
///
/// スキップした場合（無効 / 24 時間以内）は `Ok(None)`。
/// スタンプは実行成功後に書く（失敗時は次回起動で再試行する）。
pub fn run_if_due(
    data_dir: &Path,
    cfg: &CleanupConfig,
    now: DateTime<Utc>,
) -> Result<Option<CleanupReport>> {
    if !cfg.enabled || !is_due(data_dir, now) {
        return Ok(None);
    }

    let mut report = CleanupReport::default();
    if cfg.log_retention_days > 0 {
        report.logs_deleted = clean_logs(&data_dir.join("logs"), cfg.log_retention_days, now)?;
    }
    if cfg.blob_success_retention_days > 0 || cfg.blob_failure_retention_days > 0 {
        let (blobs, rows) = clean_blobs(
            data_dir,
            cfg.blob_success_retention_days,
            cfg.blob_failure_retention_days,
            now,
        )?;
        report.blobs_deleted = blobs;
        report.rows_cleared = rows;
    }

    fs::write(data_dir.join(STAMP_FILE), now.timestamp().to_string())
        .context("failed to write cleanup stamp")?;
    info!(
        logs_deleted = report.logs_deleted,
        blobs_deleted = report.blobs_deleted,
        rows_cleared = report.rows_cleared,
        "Startup cleanup finished"
    );
    Ok(Some(report))
}

/// スタンプが無い・壊れている・時計が戻っている場合は「実行すべき」とみなす。
fn is_due(data_dir: &Path, now: DateTime<Utc>) -> bool {
    let last = fs::read_to_string(data_dir.join(STAMP_FILE))
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok());
    match last {
        Some(last) => {
            let elapsed = now.timestamp() - last;
            !(0..INTERVAL_SECS).contains(&elapsed)
        }
        None => true,
    }
}

/// 保持日数より古い `jarvish_YYYY-MM-DD.log` を削除し、削除件数を返す。
///
/// 日付は logging.rs と同じく JST 基準。パターンに合わない名前と、
/// 保持期間内（当日を含む）のファイルは触らない。
pub fn clean_logs(log_dir: &Path, retention_days: u32, now: DateTime<Utc>) -> Result<usize> {
    let entries = match fs::read_dir(log_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e).context("failed to read log directory"),
    };

    let jst = FixedOffset::east_opt(9 * 3600).expect("valid JST offset");
    let today = now.with_timezone(&jst).date_naive();
    let cutoff = today - Duration::days(i64::from(retention_days));

    let mut deleted = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(date) = name.to_str().and_then(parse_log_date) else {
            continue;
        };
        // 当日分は保持日数に関わらず必ず残す
        if date >= cutoff || date >= today {
            continue;
        }
        match fs::remove_file(entry.path()) {
            Ok(()) => deleted += 1,
            // 複数シェルが同時に消しにいった場合
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => debug!(path = %entry.path().display(), error = %e, "Failed to remove log"),
        }
    }
    Ok(deleted)
}

/// `jarvish_YYYY-MM-DD.log` から日付を取り出す。形式が厳密に一致しなければ `None`。
fn parse_log_date(name: &str) -> Option<NaiveDate> {
    let date = name.strip_prefix(LOG_PREFIX)?.strip_suffix(LOG_SUFFIX)?;
    if date.len() != 10 {
        return None;
    }
    NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
}

/// 期限切れ行の判定 SQL。`?1` = 成功側 cutoff、`?2` = 失敗側 cutoff
/// （UTC の `YYYY-MM-DD HH:MM:SS`、NULL で無効）。
/// `datetime()` は RFC3339（小数秒・オフセット付き）を解釈する。パース不能な行は
/// 期限切れ扱いにしない（COALESCE で 0）。
const EXPIRED_SQL: &str = "COALESCE(
    (exit_code = 0  AND datetime(created_at) < ?1) OR
    (exit_code != 0 AND datetime(created_at) < ?2), 0)";

/// 期限切れ行にだけ参照される blob を削除し、期限切れ行のハッシュを NULL にする。
/// `(削除した blob 数, ハッシュを消した行数)` を返す。日数 0 の側は期限切れにしない。
///
/// 先にファイルを消してから DB を更新するため、途中で落ちても再実行で収束する。
pub fn clean_blobs(
    data_dir: &Path,
    success_days: u32,
    failure_days: u32,
    now: DateTime<Utc>,
) -> Result<(usize, usize)> {
    let db_path = data_dir.join("history.db");
    if !db_path.exists() {
        return Ok((0, 0));
    }
    let conn = Connection::open(&db_path)
        .with_context(|| format!("failed to open database: {}", db_path.display()))?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    let store = BlobStore::new(data_dir.join("blobs"))?;

    let cutoff = |days: u32| -> Option<String> {
        (days > 0).then(|| {
            (now - Duration::days(i64::from(days)))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
    };
    let (success_cutoff, failure_cutoff) = (cutoff(success_days), cutoff(failure_days));

    let blobs_deleted = delete_expired_blobs(&conn, &store, &success_cutoff, &failure_cutoff)?;

    let rows_cleared = conn
        .execute(
            &format!(
                "UPDATE command_history SET stdout_hash = NULL, stderr_hash = NULL
                 WHERE (stdout_hash IS NOT NULL OR stderr_hash IS NOT NULL)
                   AND {EXPIRED_SQL}"
            ),
            params![success_cutoff, failure_cutoff],
        )
        .context("failed to clear expired blob hashes")?;
    Ok((blobs_deleted, rows_cleared))
}

/// 参照する全行が期限切れのハッシュだけを選び、blob ファイルを削除する。
fn delete_expired_blobs(
    conn: &Connection,
    store: &BlobStore,
    success_cutoff: &Option<String>,
    failure_cutoff: &Option<String>,
) -> Result<usize> {
    // 同一ハッシュは重複排除で複数行から共有される。MIN(expired) = 1 は
    // 「参照する行がすべて期限切れ」を意味する。
    let sql = format!(
        "WITH r AS (
             SELECT stdout_hash, stderr_hash, {EXPIRED_SQL} AS expired FROM command_history
         ),
         refs AS (
             SELECT stdout_hash AS h, expired FROM r
             UNION ALL
             SELECT stderr_hash AS h, expired FROM r
         )
         SELECT h FROM refs WHERE h IS NOT NULL GROUP BY h HAVING MIN(expired) = 1"
    );
    let mut stmt = conn.prepare(&sql)?;
    let hashes: Vec<String> = stmt
        .query_map(params![success_cutoff, failure_cutoff], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;

    let mut deleted = 0;
    for hash in &hashes {
        if store.remove(hash)? {
            deleted += 1;
        }
    }
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use tempfile::TempDir;

    use crate::storage::BlackBox;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 6, 30, 12, 0, 0).unwrap()
    }

    fn touch(dir: &Path, name: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(name), "x").unwrap();
    }

    // ---- logs ----

    #[test]
    fn logs_old_deleted_recent_and_today_kept() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path();
        // now = 2026-06-30 21:00 JST、保持 14 日 → 2026-06-16 より前が削除対象
        touch(dir, "jarvish_2026-06-01.log");
        touch(dir, "jarvish_2026-06-15.log");
        touch(dir, "jarvish_2026-06-16.log");
        touch(dir, "jarvish_2026-06-29.log");
        touch(dir, "jarvish_2026-06-30.log");

        let n = clean_logs(dir, 14, now()).unwrap();

        assert_eq!(n, 2);
        assert!(!dir.join("jarvish_2026-06-01.log").exists());
        assert!(!dir.join("jarvish_2026-06-15.log").exists());
        assert!(dir.join("jarvish_2026-06-16.log").exists());
        assert!(dir.join("jarvish_2026-06-29.log").exists());
        assert!(dir.join("jarvish_2026-06-30.log").exists());
    }

    #[test]
    fn logs_non_matching_names_kept() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path();
        for name in [
            "notes.txt",
            "jarvish_2020-01-01.log.bak",
            "other_2020-01-01.log",
            "jarvish_2020-1-1.log",
            "jarvish_latest.log",
        ] {
            touch(dir, name);
        }

        assert_eq!(clean_logs(dir, 1, now()).unwrap(), 0);
        assert_eq!(fs::read_dir(dir).unwrap().count(), 5);
    }

    #[test]
    fn logs_today_is_kept_even_with_one_day_retention() {
        let tmp = TempDir::new().unwrap();
        touch(tmp.path(), "jarvish_2026-06-30.log");
        assert_eq!(clean_logs(tmp.path(), 1, now()).unwrap(), 0);
        assert!(tmp.path().join("jarvish_2026-06-30.log").exists());
    }

    #[test]
    fn logs_missing_dir_is_ok() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(clean_logs(&tmp.path().join("nope"), 14, now()).unwrap(), 0);
    }

    // ---- blobs ----

    /// 指定した経過日数・終了コードで行を追加する。stdout だけ保存する。
    fn add_row(bb: &BlackBox, exit_code: i32, age_days: i64, stdout: &str, stderr: &str) {
        let out = bb.blob_store.store(stdout).unwrap();
        let err = bb.blob_store.store(stderr).unwrap();
        let created = (now() - Duration::days(age_days)).to_rfc3339();
        bb.conn
            .execute(
                "INSERT INTO command_history
                 (command, cwd, exit_code, stdout_hash, stderr_hash, created_at, session_id)
                 VALUES ('c', '/', ?1, ?2, ?3, ?4, 1)",
                params![exit_code, out, err, created],
            )
            .unwrap();
    }

    fn hash_of(bb: &BlackBox, content: &str) -> String {
        // 一時的に保存してハッシュを得る（存在確認は別途ファイルで行う）
        bb.blob_store.store(content).unwrap().unwrap()
    }

    fn blob_file(data_dir: &Path, hash: &str) -> std::path::PathBuf {
        data_dir.join("blobs").join(&hash[..2]).join(&hash[2..])
    }

    fn null_hash_rows(bb: &BlackBox) -> i64 {
        bb.conn
            .query_row(
                "SELECT COUNT(*) FROM command_history WHERE stdout_hash IS NULL AND stderr_hash IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn total_rows(bb: &BlackBox) -> i64 {
        bb.conn
            .query_row("SELECT COUNT(*) FROM command_history", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn blobs_expired_success_deleted_and_hashes_nulled() {
        let tmp = TempDir::new().unwrap();
        let bb = BlackBox::open_at(tmp.path().to_path_buf(), 1).unwrap();
        add_row(&bb, 0, 31, "old out", "old err");
        let h_out = hash_of(&bb, "old out");
        let h_err = hash_of(&bb, "old err");

        let (blobs, rows) = clean_blobs(tmp.path(), 30, 365, now()).unwrap();

        assert_eq!((blobs, rows), (2, 1));
        assert!(!blob_file(tmp.path(), &h_out).exists());
        assert!(!blob_file(tmp.path(), &h_err).exists());
        assert_eq!(null_hash_rows(&bb), 1);
        // 行自体は残る
        assert_eq!(total_rows(&bb), 1);
    }

    #[test]
    fn blobs_recent_success_kept() {
        let tmp = TempDir::new().unwrap();
        let bb = BlackBox::open_at(tmp.path().to_path_buf(), 1).unwrap();
        add_row(&bb, 0, 29, "fresh", "");
        let h = hash_of(&bb, "fresh");

        assert_eq!(clean_blobs(tmp.path(), 30, 365, now()).unwrap(), (0, 0));
        assert!(blob_file(tmp.path(), &h).exists());
        assert_eq!(null_hash_rows(&bb), 0);
    }

    #[test]
    fn blobs_failure_kept_until_failure_retention() {
        let tmp = TempDir::new().unwrap();
        let bb = BlackBox::open_at(tmp.path().to_path_buf(), 1).unwrap();
        add_row(&bb, 1, 100, "failed out", "");
        add_row(&bb, 2, 366, "ancient fail", "");
        let h_keep = hash_of(&bb, "failed out");
        let h_del = hash_of(&bb, "ancient fail");

        clean_blobs(tmp.path(), 30, 365, now()).unwrap();

        assert!(blob_file(tmp.path(), &h_keep).exists());
        assert!(!blob_file(tmp.path(), &h_del).exists());
    }

    #[test]
    fn blobs_shared_hash_kept_while_any_row_is_live() {
        let tmp = TempDir::new().unwrap();
        let bb = BlackBox::open_at(tmp.path().to_path_buf(), 1).unwrap();
        // 同一出力を古い成功行と新しい行が共有する（重複排除）
        add_row(&bb, 0, 60, "same", "");
        add_row(&bb, 0, 1, "same", "");
        let h = hash_of(&bb, "same");

        let (blobs, rows) = clean_blobs(tmp.path(), 30, 365, now()).unwrap();

        assert_eq!(blobs, 0);
        assert!(blob_file(tmp.path(), &h).exists());
        // 期限切れ行のハッシュ参照は外れる
        assert_eq!(rows, 1);
        assert_eq!(null_hash_rows(&bb), 1);
    }

    #[test]
    fn blobs_zero_days_disables_that_side() {
        let tmp = TempDir::new().unwrap();
        let bb = BlackBox::open_at(tmp.path().to_path_buf(), 1).unwrap();
        add_row(&bb, 0, 400, "ok", "");
        add_row(&bb, 1, 400, "ng", "");
        let h_ok = hash_of(&bb, "ok");
        let h_ng = hash_of(&bb, "ng");

        // 成功側のみ無効
        clean_blobs(tmp.path(), 0, 365, now()).unwrap();

        assert!(blob_file(tmp.path(), &h_ok).exists());
        assert!(!blob_file(tmp.path(), &h_ng).exists());
    }

    #[test]
    fn blobs_rerun_is_idempotent_and_converges_after_partial_failure() {
        let tmp = TempDir::new().unwrap();
        let bb = BlackBox::open_at(tmp.path().to_path_buf(), 1).unwrap();
        add_row(&bb, 0, 90, "gone", "");
        let h = hash_of(&bb, "gone");

        // ファイルだけ先に消えて DB 更新前に落ちた状態を再現
        fs::remove_file(blob_file(tmp.path(), &h)).unwrap();
        let (blobs, rows) = clean_blobs(tmp.path(), 30, 365, now()).unwrap();
        assert_eq!((blobs, rows), (0, 1));
        assert_eq!(null_hash_rows(&bb), 1);

        // 2 回目は何もしない
        assert_eq!(clean_blobs(tmp.path(), 30, 365, now()).unwrap(), (0, 0));
    }

    #[test]
    fn blobs_missing_db_is_ok() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(clean_blobs(tmp.path(), 30, 365, now()).unwrap(), (0, 0));
        assert!(!tmp.path().join("history.db").exists());
    }

    // ---- stamp / run_if_due ----

    #[test]
    fn run_if_due_skips_within_24h_and_runs_after() {
        let tmp = TempDir::new().unwrap();
        let cfg = CleanupConfig::default();

        assert!(run_if_due(tmp.path(), &cfg, now()).unwrap().is_some());
        // 23 時間後はスキップ
        let later = now() + Duration::hours(23);
        assert!(run_if_due(tmp.path(), &cfg, later).unwrap().is_none());
        // 24 時間後は実行
        let next_day = now() + Duration::hours(24);
        assert!(run_if_due(tmp.path(), &cfg, next_day).unwrap().is_some());
    }

    #[test]
    fn run_if_due_disabled_does_nothing() {
        let tmp = TempDir::new().unwrap();
        touch(&tmp.path().join("logs"), "jarvish_2020-01-01.log");
        let cfg = CleanupConfig {
            enabled: false,
            ..CleanupConfig::default()
        };

        assert!(run_if_due(tmp.path(), &cfg, now()).unwrap().is_none());
        assert!(tmp.path().join("logs/jarvish_2020-01-01.log").exists());
        assert!(!tmp.path().join(STAMP_FILE).exists());
    }

    #[test]
    fn run_if_due_cleans_logs_and_blobs_together() {
        let tmp = TempDir::new().unwrap();
        touch(&tmp.path().join("logs"), "jarvish_2020-01-01.log");
        let bb = BlackBox::open_at(tmp.path().to_path_buf(), 1).unwrap();
        add_row(&bb, 0, 90, "stale", "");

        let report = run_if_due(tmp.path(), &CleanupConfig::default(), now())
            .unwrap()
            .unwrap();

        assert_eq!(
            report,
            CleanupReport {
                logs_deleted: 1,
                blobs_deleted: 1,
                rows_cleared: 1
            }
        );
    }

    #[test]
    fn run_if_due_treats_corrupt_or_future_stamp_as_due() {
        let tmp = TempDir::new().unwrap();
        let cfg = CleanupConfig::default();
        fs::write(tmp.path().join(STAMP_FILE), "garbage").unwrap();
        assert!(run_if_due(tmp.path(), &cfg, now()).unwrap().is_some());

        let future = (now() + Duration::days(30)).timestamp().to_string();
        fs::write(tmp.path().join(STAMP_FILE), future).unwrap();
        assert!(run_if_due(tmp.path(), &cfg, now()).unwrap().is_some());
    }
}
