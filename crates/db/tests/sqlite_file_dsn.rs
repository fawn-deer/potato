//! SQLite 文件型 DSN 连接行为测试。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use potato_db::{DbConn, RunMode};

static SEQ: AtomicUsize = AtomicUsize::new(0);
/// cwd 是进程级全局状态，切目录的测试必须互斥；用 async 锁以便跨 await 持有。
static CWD_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 进程内唯一临时目录，析构时清理。
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "potato-db-{tag}-{}-{nanos}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// 切换工作目录并在析构时恢复。
struct CwdGuard {
    original: PathBuf,
}

impl CwdGuard {
    fn switch_to(path: &std::path::Path) -> Self {
        let original = std::env::current_dir().unwrap();
        std::env::set_current_dir(path).unwrap();
        Self { original }
    }
}

impl Drop for CwdGuard {
    fn drop(&mut self) {
        std::env::set_current_dir(&self.original).unwrap();
    }
}

#[tokio::test]
async fn file_dsn_creates_missing_database() {
    let dir = TempDir::new("file");
    let db_path = dir.path().join("missing.db");
    let dsn = format!("sqlite://{}", db_path.display());

    let conn = DbConn::connect_with_mode(RunMode::Standalone, &dsn, false, true)
        .await
        .expect("开关开启时文件型 DSN 应能连接不存在的文件");
    assert!(db_path.exists(), "连接后数据库文件应被创建");

    drop(conn);
}

#[tokio::test]
async fn create_if_missing_false_rejects_missing_database() {
    let dir = TempDir::new("no-create");
    let db_path = dir.path().join("absent.db");
    let dsn = format!("sqlite://{}", db_path.display());

    let err = DbConn::connect_with_mode(RunMode::Standalone, &dsn, false, false)
        .await
        .expect_err("开关关闭时不存在的文件应连接失败");
    assert!(
        err.to_string().contains("code: 14")
            || err.to_string().contains("unable to open database file"),
        "错误应来自 SQLite 文件打开阶段"
    );
    assert!(!db_path.exists(), "开关关闭时不应创建数据库文件");
}

#[tokio::test]
async fn create_if_missing_false_opens_existing_database() {
    let dir = TempDir::new("existing");
    let db_path = dir.path().join("existing.db");
    std::fs::File::create(&db_path).unwrap();
    let dsn = format!("sqlite://{}", db_path.display());

    let conn = DbConn::connect_with_mode(RunMode::Standalone, &dsn, false, false)
        .await
        .expect("开关关闭时仍应能打开已存在的数据库文件");
    conn.ping().await.expect("已存在的库应能执行 SELECT 1");
}

#[tokio::test]
async fn relative_dsn_creates_parent_dir() {
    let _guard = CWD_LOCK.lock().await;
    let dir = TempDir::new("relative");
    let _cwd = CwdGuard::switch_to(dir.path());

    let dsn = "sqlite://data/nested/exam.db";
    let conn = DbConn::connect_with_mode(RunMode::Standalone, dsn, false, true)
        .await
        .expect("相对路径 DSN 应能连接");
    let db_path = dir.path().join("data/nested/exam.db");
    assert!(db_path.is_file(), "相对路径的父目录与文件应被创建");

    drop(conn);
}

#[tokio::test]
async fn memory_dsn_ignores_create_if_missing() {
    for create in [false, true] {
        let conn = DbConn::connect_with_mode(RunMode::Standalone, "sqlite::memory:", false, create)
            .await
            .expect("内存 DSN 应能连接");
        conn.ping().await.expect("内存库应能执行 SELECT 1");
    }
}

#[tokio::test]
async fn non_sqlite_dsn_ignores_create_if_missing() {
    for dsn in ["postgres://%", "mysql://%"] {
        for create in [false, true] {
            let err = DbConn::connect_with_mode(RunMode::Standalone, dsn, false, create)
                .await
                .expect_err("非法 DSN 应连接失败");
            assert!(
                !err.to_string().contains("unable to open database file"),
                "非 SQLite DSN 不应触发文件创建逻辑"
            );
        }
    }
}
