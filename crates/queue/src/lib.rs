//! 进程内异步判分队列（Spec §10 阶段 C 兜底的输入源）。
//!
//! `enqueue` 使用 `try_send`：非阻塞、队列满则丢弃并计数（丢弃项由 ticker
//! 的「判分兜底」阶段扫描 `submitted` 答卷补做）。队列项只保存内部答卷 id。

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use tokio::sync::{mpsc, Mutex};

/// 默认容量，足够吸收一次阅卷高峰；超出即丢弃并由兜底阶段补判。
pub const DEFAULT_QUEUE_CAPACITY: usize = 1024;

/// 判分队列句柄。可 clone，跨任务共享发送端；接收端由 `drain()` / `spawn_worker()` 取走。
#[derive(Debug)]
pub struct ScoreQueue {
    tx: mpsc::Sender<i64>,
    rx: Arc<Mutex<Option<mpsc::Receiver<i64>>>>,
    dropped: Arc<AtomicU64>,
    in_queue: Arc<AtomicUsize>,
}

impl Clone for ScoreQueue {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            rx: self.rx.clone(),
            dropped: self.dropped.clone(),
            in_queue: self.in_queue.clone(),
        }
    }
}

impl Default for ScoreQueue {
    fn default() -> Self {
        Self::new(DEFAULT_QUEUE_CAPACITY)
    }
}

/// 从 `drain()` 取得的接收端封装；`recv()` 成功后会同步减少队列计数。
pub struct ScoreReceiver {
    rx: mpsc::Receiver<i64>,
    in_queue: Arc<AtomicUsize>,
}

impl ScoreReceiver {
    pub async fn recv(&mut self) -> Option<i64> {
        let item = self.rx.recv().await;
        if item.is_some() {
            self.in_queue.fetch_sub(1, Ordering::SeqCst);
        }
        item
    }

    /// 直接访问底层 receiver（例如 `try_recv`），调用方需自行维护计数。
    pub fn into_inner(self) -> mpsc::Receiver<i64> {
        self.rx
    }
}

impl ScoreQueue {
    pub fn new(capacity: usize) -> Self {
        let (tx, rx) = mpsc::channel(capacity.max(1));
        Self {
            tx,
            rx: Arc::new(Mutex::new(Some(rx))),
            dropped: Arc::new(AtomicU64::new(0)),
            in_queue: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// 入队：永不阻塞。满时（或接收端已关闭）丢弃并返回 `false`，同时累加丢弃计数。
    pub fn enqueue(&self, sheet_id: i64) -> bool {
        match self.tx.try_send(sheet_id) {
            Ok(()) => {
                self.in_queue.fetch_add(1, Ordering::SeqCst);
                true
            }
            Err(mpsc::error::TrySendError::Full(_) | mpsc::error::TrySendError::Closed(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    /// 当前排队中的条目数（不含正在消费的）。
    pub fn len(&self) -> usize {
        self.in_queue.load(Ordering::SeqCst)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn capacity(&self) -> usize {
        self.tx.capacity()
    }

    /// 因队列满（或关闭）而丢弃的条目数。
    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// 取出接收端；只能取一次，之后所有 clone 的 `drain()` 都返回 `None`。
    pub async fn drain(&self) -> Option<ScoreReceiver> {
        self.rx.lock().await.take().map(|rx| ScoreReceiver {
            rx,
            in_queue: self.in_queue.clone(),
        })
    }

    /// 启动一个后台 worker 消费队列，逐条交给 `handler` 处理。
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
        assert!(!q.enqueue(12), "third enqueue must drop on full queue");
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
        assert!(q.drain().await.is_none(), "receiver can only be taken once");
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
}
