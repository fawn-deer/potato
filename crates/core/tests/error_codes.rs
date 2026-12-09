//! `potato_core::AppError` 错误码映射测试（§2.1 / Spec §6.4）。
//! controller 已提供 error.rs，当前即可运行。

use potato_core::AppError;

#[test]
fn app_error_codes_match_spec_6_4() {
    assert_eq!(AppError::BadRequest("x".into()).code(), 40001);
    assert_eq!(AppError::Unauthorized.code(), 40101);
    assert_eq!(AppError::OtherDevice.code(), 40102);
    assert_eq!(AppError::Forbidden.code(), 40301);
    assert_eq!(AppError::NotFound("x".into()).code(), 40401);
    assert_eq!(AppError::Conflict("x".into()).code(), 40901);
    assert_eq!(AppError::Referenced.code(), 40902);
    assert_eq!(AppError::PaperInvalid("x".into()).code(), 42201);
    assert_eq!(AppError::RosterInvalid("x".into()).code(), 42202);
    assert_eq!(AppError::Internal("x".into()).code(), 50001);
}

#[test]
fn app_error_messages_are_non_empty() {
    let errors = vec![
        AppError::BadRequest("bad".into()),
        AppError::Unauthorized,
        AppError::OtherDevice,
        AppError::Forbidden,
        AppError::NotFound("missing".into()),
        AppError::Conflict("dup".into()),
        AppError::Referenced,
        AppError::PaperInvalid("paper".into()),
        AppError::RosterInvalid("roster".into()),
        AppError::Internal("boom".into()),
    ];
    for e in errors {
        assert!(!e.message().is_empty(), "{} 应有非空消息", e.code());
    }
}
