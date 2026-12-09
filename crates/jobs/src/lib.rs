//! 后台任务调度器。调度器决定何时执行、是否持有租约以及失败如何中止；
//! 具体写入由 `JobContext` 的实现完成，写入时使用条件更新以保证重复执行无副作用。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use potato_core::error::AppResult;
use potato_store::job_lock_key;
use tokio::task::JoinHandle;

/// 每轮调度的间隔。
pub const DEFAULT_ROUND_INTERVAL: Duration = Duration::from_secs(60);
/// 租约锁的有效期。
pub const DEFAULT_LEASE_TTL: Duration = Duration::from_secs(60);
/// 租约续期间隔。
pub const DEFAULT_RENEW_INTERVAL: Duration = Duration::from_secs(20);
/// 默认租约锁名称。
pub const DEFAULT_LOCK_NAME: &str = "exam-ticker";
/// 状态推进阶段使用的锁名称。
pub const LOCK_NAME_ADVANCE: &str = "advance-exam";
/// 超时结算阶段使用的锁名称。
pub const LOCK_NAME_SETTLE: &str = "settle-expired";

/// 调度器依赖的业务动作。实现方负责条件更新。
#[async_trait]
pub trait JobContext: Send + Sync + 'static {
    /// 抢占租约锁，返回是否抢到。
    async fn acquire_lock(&self, key: &str, token: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 续期租约锁，锁被其它持有者占用时返回 `false`。
    async fn renew_lock(&self, key: &str, token: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 释放租约锁；键不存在或持有者不匹配时不报错。
    async fn release_lock(&self, key: &str, token: &[u8]) -> AppResult<()>;

    /// 推进到进入时间的考试状态，返回受影响行数。
    async fn advance_published(&self) -> AppResult<u64>;
    /// 结算超时的答卷，返回受影响行数。
    async fn settle_expired(&self) -> AppResult<u64>;
    /// 处理待判分的答卷，返回处理数量。
    async fn score_pending(&self) -> AppResult<u64>;
}

/// 调度器配置。
#[derive(Debug, Clone)]
pub struct JobSchedulerConfig {
    /// 两轮调度之间的等待时间。
    pub round_interval: Duration,
    /// 租约锁的有效期。
    pub lease_ttl: Duration,
    /// 两次续期之间的等待时间。
    pub renew_interval: Duration,
    /// 租约锁名称，用于构造锁键。
    pub lock_name: String,
}

impl Default for JobSchedulerConfig {
    fn default() -> Self {
        Self {
            round_interval: DEFAULT_ROUND_INTERVAL,
            lease_ttl: DEFAULT_LEASE_TTL,
            renew_interval: DEFAULT_RENEW_INTERVAL,
            lock_name: DEFAULT_LOCK_NAME.to_owned(),
        }
    }
}

/// 一轮调度的执行结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoundOutcome {
    /// 本轮是否抢到锁并进入执行阶段。
    pub ran: bool,
    /// 本轮是否因租约续期失败而中止。
    pub aborted: bool,
    /// 状态推进阶段受影响的行数。
    pub advance_count: u64,
    /// 超时结算阶段受影响的行数。
    pub settle_count: u64,
    /// 判分阶段处理的答卷数。
    pub score_count: u64,
    /// 本轮开始执行的时刻；未抢到锁时为 `None`。
    pub started_at: Option<DateTime<Utc>>,
}

impl RoundOutcome {
    fn skipped() -> Self {
        Self::default()
    }
}

fn new_token() -> Vec<u8> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let now = Utc::now().timestamp_nanos_opt().unwrap_or_default();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{now}:{}:{seq}", std::process::id()).into_bytes()
}

struct Lease<C: JobContext> {
    ctx: Arc<C>,
    key: String,
    token: Vec<u8>,
    lost: Arc<AtomicBool>,
    heartbeat: Option<JoinHandle<()>>,
}

