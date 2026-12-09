//! 时间窗校验、状态数值与剩余秒数测试。

use chrono::{Duration, TimeZone, Utc};
use potato_core::rules::{can_enter, code, remaining_seconds, ExamStatus};

#[test]
fn exam_status_codes_are_stable() {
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
    assert!(can_enter(&now, &(now - Duration::hours(1)), &(now + Duration::hours(1))).is_ok());
}

#[test]
fn can_enter_accepts_boundaries_inclusive() {
    let earliest = Utc.with_ymd_and_hms(2026, 12, 9, 9, 0, 0).unwrap();
    let latest = earliest + Duration::hours(2);
    assert!(can_enter(&earliest, &earliest, &latest).is_ok());
    assert!(can_enter(&latest, &earliest, &latest).is_ok());
}

#[test]
fn can_enter_rejects_before_earliest() {
    let now = Utc::now();
    let err = can_enter(&now, &(now + Duration::hours(1)), &(now + Duration::hours(2))).unwrap_err();
    assert_eq!(err.code(), 40901);
}

#[test]
fn can_enter_rejects_after_latest() {
    let now = Utc::now();
    let err = can_enter(&now, &(now - Duration::hours(2)), &(now - Duration::hours(1))).unwrap_err();
    assert_eq!(err.code(), 40901);
}

#[test]
fn can_enter_rejects_time_before_inverted_window() {
    let now = Utc::now();
    let err = can_enter(&now, &(now + Duration::hours(2)), &(now + Duration::hours(1))).unwrap_err();
    assert_eq!(err.code(), 40901);
}

#[test]
fn remaining_full_duration_at_start() {
    let start = Utc::now();
    assert_eq!(remaining_seconds(120, &start, &start), 120 * 60);
}

#[test]
fn remaining_decreases_with_elapsed_time() {
    let start = Utc::now();
    assert_eq!(remaining_seconds(120, &start, &(start + Duration::minutes(30))), 90 * 60);
}

#[test]
fn remaining_floors_to_zero_after_timeout() {
    let start = Utc::now();
    assert_eq!(remaining_seconds(120, &start, &(start + Duration::minutes(200))), 0);
}

#[test]
fn remaining_late_entry_still_gets_full_duration() {
    let start = Utc::now();
    assert_eq!(remaining_seconds(45, &start, &start), 45 * 60);
}

#[test]
fn remaining_zero_minutes() {
    let start = Utc::now();
    assert_eq!(remaining_seconds(0, &start, &start), 0);
}

#[test]
fn remaining_clock_skew_capped_at_full_duration() {
    let start = Utc.with_ymd_and_hms(2026, 12, 9, 9, 0, 0).unwrap();
    assert_eq!(remaining_seconds(30, &start, &(start - Duration::seconds(10))), 1800);
}
