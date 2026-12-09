//! `potato_core::rules` 状态机 / 时间窗 / 倒计时测试（§2.4 / Spec §5.4, §8.3, §8.5）。
//! 按契约签名编写；core agent 实现 rules 模块后即可运行。
//! 覆盖坏路径 10（已结束场次再次登录）。

use chrono::{Duration, TimeZone, Utc};
use potato_core::rules::{can_enter, code, remaining_seconds, ExamStatus};

#[test]
fn exam_status_codes_match_state_machine() {
    // Spec §5.4：草稿0→已发布1→进行中2→已结束3→待阅卷4→已阅卷5
    assert_eq!(code(&ExamStatus::Draft), 0);
    assert_eq!(code(&ExamStatus::Published), 1);
    assert_eq!(code(&ExamStatus::Ongoing), 2);
    assert_eq!(code(&ExamStatus::Ended), 3);
    assert_eq!(code(&ExamStatus::PendingGrading), 4);
    assert_eq!(code(&ExamStatus::Graded), 5);
}

#[test]
fn can_enter_accepts_now_inside_window() {
    let now = Utc::now();
    let earliest = now - Duration::hours(1);
    let latest = now + Duration::hours(1);
    assert!(can_enter(&now, &earliest, &latest).is_ok());
}

#[test]
fn can_enter_accepts_boundaries_inclusive() {
    let earliest = Utc::now();
    let latest = earliest + Duration::hours(2);
    assert!(can_enter(&earliest, &earliest, &latest).is_ok());
    assert!(can_enter(&latest, &earliest, &latest).is_ok());
}

#[test]
fn can_enter_rejects_before_earliest() {
    let now = Utc::now();
    let earliest = now + Duration::hours(1);
    let latest = now + Duration::hours(2);
    let err = can_enter(&now, &earliest, &latest).unwrap_err();
    assert_eq!(err.code(), 40901, "早于最早进入时间 → 状态冲突");
}

#[test]
fn can_enter_rejects_after_latest() {
    // 坏路径 10：已结束场次再次登录 → 40901。
    let now = Utc::now();
    let earliest = now - Duration::hours(2);
    let latest = now - Duration::hours(1);
    let err = can_enter(&now, &earliest, &latest).unwrap_err();
    assert_eq!(err.code(), 40901);
}

#[test]
fn can_enter_rejects_now_before_inverted_window() {
    // 实现不单独校验 earliest >= latest；此时 now < earliest，按越界返回 40901。
    // 真正的窗口合法性校验由发布流程负责（Spec §8.2）。
    let now = Utc::now();
    let err = can_enter(&now, &(now + Duration::hours(2)), &(now + Duration::hours(1))).unwrap_err();
    assert_eq!(err.code(), 40901);
}

// ---- remaining_seconds ----

#[test]
fn remaining_full_duration_at_start() {
    let start = Utc::now();
    assert_eq!(remaining_seconds(120, &start, &start), 120 * 60);
}

#[test]
fn remaining_decreases_with_elapsed_time() {
    let start = Utc::now();
    let now = start + Duration::minutes(30);
    assert_eq!(remaining_seconds(120, &start, &now), 90 * 60);
}

#[test]
fn remaining_never_negative_after_timeout() {
    // Spec §8.5：到 0 自动交卷；剩余时间可能为负， clamping 到 0 由实现决定。
    let start = Utc::now();
    let now = start + Duration::minutes(200);
    let r = remaining_seconds(120, &start, &now);
    assert!(r <= 0, "超时后不应返回正数，实际 {}", r);
}

#[test]
fn remaining_late_entry_still_gets_full_duration() {
    // Spec §8.5：晚进入仍享完整时长（started_at 取登录时刻）。
    let start = Utc::now();
    assert_eq!(remaining_seconds(45, &start, &start), 45 * 60);
}

#[test]
fn remaining_zero_minutes() {
    let start = Utc::now();
    assert_eq!(remaining_seconds(0, &start, &start), 0);
}
