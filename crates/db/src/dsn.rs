//! DSN 解析：把配置里的连接串解析成最终使用的连接串。
//!
//! 唯一会被改写的输入是「留空」：此时默认 SQLite 文件落在**可执行文件所在目录**，
//! 这样把 `server` 放到任意目录、在任意工作目录启动，`exam.db` 都稳定地待在
//! 二进制旁边，而不是散落在启动时的当前工作目录。
//!
//! 显式配置的连接串一律原样使用（相对路径仍相对**当前工作目录**），
//! 以免改变既有部署的行为。

use std::path::Path;

/// 默认 SQLite 文件名（留空 DSN 时创建）。
pub const DEFAULT_DB_FILE: &str = "exam.db";

/// 解析最终使用的 DSN：留空时在可执行文件同目录创建 exam.db。
///
/// 规则：
/// - `dsn` 为空（或纯空白）→ `sqlite://<exe_dir>/exam.db`；
/// - `sqlite::memory:` / `sqlite://:memory:` → 原样返回；
/// - `sqlite://` 后接绝对路径（Unix `/...`、Windows `C:\...` / `C:/...` / `\\...`）→ 原样返回；
/// - 其它（相对 sqlite 路径、postgres / mysql URL 等）→ 原样返回，保持当前工作目录语义。
pub fn resolve_dsn(dsn: &str, exe_dir: &Path) -> String {
    let trimmed = dsn.trim();
    if trimmed.is_empty() {
        return format!("sqlite://{}", exe_dir.join(DEFAULT_DB_FILE).display());
    }

    // 绝对路径与 CWD 无关，原样使用；相对路径（如 sqlite://data/exam.db 里的
    // `data/exam.db`）保持既有语义，同样原样返回。
    if let Some(rest) = trimmed.strip_prefix("sqlite://") {
        if is_absolute_sqlite_path(rest) {
            return dsn.to_owned();
        }
    }

    dsn.to_owned()
}

/// 判断 `sqlite://` 之后的路径是否为绝对路径。
///
/// URL 形式里 `sqlite://data/exam.db` 的路径是相对路径 `data/exam.db`，
/// 不能因为多了两个斜杠就误判为绝对路径。
fn is_absolute_sqlite_path(rest: &str) -> bool {
    let path = rest.split('?').next().unwrap_or(rest);
    if path.starts_with(r"\\") {
        // Windows UNC 路径：\\server\share\exam.db
        return true;
    }
    let bytes = path.as_bytes();
    // Windows 盘符：C:\... 或 C:/...
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    // Unix：/opt/app/exam.db
    Path::new(path).is_absolute()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_dsn_uses_exe_dir() {
        assert_eq!(
            resolve_dsn("", Path::new("/opt/app")),
            "sqlite:///opt/app/exam.db"
        );
    }

    #[test]
    fn blank_dsn_uses_exe_dir() {
        assert_eq!(
            resolve_dsn("  \t\n", Path::new("/opt/app")),
            "sqlite:///opt/app/exam.db"
        );
    }

    #[test]
    fn memory_dsn_is_unchanged() {
        for dsn in ["sqlite::memory:", "sqlite://:memory:"] {
            assert_eq!(resolve_dsn(dsn, Path::new("/opt/app")), dsn);
        }
    }

    #[test]
    fn absolute_sqlite_path_is_unchanged() {
        let dsn = "sqlite:///abs/exam.db";
        assert_eq!(resolve_dsn(dsn, Path::new("/opt/app")), dsn);
    }

    #[test]
    fn windows_absolute_sqlite_path_is_unchanged() {
        for dsn in [
            "sqlite://C:/data/exam.db",
            r"sqlite://C:\data\exam.db",
            r"sqlite://\\server\share\exam.db",
        ] {
            assert_eq!(resolve_dsn(dsn, Path::new(r"C:\app")), dsn);
        }
    }

    #[test]
    fn relative_sqlite_path_keeps_cwd_semantics() {
        // `sqlite://data/exam.db` 的路径是相对的，不能当成绝对路径改写。
        let dsn = "sqlite://data/exam.db";
        assert_eq!(resolve_dsn(dsn, Path::new("/opt/app")), dsn);
    }

    #[test]
    fn non_sqlite_url_is_unchanged() {
        let dsn = "postgres://user:pass@h/db";
        assert_eq!(resolve_dsn(dsn, Path::new("/opt/app")), dsn);
    }
}
