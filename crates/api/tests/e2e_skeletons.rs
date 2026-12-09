//! 接口 / 端到端测试骨架（Spec §14 接口层 + 17 条坏路径）。
//!
//! ⚠️ 这些测试需要运行中的 API 服务与数据库，**默认 `#[ignore]`**。
//! 运行前提（见 `.agents/test-plan.md`）：
//!   1. 实现 agent 完成 api/db 并启动服务（默认 `http://127.0.0.1:8080`）；
//!   2. 迁移已执行，库中有可用于测试的考试/场次/试卷/名单/管理员；
//!   3. 设置环境变量 `POTATO_BASE_URL`、`POTATO_TEST_ADMIN_ACCOUNT/PASSWORD`、
//!      `POTATO_TEST_PUBLIC_ID`、`POTATO_TEST_ACCOUNT/PASSWORD`；
//!   4. 需要 HTTP client：向 `crates/api/Cargo.toml` 的 `[dev-dependencies]`
//!      增加 `reqwest`（controller 批准后），或将本文件改为对 router 直接
//!      调用 `tower::ServiceExt::oneshot`（需暴露 router 构造函数）。
//!
//! 当前 `todo!()` 保留为占位，避免引入未声明依赖导致 `cargo test --no-run` 失败。
//! 每个用例的 doc comment 精确描述「前提 → 操作 → 期望断言」，供实现 agent 或后续补全。

#![allow(dead_code)]

/// 读取测试环境变量，若缺失则 panic 并给出明确提示。
fn config() -> (String, String, String, String, String) {
    let base = std::env::var("POTATO_BASE_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8080".to_string());
    let public_id = std::env::var("POTATO_TEST_PUBLIC_ID")
        .expect("需设置 POTATO_TEST_PUBLIC_ID（场次 ULID）");
    let account = std::env::var("POTATO_TEST_ACCOUNT")
        .expect("需设置 POTATO_TEST_ACCOUNT");
    let password = std::env::var("POTATO_TEST_PASSWORD")
        .expect("需设置 POTATO_TEST_PASSWORD");
    let admin = std::env::var("POTATO_TEST_ADMIN_ACCOUNT")
        .expect("需设置 POTATO_TEST_ADMIN_ACCOUNT");
    (base, public_id, account, password, admin)
}

// ============ 接口层：happy path（Spec §14 接口行）============

/// 管理端登录：POST /api/admin/auth/login → code=0 且 data 含 token/sid。
#[test]
#[ignore = "需要运行中的服务与数据库"]
fn iface_admin_login() {
    let _ = config();
    todo!("POST /api/admin/auth/login 断言 code=0、data 非空")
}

/// 考生端登录 / 开考：POST /api/exam/login → 返回 sid 与 answer_sheet.public_id（ULID）。
#[test]
#[ignore = "需要运行中的服务与数据库"]
fn iface_exam_login() {
    let _ = config();
    todo!("POST /api/exam/login 断言 code=0、sid 存在、answer_sheet.public_id 为 26 位 ULID")
}

/// 名单校验：考生不在名单或密码错误 → 40101 / 40401。
#[test]
#[ignore = "需要运行中的服务与数据库"]
fn iface_roster_validation() {
    let _ = config();
    todo!("用不在名单的账号登录，断言 code ∈ {{40101,40401}}")
}

/// 答题保存：PUT /api/exam/answers/{item_public_id} → code=0 且返回 remaining_seconds。
#[test]
#[ignore = "需要运行中的服务与数据库"]
fn iface_save_answer() {
    let _ = config();
    todo!("PUT /api/exam/answers/{{item_public_id}} 断言 code=0、remaining_seconds 存在")
}

/// 续答：刷新后 GET /api/exam/session 还原已答明细与剩余秒数。
#[test]
#[ignore = "需要运行中的服务与数据库"]
fn iface_resume_session() {
    let _ = config();
    todo!("GET /api/exam/session 断言已答明细与剩余秒数正确")
}

/// 阅卷（两种视图 + 分页）：GET /api/admin/exams/{id}/grading?mode=person|question。
#[test]
#[ignore = "需要运行中的服务与数据库"]
fn iface_grading_two_views_paged() {
    let _ = config();
    todo!("分别以 mode=person / mode=question 请求，断言 items/total/page/page_size/summary 结构")
}

/// 成绩（筛选 + 分页 + 导出）：GET /api/admin/exams/{id}/results 与 /results/export。
#[test]
#[ignore = "需要运行中的服务与数据库"]
fn iface_results_filter_page_export() {
    let _ = config();
    todo!("断言 results 返回 stats；export 返回带 BOM 的 CSV，文件名含场次")
}

// ============ 17 条坏路径（Spec §14）============

/// 1. 用 A 场会话访问 B 场答卷 → 40301 或 40401。
#[test]
#[ignore = "需要两场考试与各自的会话"]
fn bad_01_cross_exam_sheet_access() {
    let _ = config();
    todo!("准备 A/B 两场；用 A 的 X-Session-Id 访问 B 的 /exams/{{B}}/sheets/{{account}}，断言非 200")
}

/// 2. 交卷后重复提交 → 幂等成功且 total 不重复累计。
#[test]
#[ignore = "需要已交卷会话"]
fn bad_02_submit_idempotent() {
    let _ = config();
    todo!("POST /api/exam/submit 两次，第二次仍 code=0，且成绩记录只有一条")
}

