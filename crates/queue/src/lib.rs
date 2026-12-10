//! 进程内判分队列。入队操作不等待，队列满或接收端关闭时丢弃条目并计数。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tokio::sync::{mpsc, Mutex};

/// 队列容量上限。
pub const DEFAULT_QUEUE_CAPACITY: usize = 1024;

/// 队列统计快照，供可观测性读取。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QueueStats {
    /// 当前排队等待消费的条目数。
    pub len: usize,
    /// 构造时指定的队列容量。
    pub capacity: usize,
    /// 累计丢弃的条目数。
    pub dropped: u64,
    /// 接收端是否已关闭（已 `drain` 并丢弃，或 worker 已退出）。
    pub closed: bool,
}

/// 判分队列句柄。可克隆，所有克隆共享同一条目流与计数器。
#[derive(Debug)]
pub struct ScoreQueue {
    /// 发送端，供 `enqueue` / `try_enqueue` 使用。
    tx: mpsc::Sender<i64>,
    /// 接收端占位，供 `drain` 或 `spawn_worker` 取走一次。
    rx: Arc<Mutex<Option<mpsc::Receiver<i64>>>>,
    /// 因队列满或接收端关闭而丢弃的条目数。
    dropped: Arc<AtomicU64>,
}

impl Clone for ScoreQueue {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            rx: self.rx.clone(),
            dropped: self.dropped.clone(),
        }
    }
}

impl Default for ScoreQueue {
    fn default() -> Self {
        Self::new(DEFAULT_QUEUE_CAPACITY)
    }
}

/// 从队列取出的接收端。
pub struct ScoreReceiver {
    /// 底层通道接收端。
    rx: mpsc::Receiver<i64>,
}

impl ScoreReceiver {
    /// 等待并取出下一条答卷 id。
    pub async fn recv(&mut self) -> Option<i64> {
        self.rx.recv().await
    }

    /// 取得底层接收端。
    pub fn into_inner(self) -> mpsc::Receiver<i64> {
        self.rx
    }
}

impl ScoreQueue {
    /// 构造指定容量的队列。容量小于 1 时按 1 处理。
    pub fn new(capacity: usize) -> Self {
        let (tx, rx) = mpsc::channel(capacity.max(1));
        Self {
            tx,
            rx: Arc::new(Mutex::new(Some(rx))),
            dropped: Arc::new(AtomicU64::new(0)),
        }
    }