impl<C: JobContext> Lease<C> {
    async fn acquire(
        ctx: Arc<C>,
        key: String,
        token: Vec<u8>,
        ttl: Duration,
        renew_interval: Duration,
    ) -> AppResult<Option<Self>> {
        if !ctx.acquire_lock(&key, &token, ttl).await? {
            return Ok(None);
        }
        let lost = Arc::new(AtomicBool::new(false));
        let hb_lost = lost.clone();
        let hb_ctx = ctx.clone();
        let hb_key = key.clone();
        let hb_token = token.clone();
        let heartbeat = tokio::spawn(async move {
            loop {
                tokio::time::sleep(renew_interval).await;
                let ok = matches!(hb_ctx.renew_lock(&hb_key, &hb_token, ttl).await, Ok(true));
                if !ok {
                    hb_lost.store(true, Ordering::SeqCst);
                    break;
                }
            }
        });
        Ok(Some(Self {
            ctx,
            key,
            token,
            lost,
            heartbeat: Some(heartbeat),
        }))
    }

    fn lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst)
    }

    async fn release(mut self) {
        if let Some(h) = self.heartbeat.take() {
            h.abort();
        }
        let _ = self.ctx.release_lock(&self.key, &self.token).await;
    }
}

/// 周期执行的任务调度器。
pub struct JobScheduler<C: JobContext> {
    ctx: Arc<C>,
    config: JobSchedulerConfig,
}

impl<C: JobContext> JobScheduler<C> {
    /// 使用默认配置构造调度器。
    pub fn new(ctx: Arc<C>) -> Self {
        Self::with_config(ctx, JobSchedulerConfig::default())
    }

    /// 使用指定配置构造调度器。
    pub fn with_config(ctx: Arc<C>, config: JobSchedulerConfig) -> Self {
        Self { ctx, config }
    }

    /// 返回当前配置。
    pub fn config(&self) -> &JobSchedulerConfig {
        &self.config
    }

    /// 常驻循环：执行一轮后等待配置的间隔；单轮错误只记录日志。
    pub async fn run_forever(&self) {
        loop {
            match self.run_once().await {
                Ok(outcome) if outcome.aborted => {
                    tracing::warn!(?outcome, "job round aborted: lease lost");
                }
                Ok(outcome) if !outcome.ran => {
                    tracing::debug!("job round skipped: lock held by another worker");
                }
                Ok(outcome) => tracing::info!(?outcome, "job round finished"),
                Err(err) => tracing::error!(?err, "job round failed"),
            }
            tokio::time::sleep(self.config.round_interval).await;
        }
    }

    /// 在后台任务中启动常驻循环。
    pub fn spawn(self) -> JoinHandle<()> {
        tokio::spawn(async move { self.run_forever().await })
    }