/// 3. 随机规则题量不足时开考 → 42201 E_PAPER_INVALID。
#[test]
#[ignore = "需要构造候选池不足的试卷"]
fn bad_03_random_pool_insufficient() {
    let _ = config();
    todo!("发布题量不足的试卷后登录开考，断言 code=42201（同时见 sampling_contract.rs 纯函数测试）")
}

/// 4. 主观题未阅完查询总分 → total_score=null，status=pending_grading。
#[test]
#[ignore = "需要含主观题且未阅完的场次"]
fn bad_04_pending_grading_no_total() {
    let _ = config();
    todo!("GET /api/exam/result 断言 total_score 为 null 且出现「待阅卷」")
}

/// 5. 试卷响应中不得含正确答案/解析 → GET /api/exam/paper 不含 is_correct/analysis。
#[test]
#[ignore = "需要开考会话"]
fn bad_05_paper_no_answer_leak() {
    let _ = config();
    todo!("GET /api/exam/paper 断言响应 JSON 中不含 is_correct、analysis 字段")
}

/// 6. 同账号两台设备同时在线 → 旧会话失效（40102 E_OTHER_DEVICE）。
#[test]
#[ignore = "需要同一账号两次登录"]
fn bad_06_other_device_kicks_previous() {
    let _ = config();
    todo!("同账号登录两次，旧 sid 调用 /api/exam/session 断言 code=40102")
}

/// 7. 判分连续失败进入 score_failed 并人工重判 → 状态与重判接口。
#[test]
#[ignore = "需要注入判分失败"]
fn bad_07_score_failed_then_rescore() {
    let _ = config();
    todo!("连续 3 次判分失败后状态=score_failed；POST /api/admin/sheets/{{id}}/rescore 后恢复")
}

/// 8. 用自增 id 或伪造 ULID 访问考生端接口 → 40401。
#[test]
#[ignore = "需要运行中的服务"]
fn bad_08_numeric_or_forged_ulid_rejected() {
    let _ = config();
    todo!("GET /api/exam/entry/1 与伪造 ULID，断言 code=40401（底层 ULID 格式见 ulid_contract.rs）")
}

/// 9. 页码越界 / 筛选后页码残留 → 自动钳制到最后一页 / 回到第 1 页。
#[test]
#[ignore = "需要多页数据"]
fn bad_09_page_out_of_range_clamped() {
    let _ = config();
    todo!("请求 page=9999 断言被钳制到最后一页且有数据；改筛选后 page 归 1")
}

/// 10. 已结束场次再次登录 → 40901。
#[test]
#[ignore = "需要已结束场次"]
fn bad_10_ended_exam_login_rejected() {
    let _ = config();
    todo!("对已结束场次登录，断言 code=40901（时间窗纯函数见 rules_contract.rs）")
}

/// 11. 补考后旧答卷是否作废 → 旧 sheet 失效，可重新抽题。
#[test]
#[ignore = "需要补考流程"]
fn bad_11_retake_invalidates_old_sheet() {
    let _ = config();
    todo!("POST /api/admin/exams/{{id}}/candidates/{{cid}}/retake 后旧 sheet 不可用，重新登录生成新 sheet")
}

/// 12. 关闭查分后成绩单是否泄漏分数 → /api/exam/result 不含分数。
#[test]
#[ignore = "需要 allow_query=false 的场次"]
fn bad_12_query_disabled_no_score_leak() {
    let _ = config();
    todo!("allow_query=false 时 GET /api/exam/result 断言不含 total_score 数值")
}

/// 13. 发布后修改试卷/题库 → 已开始场次仍按冻结模板开考/阅卷/成绩。
#[test]
#[ignore = "需要发布后改卷"]
fn bad_13_frozen_template_unchanged() {
    let _ = config();
    todo!("发布后改动 paper/question，重进与阅卷仍显示冻结快照（纯函数见 sampling_contract.rs）")
}

/// 14. 编辑被非草稿考试引用的试卷 → 409（40902 资源被引用）。
#[test]
#[ignore = "需要被引用的试卷"]
fn bad_14_edit_referenced_paper_conflict() {
    let _ = config();
    todo!("PUT /api/admin/papers/{{id}} 对非草稿引用的试卷断言 code=40902")
}

/// 15. 已开始考试尝试更换 paper_id → 拒绝。
#[test]
#[ignore = "需要已开始场次"]
fn bad_15_change_paper_id_rejected() {
    let _ = config();
    todo!("PUT /api/admin/exams/{{id}} 带 paper_id 断言被拒绝（40001/40901）")
}

/// 16. 考试预览随机规则标「随机」且不展示具体题目、不含答案。
#[test]
#[ignore = "需要含随机规则的试卷"]
fn bad_16_preview_marks_random_no_answers() {
    let _ = config();
    todo!("POST /api/admin/papers/{id}/preview 与 GET /exams/{id}/preview 断言随机段为「随机」且无 is_correct/analysis")
}

/// 17. 配置变化后须知同步变化 + 补充须知按行追加。
#[test]
#[ignore = "需要可改配置的场次"]
fn bad_17_notice_reflects_config() {
    let _ = config();
    todo!("改时长/及格线/题型/多选策略/查分开关后 GET entry 须知同步变化；纯函数见 notice_contract.rs")
}

// ============ 端到端主流程（Spec §14 端到端行）============

/// 扫码 → 登录 → 须知 → 答题 → 交卷 → 成绩单 → 再次进入看成绩单。
#[test]
#[ignore = "完整端到端流程，需全部基础设施"]
fn e2e_full_flow_and_second_entry() {
    let _ = config();
    todo!("按 §14 端到端行串起全流程；断言二次进入不出现答题界面")
}
