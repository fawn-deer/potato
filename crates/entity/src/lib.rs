//! sea-orm 数据实体，覆盖管理员、题库、试卷、考试、答卷与配置表。
//!
//! 内部主键为自增整数，对外标识（exam / answer_sheet / answer_item 的
//! `public_id`）为 ULID，由应用层生成与校验。

pub mod admin_user;
pub mod answer_item;
pub mod answer_sheet;
pub mod app_setting;
pub mod audit_log;
pub mod enums;
pub mod exam;
pub mod exam_candidate;
pub mod exam_event;
pub mod paper;
pub mod paper_part;
pub mod question;
pub mod question_bank;
pub mod question_option;

#[cfg(test)]
mod tests;
