//! 枚举序列化与数据库取值映射的单元测试。

#[cfg(test)]
mod tests {
    use crate::enums::*;

    #[test]
    fn exam_status_serializes_as_integer() {
        assert_eq!(serde_json::to_string(&ExamStatus::Draft).unwrap(), "0");
        assert_eq!(serde_json::to_string(&ExamStatus::Graded).unwrap(), "5");
        assert_eq!(
            serde_json::from_str::<ExamStatus>("2").unwrap(),
            ExamStatus::Ongoing
        );
    }

    #[test]
    fn string_enums_serialize_as_snake_case() {
        assert_eq!(
            serde_json::to_string(&QuestionType::Multiple).unwrap(),
            "\"multiple\""
        );
        assert_eq!(
            serde_json::to_string(&SheetStatus::PendingGrading).unwrap(),
            "\"pending_grading\""
        );
        assert_eq!(
            serde_json::to_string(&EventType::SwitchScreen).unwrap(),
            "\"switch_screen\""
        );
        assert_eq!(
            serde_json::to_string(&MultiScoreStrategy::NoPartial).unwrap(),
            "\"no_partial\""
        );
    }

    #[test]
    fn parse_functions_cover_all_database_values() {
        assert_eq!(SheetStatus::parse("graded"), SheetStatus::Graded);
        assert_eq!(SubmitType::parse("timeout"), SubmitType::Timeout);
        assert_eq!(PartKind::parse("adhoc"), PartKind::Adhoc);
        assert_eq!(Difficulty::parse("hard"), Difficulty::Hard);
        assert_eq!(ExamStatus::from_code(4), ExamStatus::PendingGrading);
        assert_eq!(RecordStatus::from_code(1), RecordStatus::Enabled);
    }
}
