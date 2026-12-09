//! 考试时间窗与考试状态。

use chrono::{DateTime, Utc};

use crate::error::{AppError, AppResult};

/// 考试状态机，数值与数据库列取值一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ExamStatus {
    /// 草稿，尚未发布。
    Draft = 0,
    /// 已发布，等待开考时间。
    Published = 1,
    /// 进行中，考生可进入答题。
    Ongoing = 2,
    /// 已结束，不再接受进入。
    Ended = 3,
    /// 待阅卷，存在尚未评分的主观题。
    PendingGrading = 4,
    /// 已阅卷，全部答卷完成评分。
    Graded = 5,
}

/// 返回考试状态的数值码。
pub fn code(s: &ExamStatus) -> i32 {
    *s as i32
}

/// 校验当前时刻是否落在进入时间窗内，边界时刻允许进入。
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

/// 计算剩余秒数：考试时长减去已用时间，结果限制在 0 到完整时长之间。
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
    fn status_codes_match_state_machine() {
        assert_eq!(code(&ExamStatus::Draft), 0);
        assert_eq!(code(&ExamStatus::Published), 1);
        assert_eq!(code(&ExamStatus::Ongoing), 2);
        assert_eq!(code(&ExamStatus::Ended), 3);
        assert_eq!(code(&ExamStatus::PendingGrading), 4);
        assert_eq!(code(&ExamStatus::Graded), 5);
    }

    #[test]
    fn can_enter_accepts_window_boundaries() {
        let earliest = dt("2026-12-09 09:00:00");
        let latest = dt("2026-12-09 09:30:00");
        assert!(can_enter(&earliest, &earliest, &latest).is_ok());
        assert!(can_enter(&latest, &earliest, &latest).is_ok());
        assert!(can_enter(&dt("2026-12-09 09:15:00"), &earliest, &latest).is_ok());
    }

    #[test]
    fn can_enter_rejects_times_outside_window() {
        let earliest = dt("2026-12-09 09:00:00");
        let latest = dt("2026-12-09 09:30:00");
        assert!(can_enter(&dt("2026-12-09 08:59:59"), &earliest, &latest).is_err());
        assert!(can_enter(&dt("2026-12-09 09:30:01"), &earliest, &latest).is_err());
    }

    #[test]
    fn remaining_seconds_countdown_and_floor() {
        let started = dt("2026-12-09 09:00:00");
        assert_eq!(
            remaining_seconds(60, &started, &(started + Duration::seconds(30))),
            3570
        );
        assert_eq!(
            remaining_seconds(60, &started, &(started + Duration::seconds(3600))),
            0
        );
        assert_eq!(
            remaining_seconds(60, &started, &(started + Duration::seconds(7200))),
            0
        );
    }

    #[test]
    fn remaining_seconds_clock_skew_is_capped() {
        let started = dt("2026-12-09 09:00:00");
        assert_eq!(
            remaining_seconds(30, &started, &(started - Duration::seconds(10))),
            1800
        );
    }
}
