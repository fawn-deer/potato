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
/// 租约锁的有效期，与存储层的判分锁 TTL 保持一致（来源：`potato_store::JOB_LOCK_TTL`）。
pub const DEFAULT_LEASE_TTL: Duration = potato_store::JOB_LOCK_TTL;
/// 租约续期间隔。
pub const DEFAULT_RENEW_INTERVAL: Duration = Duration::from_secs(20);
/// 默认（也是唯一）的租约锁名称；`job` CLI 与进程内调度器共用同一把锁。
pub const DEFAULT_LOCK_NAME: &str = "exam-ticker";

/// 单个阶段的结构化执行计数：逐条隔离，单条失败不影响其余条目。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StageReport {
    /// 成功处理的条数。
    pub ok: u64,
    /// 因前置条件不满足而跳过的条数。
    pub skipped: u64,
    /// 处理失败并已记录日志的条数。
    pub failed: u64,
}

impl StageReport {
    /// 累加另一份计数。
    pub fn merge(&mut self, other: Self) {
        self.ok += other.ok;
        self.skipped += other.skipped;
        self.failed += other.failed;
    }
}

/// 调度器依赖的业务动作。实现方负责条件更新。
#[async_trait]
pub trait JobContext: Send + Sync + 'static {
    /// 抢占租约锁，返回是否抢到。
    async fn acquire_lock(&self, key: &str, token: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 续期租约锁，锁被其它持有者占用时返回 `false`。
    async fn renew_lock(&self, key: &str, token: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 释放租约锁；键不存在或持有者不匹配时不报错。
    async fn release_lock(&self, key: &str, token: &[u8]) -> AppResult<()>;

    /// 推进到进入时间的考试状态，返回各条的成败计数。
    async fn advance_published(&self) -> AppResult<StageReport>;
    /// 结算超时的答卷，返回各条的成败计数。
    async fn settle_expired(&self) -> AppResult<StageReport>;
    /// 处理待判分的答卷，返回各条的成败计数。
    async fn score_pending(&self) -> AppResult<StageReport>;

    /// 执行期间的租约是否已丢失；实现方未提供时视为未丢失。
    fn lease_lost(&self) -> bool {
        false
    }

    /// 由调度器心跳在续期失败时调用，用于通知阶段循环尽快收尾。
    fn mark_lease_lost(&self) {}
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
    /// 状态推进阶段推进成功（真实受影响行数）的条数。
    pub advance_count: u64,
    /// 状态推进阶段失败并被逐条隔离的条数。
    pub advance_failed: u64,
    /// 超时结算阶段成功结算的条数。
    pub settle_count: u64,
    /// 超时结算阶段失败并被逐条隔离的条数。
    pub settle_failed: u64,
    /// 判分阶段成功判分的答卷数。
    pub score_count: u64,
    /// 判分阶段失败并被逐条隔离的答卷数。
    pub score_failed: u64,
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
                    // 续期失败：置位共享标志，让正在执行的阶段循环在下一次检查时收尾。
                    hb_lost.store(true, Ordering::SeqCst);
                    hb_ctx.mark_lease_lost();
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
        let advance = self.ctx.advance_published().await?;
        outcome.advance_count = advance.ok;
        outcome.advance_failed = advance.failed;
        check_lease!();
        let settle = self.ctx.settle_expired().await?;
        outcome.settle_count = settle.ok;
        outcome.settle_failed = settle.failed;
        check_lease!();
        let score = self.ctx.score_pending().await?;
        outcome.score_count = score.ok;
        outcome.score_failed = score.failed;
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
        lease_marked: AtomicBool,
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
        async fn acquire_lock(&self, _key: &str, _token: &[u8], _ttl: Duration) -> AppResult<bool> {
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
        async fn advance_published(&self) -> AppResult<StageReport> {
            self.log("advance");
            tokio::time::sleep(self.phase_delay).await;
            Ok(StageReport {
                ok: 1,
                ..Default::default()
            })
        }
        async fn settle_expired(&self) -> AppResult<StageReport> {
            self.log("settle");
            Ok(StageReport {
                ok: 2,
                ..Default::default()
            })
        }
        async fn score_pending(&self) -> AppResult<StageReport> {
            self.log("score");
            Ok(StageReport {
                ok: 3,
                failed: 1,
                ..Default::default()
            })
        }

        fn lease_lost(&self) -> bool {
            self.lease_marked.load(Ordering::SeqCst)
        }

        fn mark_lease_lost(&self) {
            self.lease_marked.store(true, Ordering::SeqCst);
        }
    }

    fn config(renew_interval: Duration) -> JobSchedulerConfig {
        JobSchedulerConfig {
            round_interval: Duration::from_secs(60),
            lease_ttl: Duration::from_secs(60),
            renew_interval,
            lock_name: DEFAULT_LOCK_NAME.to_owned(),
        }
    }

    #[tokio::test]
    async fn three_rounds_call_phases_in_order() {
        let ctx = Arc::new(MockContext::default());
        let scheduler = JobScheduler::with_config(ctx.clone(), config(Duration::from_secs(60)));
        for _ in 0..3 {
            let outcome = scheduler.run_once().await.unwrap();
            assert!(outcome.ran);
            assert!(!outcome.aborted);
            assert_eq!(outcome.advance_count, 1);
            assert_eq!(outcome.settle_count, 2);
            assert_eq!(outcome.score_count, 3);
            assert_eq!(outcome.score_failed, 1, "失败数与成功数分开计数");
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
        let scheduler = JobScheduler::with_config(ctx.clone(), config(Duration::from_millis(10)));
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
        assert!(ctx.lease_lost(), "心跳续期失败应通知上下文租约已丢失");
    }

    #[tokio::test]
    async fn lock_contention_skips_all_phases() {
        let ctx = Arc::new(MockContext::default());
        *ctx.acquire_ok.lock().unwrap() = Some(false);
        let scheduler = JobScheduler::with_config(ctx.clone(), config(Duration::from_secs(60)));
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
        let scheduler = JobScheduler::with_config(ctx.clone(), config(Duration::from_millis(10)));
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
        assert_eq!(DEFAULT_LEASE_TTL, potato_store::JOB_LOCK_TTL);
        assert_eq!(DEFAULT_RENEW_INTERVAL, Duration::from_secs(20));
        assert_eq!(job_lock_key(DEFAULT_LOCK_NAME), "job:lock:exam-ticker");
    }

    #[test]
    fn stage_report_merges_counts() {
        let mut report = StageReport {
            ok: 2,
            skipped: 1,
            failed: 0,
        };
        report.merge(StageReport {
            ok: 3,
            skipped: 0,
            failed: 4,
        });
        assert_eq!(
            report,
            StageReport {
                ok: 5,
                skipped: 1,
                failed: 4
            }
        );
        assert_eq!(
            StageReport::default(),
            StageReport {
                ok: 0,
                skipped: 0,
                failed: 0
            }
        );
    }

    #[test]
    fn lease_lost_defaults_to_false() {
        // 未提供实现的上下文默认认为自己从未丢失租约，阶段循环不会提前退出。
        struct Bare;
        #[async_trait]
        impl JobContext for Bare {
            async fn acquire_lock(&self, _k: &str, _t: &[u8], _d: Duration) -> AppResult<bool> {
                Ok(true)
            }
            async fn renew_lock(&self, _k: &str, _t: &[u8], _d: Duration) -> AppResult<bool> {
                Ok(true)
            }
            async fn release_lock(&self, _k: &str, _t: &[u8]) -> AppResult<()> {
                Ok(())
            }
            async fn advance_published(&self) -> AppResult<StageReport> {
                Ok(StageReport::default())
            }
            async fn settle_expired(&self) -> AppResult<StageReport> {
                Ok(StageReport::default())
            }
            async fn score_pending(&self) -> AppResult<StageReport> {
                Ok(StageReport::default())
            }
        }
        assert!(!Bare.lease_lost());
        Bare.mark_lease_lost();
        assert!(!Bare.lease_lost(), "默认 mark_lease_lost 不改变状态");
    }
}