    /// 尝试入队，不阻塞。成功返回 `true`；队列满或接收端关闭时递增丢弃计数并返回 `false`。
    ///
    /// 调用方可以据此判断条目是否真的进入了队列，避免在丢弃时错误保留去重标记。
    pub fn try_enqueue(&self, sheet_id: i64) -> bool {
        match self.tx.try_send(sheet_id) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_) | mpsc::error::TrySendError::Closed(_)) => {
                // 只在条目确实被丢弃时计数，`try_send` 的错误恰好对应一次丢弃。
                self.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    /// 尝试入队，不阻塞；返回值表示是否入队成功。
    ///
    /// 保留原签名供既有调用点使用，内部委托 [`try_enqueue`](Self::try_enqueue)。
    pub fn enqueue(&self, sheet_id: i64) -> bool {
        self.try_enqueue(sheet_id)
    }

    /// 返回当前排队条目数。
    pub fn len(&self) -> usize {
        self.tx
            .max_capacity()
            .saturating_sub(self.tx.capacity())
    }

    /// 队列是否为空。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 返回队列容量（构造时指定的容量）。
    pub fn capacity(&self) -> usize {
        self.tx.max_capacity()
    }

    /// 返回累计被丢弃的条目数。
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// 返回累计被丢弃的条目数（[`dropped`](Self::dropped) 的旧名，保留兼容）。
    pub fn dropped_count(&self) -> u64 {
        self.dropped()
    }

    /// 返回当前队列统计快照。
    pub fn stats(&self) -> QueueStats {
        QueueStats {
            len: self.len(),
            capacity: self.capacity(),
            dropped: self.dropped(),
            closed: self.tx.is_closed(),
        }
    }

    /// 取出接收端；只能取一次。
    pub async fn drain(&self) -> Option<ScoreReceiver> {
        self.rx.lock().await.take().map(|rx| ScoreReceiver { rx })
    }

    /// 启动后台 worker，逐条把答卷 id 交给处理函数。
    pub async fn spawn_worker<F, Fut>(&self, handler: F)
    where
        F: Fn(i64) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        if let Some(mut rx) = self.drain().await {
            tokio::spawn(async move {
                while let Some(id) = rx.recv().await {
                    handler(id).await;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn enqueue_and_len() {
        let q = ScoreQueue::new(4);
        let mut rx = q.drain().await.unwrap();
        assert!(q.is_empty());
        assert!(q.enqueue(1));
        assert!(q.enqueue(2));
        assert_eq!(q.len(), 2);
        assert_eq!(rx.recv().await, Some(1));
        assert_eq!(rx.recv().await, Some(2));
        assert!(q.is_empty());
    }

    #[tokio::test]
    async fn full_queue_drops_and_counts() {
        let q = ScoreQueue::new(2);
        let mut rx = q.drain().await.unwrap();
        assert!(q.enqueue(10));
        assert!(q.enqueue(11));
        assert!(!q.enqueue(12));
        assert!(!q.enqueue(13));
        assert_eq!(q.len(), 2);
        assert_eq!(q.dropped_count(), 2);
        assert_eq!(rx.recv().await, Some(10));
        assert_eq!(rx.recv().await, Some(11));
    }

    #[tokio::test]
    async fn clones_share_receiver_and_dropped_counter() {
        let q = ScoreQueue::new(1);
        let clone = q.clone();
        let _rx = clone.drain().await.unwrap();
        assert!(q.drain().await.is_none());
        assert!(q.enqueue(1));
        assert!(!clone.enqueue(2));
        assert_eq!(q.dropped_count(), 1);
        assert_eq!(clone.dropped_count(), 1);
    }

    #[tokio::test]
    async fn spawn_worker_consumes_all() {
        let q = ScoreQueue::new(8);
        let (done_tx, mut done_rx) = mpsc::channel(8);
        q.spawn_worker(move |id| {
            let done = done_tx.clone();
            async move {
                let _ = done.send(id).await;
            }
        })
        .await;
        for id in 1..=3 {
            assert!(q.enqueue(id));
        }
        let mut got = Vec::new();
        for _ in 0..3 {
            got.push(done_rx.recv().await.unwrap());
        }
        got.sort_unstable();
        assert_eq!(got, vec![1, 2, 3]);
        assert_eq!(q.len(), 0);
    }

    #[tokio::test]
    async fn try_enqueue_counts_drop_once_and_reports_stats() {
        let q = ScoreQueue::new(1);
        let _rx = q.drain().await.unwrap();

        assert!(q.try_enqueue(1));
        assert!(!q.try_enqueue(2), "队列已满时第二次入队应失败");

        let stats = q.stats();
        assert_eq!(stats.len, 1);
        assert_eq!(stats.capacity, 1);
        assert_eq!(stats.dropped, 1, "每次真正丢弃只计一次");
        assert!(!stats.closed);
    }

    #[tokio::test]
    async fn dropout_is_not_double_counted() {
        let q = ScoreQueue::new(1);
        let _rx = q.drain().await.unwrap();

        assert!(q.enqueue(1));
        assert!(!q.enqueue(2));
        assert!(!q.try_enqueue(3));

        assert_eq!(q.dropped(), 2);
        assert_eq!(q.stats().dropped, 2);
    }

    #[tokio::test]
    async fn drain_then_drop_receiver_closes_stats() {
        let q = ScoreQueue::new(2);
        let rx = q.drain().await.unwrap();
        drop(rx);

        assert!(q.stats().closed, "接收端丢弃后队列应视为关闭");
        assert!(!q.try_enqueue(1));
        assert_eq!(q.stats().dropped, 1);
    }
}
