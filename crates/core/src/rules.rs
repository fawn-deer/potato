//! 考试时间窗与状态机（Spec §5.4 / §8.3 / §8.5）。

use chrono::{DateTime, Utc};

use crate::error::{AppError, AppResult};

/// 考试状态，与 Spec §5.4 / `exam.status` 对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ExamStatus {
    Draft = 0,
    Published = 1,
    Ongoing = 2,
    Ended = 3,
    PendingGrading = 4,
    Graded = 5,
}

/// 状态数值码，与 DDL / 前端约定一致。
pub fn code(s: &ExamStatus) -> i32 {
    *s as i32
}

/// 校验 `now ∈ [earliest, latest]`（闭区间）。越界返回状态冲突错误。
pub fn can_enter(
    now: &DateTime<Utc>,
    earliest: &DateTime<Utc>,
    latest: &DateTime<Utc>,
) -> AppResult<()> {
    if now < earliest {
        return Err(AppError::Conflict(format!(
            "考试尚未到进入时间: {}",
            earliest.to_rfc3339()
        )));
    }
    if now > latest {
        return Err(AppError::Conflict(format!(
            "已过最晚进入时间: {}",
            latest.to_rfc3339()
        )));
    }
    Ok(())
}

/// 剩余秒数 = `duration_minutes * 60 - (now - started_at)`，最小 0；
/// 同时对异常时钟（now 早于 started_at）封顶为完整时长，避免延长考试。
pub fn remaining_seconds(
    duration_minutes: i64,
    started_at: &DateTime<Utc>,
    now: &DateTime<Utc>,
) -> i64 {
    let total = duration_minutes.max(0) * 60;
    let elapsed = (now.to_owned() - *started_at).num_seconds();
    (total - elapsed).clamp(0, total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn dt(s: &str) -> DateTime<Utc> {
        format!("{}Z", s)
            .parse::<DateTime<Utc>>()
            .expect("valid test datetime")
    }

    #[test]
    fn status_codes_match_spec() {
        // Spec §5.4 状态机数值
        assert_eq!(code(&ExamStatus::Draft), 0);
        assert_eq!(code(&ExamStatus::Published), 1);
        assert_eq!(code(&ExamStatus::Ongoing), 2);
        assert_eq!(code(&ExamStatus::Ended), 3);
        assert_eq!(code(&ExamStatus::PendingGrading), 4);
        assert_eq!(code(&ExamStatus::Graded), 5);
    }

    #[test]
    fn can_enter_time_window_inclusive() {
        // Spec §8.3 时间窗校验
        let earliest = dt("2026-12-09 09:00:00");
        let latest = dt("2026-12-09 09:30:00");
        assert!(can_enter(&earliest, &earliest, &latest).is_ok());
        assert!(can_enter(&latest, &earliest, &latest).is_ok());
        assert!(can_enter(
            &dt("2026-12-09 09:15:00"),
            &earliest,
            &latest
        )
        .is_ok());
    }

    #[test]
    fn can_enter_before_or_after_is_error() {
        // Spec §14 坏路径 10：未到时间 / 已结束场次不可进入
        let earliest = dt("2026-12-09 09:00:00");
        let latest = dt("2026-12-09 09:30:00");
        assert!(can_enter(
            &dt("2026-12-09 08:59:59"),
            &earliest,
            &latest
        )
        .is_err());
        assert!(can_enter(
            &dt("2026-12-09 09:30:01"),
            &earliest,
            &latest
        )
        .is_err());
    }

    #[test]
    fn remaining_seconds_countdown_and_floor() {
        // Spec §8.5 倒计时
        let started = dt("2026-12-09 09:00:00");
        assert_eq!(
            remaining_seconds(60, &started, &(started + Duration::seconds(30))),
            3570
        );
        assert_eq!(
            remaining_seconds(60, &started, &(started + Duration::seconds(3600))),
            0
        );
        // 超时后最小 0
        assert_eq!(
            remaining_seconds(60, &started, &(started + Duration::seconds(7200))),
            0
        );
    }

    #[test]
    fn remaining_seconds_clock_skew_capped() {
        // 异常时钟不延长考试时长
        let started = dt("2026-12-09 09:00:00");
        assert_eq!(
            remaining_seconds(30, &started, &(started - Duration::seconds(10))),
            1800
        );
    }
}