    /// 执行一轮：抢占租约锁，依次执行状态推进、超时结算、判分处理，最后释放锁。
    pub async fn run_once(&self) -> AppResult<RoundOutcome> {
        let key = job_lock_key(&self.config.lock_name);
        let token = new_token();
        let lease = match Lease::acquire(
            self.ctx.clone(),
            key,
            token,
            self.config.lease_ttl,
            self.config.renew_interval,
        )
        .await?
        {
            Some(lease) => lease,
            None => return Ok(RoundOutcome::skipped()),
        };

        let mut outcome = RoundOutcome {
            ran: true,
            started_at: Some(Utc::now()),
            ..Default::default()
        };

        macro_rules! check_lease {
            () => {
                if lease.lost() {
                    outcome.aborted = true;
                    lease.release().await;
                    return Ok(outcome);
                }
            };
        }

        check_lease!();
        outcome.advance_count = self.ctx.advance_published().await?;
        check_lease!();
        outcome.settle_count = self.ctx.settle_expired().await?;
        check_lease!();
        outcome.score_count = self.ctx.score_pending().await?;
        check_lease!();

        lease.release().await;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MockContext {
        events: Mutex<Vec<String>>,
        acquire_ok: Mutex<Option<bool>>,
        renew_ok: Mutex<Option<bool>>,
        phase_delay: Duration,
    }

    impl MockContext {
        fn log(&self, event: &str) {
            self.events.lock().unwrap().push(event.to_owned());
        }
        fn events(&self) -> Vec<String> {
            self.events.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl JobContext for MockContext {
        async fn acquire_lock(
            &self,
            _key: &str,
            _token: &[u8],
            _ttl: Duration,
        ) -> AppResult<bool> {
            self.log("acquire");
            Ok(self.acquire_ok.lock().unwrap().unwrap_or(true))
        }
        async fn renew_lock(&self, _key: &str, _token: &[u8], _ttl: Duration) -> AppResult<bool> {
            let ok = self.renew_ok.lock().unwrap().unwrap_or(true);
            self.log(if ok { "renew" } else { "renew_fail" });
            Ok(ok)
        }
        async fn release_lock(&self, _key: &str, _token: &[u8]) -> AppResult<()> {
            self.log("release");
            Ok(())
        }
        async fn advance_published(&self) -> AppResult<u64> {
            self.log("advance");
            tokio::time::sleep(self.phase_delay).await;
            Ok(1)
        }
        async fn settle_expired(&self) -> AppResult<u64> {
            self.log("settle");
            Ok(2)
        }
        async fn score_pending(&self) -> AppResult<u64> {
            self.log("score");
            Ok(3)
        }
    }

    fn config(renew_interval: Duration) -> JobSchedulerConfig {
        JobSchedulerConfig {
            round_interval: Duration::from_secs(60),
            lease_ttl: Duration::from_secs(60),
            renew_interval,
            lock_name: "advance-exam".to_owned(),
        }
    }

    #[tokio::test]
    async fn three_rounds_call_phases_in_order() {
        let ctx = Arc::new(MockContext::default());
        let scheduler =
            JobScheduler::with_config(ctx.clone(), config(Duration::from_secs(60)));
        for _ in 0..3 {
            let outcome = scheduler.run_once().await.unwrap();
            assert!(outcome.ran);
            assert!(!outcome.aborted);
            assert_eq!(outcome.advance_count, 1);
            assert_eq!(outcome.settle_count, 2);
            assert_eq!(outcome.score_count, 3);
        }
        assert_eq!(
            ctx.events(),
            ["acquire", "advance", "settle", "score", "release"].repeat(3)
        );
    }

    #[tokio::test]
    async fn renew_failure_aborts_round_before_later_phases() {
        let ctx = Arc::new(MockContext {
            phase_delay: Duration::from_millis(60),
            ..Default::default()
        });
        *ctx.renew_ok.lock().unwrap() = Some(false);
        let scheduler = JobScheduler::with_config(
            ctx.clone(),
            config(Duration::from_millis(10)),
        );
        let outcome = scheduler.run_once().await.unwrap();
        assert!(outcome.ran);
        assert!(outcome.aborted);
        assert_eq!(outcome.advance_count, 1);
        assert_eq!(outcome.settle_count, 0);
        assert_eq!(outcome.score_count, 0);
        let events = ctx.events();
        assert!(events.contains(&"renew_fail".to_owned()));
        assert!(events.contains(&"release".to_owned()));
        assert!(!events.contains(&"settle".to_owned()));
        assert!(!events.contains(&"score".to_owned()));
    }

    #[tokio::test]
    async fn lock_contention_skips_all_phases() {
        let ctx = Arc::new(MockContext::default());
        *ctx.acquire_ok.lock().unwrap() = Some(false);
        let scheduler =
            JobScheduler::with_config(ctx.clone(), config(Duration::from_secs(60)));
        let outcome = scheduler.run_once().await.unwrap();
        assert!(!outcome.ran);
        assert!(!outcome.aborted);
        assert_eq!(ctx.events(), vec!["acquire".to_owned()]);
    }

    #[tokio::test]
    async fn successful_renewal_keeps_round_going() {
        let ctx = Arc::new(MockContext {
            phase_delay: Duration::from_millis(40),
            ..Default::default()
        });
        let scheduler =
            JobScheduler::with_config(ctx.clone(), config(Duration::from_millis(10)));
        let outcome = scheduler.run_once().await.unwrap();
        assert!(outcome.ran);
        assert!(!outcome.aborted);
        assert_eq!(outcome.settle_count, 2);
        assert_eq!(outcome.score_count, 3);
        assert!(ctx.events().contains(&"renew".to_owned()));
    }

    #[test]
    fn key_helpers_and_defaults() {
        assert_eq!(job_lock_key("exam-ticker"), "job:lock:exam-ticker");
        assert_eq!(DEFAULT_ROUND_INTERVAL, Duration::from_secs(60));
        assert_eq!(DEFAULT_LEASE_TTL, Duration::from_secs(60));
        assert_eq!(DEFAULT_RENEW_INTERVAL, Duration::from_secs(20));
    }
}
