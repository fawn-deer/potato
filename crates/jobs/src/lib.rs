//! 后台任务调度逻辑（Spec §10）。
//!
//! 本 crate 只负责「何时做、是否持有租约、失败如何中止」，不直接连接数据库。
//! 具体写入（状态推进 / 超时结算 / 判分兜底）由 [`JobContext`] 的实现完成；
//! 实现方必须对所有写操作使用条件更新（仅当状态仍为预期值才写），
//! 使重复执行幂等：
//!
//! - A 状态推进：`UPDATE exam SET status=ongoing WHERE id=? AND status=published AND now>=earliest_enter_at`
//! - B 超时结算：`UPDATE answer_sheet SET status=submitted, submit_type=timeout
//!   WHERE id=? AND status=in_progress AND started_at+duration < now`
//! - C 判分兜底：扫描 `status=submitted` 且未入队/未判分的答卷，判分；`score_failed` 不自动重试。
//!
//! 租约锁：每轮开始前 `set_nx`（TTL 60s），执行期间每 20s 续期（`renew_if_equal`），
//! 任一续期失败（返回 false 或报错）立即中止本轮，不再执行后续阶段。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use potato_core::error::AppResult;
use potato_store::job_lock_key;
use tokio::task::JoinHandle;

/// 默认每轮间隔 60s。
pub const DEFAULT_ROUND_INTERVAL: Duration = Duration::from_secs(60);
/// 默认租约 TTL 60s，与 Spec §10 一致。
pub const DEFAULT_LEASE_TTL: Duration = Duration::from_secs(60);
/// 默认每 20s 续期一次。
pub const DEFAULT_RENEW_INTERVAL: Duration = Duration::from_secs(20);
/// 默认整轮租约锁名称；键由 `potato_store::job_lock_key` 构造。
pub const DEFAULT_LOCK_NAME: &str = "exam-ticker";
/// Spec §7/§10 中的按阶段锁名（如需拆分阶段锁可直接使用）。
pub const LOCK_NAME_ADVANCE: &str = "advance-exam";
pub const LOCK_NAME_SETTLE: &str = "settle-expired";

/// 调度器依赖的业务动作。实现方负责条件更新，本 trait 只声明语义。
#[async_trait]
pub trait JobContext: Send + Sync + 'static {
    /// 抢租约：`set_nx(key, token, ttl)`，返回是否抢到。
    async fn acquire_lock(&self, key: &str, token: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 续租：`renew_if_equal(key, token, ttl)`，值不等（锁被别人抢走）时返回 false。
    async fn renew_lock(&self, key: &str, token: &[u8], ttl: Duration) -> AppResult<bool>;
    /// 释放租约：`del_if_equal(key, token)`，幂等。
    async fn release_lock(&self, key: &str, token: &[u8]) -> AppResult<()>;

    /// A：published 且已到进入时间 → ongoing。返回受影响行数。
    async fn advance_published(&self) -> AppResult<u64>;
    /// B：in_progress 且超时 → submitted(submit_type=timeout)。返回受影响行数。
    async fn settle_expired(&self) -> AppResult<u64>;
    /// C：submitted 的答卷判分兜底（跳过已入队/已判分的）。返回处理数量。
    async fn score_pending(&self) -> AppResult<u64>;
}

#[derive(Debug, Clone)]
pub struct JobSchedulerConfig {
    pub round_interval: Duration,
    pub lease_ttl: Duration,
    pub renew_interval: Duration,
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

/// 一轮执行的结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoundOutcome {
    /// 是否拿到锁并进入执行阶段。
    pub ran: bool,
    /// 是否因锁续期失败而中止（可能已执行部分阶段）。
    pub aborted: bool,
    pub advance_count: u64,
    pub settle_count: u64,
    pub score_count: u64,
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

/// 租约守卫：后台心跳在 `renew_interval` 到期时续期；失败则置 `lost` 标志，
/// 调度器在每个阶段前后检查该标志以立即中止本轮。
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

/// 60s ticker 调度器。
pub struct JobScheduler<C: JobContext> {
    ctx: Arc<C>,
    config: JobSchedulerConfig,
}

impl<C: JobContext> JobScheduler<C> {
    pub fn new(ctx: Arc<C>) -> Self {
        Self::with_config(ctx, JobSchedulerConfig::default())
    }

    pub fn with_config(ctx: Arc<C>, config: JobSchedulerConfig) -> Self {
        Self { ctx, config }
    }

    pub fn config(&self) -> &JobSchedulerConfig {
        &self.config
    }

    /// 常驻循环：每轮结束后等待 `round_interval`，单轮错误只记录日志、不退出进程。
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

    /// 在后台 spawn 常驻循环，返回任务句柄（便于 api 层在 shutdown 时 abort）。
    pub fn spawn(self) -> JoinHandle<()> {
        tokio::spawn(async move { self.run_forever().await })
    }

    /// 执行一轮：抢锁 → A → B → C → 释放锁。
    /// 锁被占用时返回 `ran=false`；续期失败时在下一个阶段检查点中止。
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

        // 每个阶段前后都检查租约；续期失败立即中止本轮，后续阶段不再执行。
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

    /// 手写 mock context：记录调用顺序，可配置抢锁结果、续期结果与阶段耗时。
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

    fn config(renew_interval: Duration, phase_delay: Duration) -> JobSchedulerConfig {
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
        let scheduler = JobScheduler::with_config(ctx.clone(), config(Duration::from_secs(60), Duration::ZERO));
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
            config(Duration::from_millis(10), Duration::from_millis(60)),
        );
        let outcome = scheduler.run_once().await.unwrap();
        assert!(outcome.ran);
        assert!(outcome.aborted, "renew failure must abort the round");
        assert_eq!(outcome.advance_count, 1);
        assert_eq!(outcome.settle_count, 0, "settle must not run after lease lost");
        assert_eq!(outcome.score_count, 0, "score must not run after lease lost");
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
        let scheduler = JobScheduler::with_config(ctx.clone(), config(Duration::from_secs(60), Duration::ZERO));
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
        let scheduler = JobScheduler::with_config(
            ctx.clone(),
            config(Duration::from_millis(10), Duration::from_millis(40)),
        );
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
