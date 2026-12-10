//! 迁移执行器：以 sea-query 建表语句定义数据库结构。
//!
//! 对外暴露 `Migrator`，`Migrator::up(db, None)` 自动建表，
//! `Migrator::down(db, None)` 回滚。SQL 使用公共子集，
//! SQLite / PostgreSQL / MySQL 均可执行。

use sea_orm_migration::prelude::*;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![Box::new(MigrationInit), Box::new(MigrationQuestionPublicId)]
    }
}

/// 为题目表增加对外 ULID 列，并为已有题目回填稳定标识。
pub struct MigrationQuestionPublicId;

impl MigrationName for MigrationQuestionPublicId {
    fn name(&self) -> &str {
        "m20261209_000002_question_public_id"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for MigrationQuestionPublicId {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if !manager.has_column("question", "public_id").await? {
            manager
                .alter_table(
                    Table::alter()
                        .table(Question::Table)
                        .add_column(
                            ColumnDef::new(Question::PublicId)
                                .string()
                                .not_null()
                                .default(""),
                        )
                        .to_owned(),
                )
                .await?;
        }
        let mut select = sea_query::Query::select();
        select
            .column(Question::Id)
            .column(Question::PublicId)
            .from(Question::Table);
        let rows = manager.get_connection().query_all(&select).await?;
        for row in rows {
            let id: i32 = row.try_get("", "id")?;
            let current: String = row.try_get("", "public_id")?;
            if !current.is_empty() {
                continue;
            }
            let ulid = ulid::Ulid::generate().to_string();
            let mut stmt = sea_query::Query::update();
            stmt.table(Question::Table)
                .value(Question::PublicId, ulid)
                .and_where(sea_query::Expr::col(Question::Id).eq(id));
            manager.execute(stmt).await?;
        }
        manager
            .create_index(
                Index::create()
                    .name("uq_question_public_id")
                    .table(Question::Table)
                    .col(Question::PublicId)
                    .unique()
                    .to_owned(),
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_index(
                Index::drop()
                    .name("uq_question_public_id")
                    .table(Question::Table)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(Question::Table)
                    .drop_column(Question::PublicId)
                    .to_owned(),
            )
            .await?;
        Ok(())
    }
}

/// 初始建表（全部表 + 索引 + 唯一约束）。
pub struct MigrationInit;

impl MigrationName for MigrationInit {
    fn name(&self) -> &str {
        "m20261209_000001_init"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for MigrationInit {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for stmt in schema_statements() {
            manager.create_table(stmt).await?;
        }
        for stmt in index_statements() {
            manager.create_index(stmt).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // 按依赖反向删除（先删有外键语义的子表，尽管本 DDL 未声明 FK）。
        use sea_orm::sea_query::IntoIden;
        for table in [
            AppSetting::Table.into_iden(),
            AuditLog::Table.into_iden(),
            ExamEvent::Table.into_iden(),
            AnswerItem::Table.into_iden(),
            AnswerSheet::Table.into_iden(),
            ExamCandidate::Table.into_iden(),
            Exam::Table.into_iden(),
            PaperPart::Table.into_iden(),
            Paper::Table.into_iden(),
            QuestionOption::Table.into_iden(),
            Question::Table.into_iden(),
            QuestionBank::Table.into_iden(),
            AdminUser::Table.into_iden(),
        ] {
            manager
                .drop_table(Table::drop().table(table).to_owned())
                .await?;
        }
        Ok(())
    }
}

/// 建表语句集合（供测试 / 审计重用）。
pub fn schema_statements() -> Vec<TableCreateStatement> {
    vec![
        // 管理员
        Table::create()
            .table(AdminUser::Table)
            .if_not_exists()
            .col(ColumnDef::new(AdminUser::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(AdminUser::Username).string().not_null().unique_key())
            .col(ColumnDef::new(AdminUser::PasswordHash).string().not_null())
            .col(ColumnDef::new(AdminUser::Status).integer().not_null().default(1))
            .col(ColumnDef::new(AdminUser::CreatedAt).string().not_null())
            .to_owned(),
        // 题库
        Table::create()
            .table(QuestionBank::Table)
            .if_not_exists()
            .col(ColumnDef::new(QuestionBank::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(QuestionBank::Name).string().not_null())
            .col(ColumnDef::new(QuestionBank::Description).string())
            .col(ColumnDef::new(QuestionBank::Status).integer().not_null().default(1))
            .col(ColumnDef::new(QuestionBank::CreatedAt).string().not_null())
            .to_owned(),
        // 题目
        Table::create()
            .table(Question::Table)
            .if_not_exists()
            .col(ColumnDef::new(Question::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(Question::PublicId).string().not_null().default(""))
            .col(ColumnDef::new(Question::BankId).integer().not_null())
            .col(ColumnDef::new(Question::Type).string().not_null())
            .col(ColumnDef::new(Question::Stem).string().not_null())
            .col(ColumnDef::new(Question::ScoreX100).big_integer().not_null())
            .col(ColumnDef::new(Question::Analysis).string())
            .col(ColumnDef::new(Question::Difficulty).string().not_null())
            .col(ColumnDef::new(Question::Status).integer().not_null().default(1))
            .col(ColumnDef::new(Question::CreatedAt).string().not_null())
            .to_owned(),
        // 题目选项
        Table::create()
            .table(QuestionOption::Table)
            .if_not_exists()
            .col(ColumnDef::new(QuestionOption::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(QuestionOption::QuestionId).integer().not_null())
            .col(ColumnDef::new(QuestionOption::Label).string().not_null())
            .col(ColumnDef::new(QuestionOption::Content).string().not_null())
            .col(ColumnDef::new(QuestionOption::IsCorrect).integer().not_null().default(0))
            .col(ColumnDef::new(QuestionOption::Sort).integer().not_null())
            .to_owned(),
        // 试卷
        Table::create()
            .table(Paper::Table)
            .if_not_exists()
            .col(ColumnDef::new(Paper::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(Paper::Name).string().not_null())
            .col(ColumnDef::new(Paper::TotalScoreX100).big_integer().not_null())
            .col(ColumnDef::new(Paper::ShuffleQuestions).integer().not_null().default(0))
            .col(ColumnDef::new(Paper::ShuffleOptions).integer().not_null().default(0))
            .col(ColumnDef::new(Paper::Status).integer().not_null().default(1))
            .col(ColumnDef::new(Paper::CreatedAt).string().not_null())
            .to_owned(),
        // 组卷条目
        Table::create()
            .table(PaperPart::Table)
            .if_not_exists()
            .col(ColumnDef::new(PaperPart::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(PaperPart::PaperId).integer().not_null())
            .col(ColumnDef::new(PaperPart::Kind).string().not_null())
            .col(ColumnDef::new(PaperPart::QuestionId).integer())
            .col(ColumnDef::new(PaperPart::AdhocSnapshot).string())
            .col(ColumnDef::new(PaperPart::ScoreX100).big_integer())
            .col(ColumnDef::new(PaperPart::BankId).integer())
            .col(ColumnDef::new(PaperPart::QuestionType).string())
            .col(ColumnDef::new(PaperPart::Difficulty).string())
            .col(ColumnDef::new(PaperPart::Count).big_integer())
            .col(ColumnDef::new(PaperPart::PerScoreX100).big_integer())
            .col(ColumnDef::new(PaperPart::Sort).integer().not_null())
            .to_owned(),
        // 考试场次
        Table::create()
            .table(Exam::Table)
            .if_not_exists()
            .col(ColumnDef::new(Exam::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(Exam::PublicId).string().not_null().unique_key())
            .col(ColumnDef::new(Exam::Name).string().not_null())
            .col(ColumnDef::new(Exam::SessionName).string().not_null())
            .col(ColumnDef::new(Exam::PaperId).integer().not_null())
            .col(ColumnDef::new(Exam::EarliestEnterAt).string().not_null())
            .col(ColumnDef::new(Exam::LatestEnterAt).string().not_null())
            .col(ColumnDef::new(Exam::DurationMinutes).big_integer().not_null())
            .col(ColumnDef::new(Exam::Notice).string())
            .col(ColumnDef::new(Exam::PassScoreX100).big_integer().not_null())
            .col(ColumnDef::new(Exam::UnifiedPasswordHash).string().not_null())
            .col(ColumnDef::new(Exam::MultiScoreStrategy).string())
            .col(ColumnDef::new(Exam::PaperTemplate).string())
            .col(ColumnDef::new(Exam::Status).integer().not_null().default(0))
            .col(ColumnDef::new(Exam::CreatedAt).string().not_null())
            .col(ColumnDef::new(Exam::UpdatedAt).string().not_null())
            .to_owned(),
        // 考试名单
        Table::create()
            .table(ExamCandidate::Table)
            .if_not_exists()
            .col(ColumnDef::new(ExamCandidate::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(ExamCandidate::ExamId).integer().not_null())
            .col(ColumnDef::new(ExamCandidate::Name).string().not_null())
            .col(ColumnDef::new(ExamCandidate::Account).string().not_null())
            .col(ColumnDef::new(ExamCandidate::Dept).string())
            .col(ColumnDef::new(ExamCandidate::Status).integer().not_null().default(1))
            .col(ColumnDef::new(ExamCandidate::AttemptLimit).integer().not_null().default(1))
            .col(ColumnDef::new(ExamCandidate::AttemptsUsed).integer().not_null().default(0))
            .to_owned(),
        // 答卷
        Table::create()
            .table(AnswerSheet::Table)
            .if_not_exists()
            .col(ColumnDef::new(AnswerSheet::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(AnswerSheet::PublicId).string().not_null().unique_key())
            .col(ColumnDef::new(AnswerSheet::ExamId).integer().not_null())
            .col(ColumnDef::new(AnswerSheet::CandidateId).integer().not_null())
            .col(ColumnDef::new(AnswerSheet::PaperSnapshot).string().not_null())
            .col(ColumnDef::new(AnswerSheet::StartedAt).string().not_null())
            .col(ColumnDef::new(AnswerSheet::SubmitAt).string())
            .col(ColumnDef::new(AnswerSheet::SubmitType).string())
            .col(ColumnDef::new(AnswerSheet::ObjectiveScoreX100).big_integer().not_null().default(0))
            .col(ColumnDef::new(AnswerSheet::SubjectiveScoreX100).big_integer().not_null().default(0))
            .col(ColumnDef::new(AnswerSheet::TotalScoreX100).big_integer().not_null().default(0))
            .col(ColumnDef::new(AnswerSheet::IsPass).integer())
            .col(ColumnDef::new(AnswerSheet::Status).string().not_null())
            .col(ColumnDef::new(AnswerSheet::ScoreAttempts).integer().not_null().default(0))
            .col(ColumnDef::new(AnswerSheet::ScoreError).string())
            .col(ColumnDef::new(AnswerSheet::GradedAt).string())
            .to_owned(),
        // 逐题答案
        Table::create()
            .table(AnswerItem::Table)
            .if_not_exists()
            .col(ColumnDef::new(AnswerItem::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(AnswerItem::PublicId).string().not_null().unique_key())
            .col(ColumnDef::new(AnswerItem::SheetId).integer().not_null())
            .col(ColumnDef::new(AnswerItem::QuestionId).integer())
            .col(ColumnDef::new(AnswerItem::QuestionSnapshot).string().not_null())
            .col(ColumnDef::new(AnswerItem::Answer).string())
            .col(ColumnDef::new(AnswerItem::ScoreX100).big_integer())
            .col(ColumnDef::new(AnswerItem::IsCorrect).integer())
            .col(ColumnDef::new(AnswerItem::GradedBy).integer())
            .col(ColumnDef::new(AnswerItem::GradedAt).string())
            .col(ColumnDef::new(AnswerItem::Comment).string())
            .to_owned(),
        // 行为记录
        Table::create()
            .table(ExamEvent::Table)
            .if_not_exists()
            .col(ColumnDef::new(ExamEvent::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(ExamEvent::SheetId).integer().not_null())
            .col(ColumnDef::new(ExamEvent::EventType).string().not_null())
            .col(ColumnDef::new(ExamEvent::OccurredAt).string().not_null())
            .col(ColumnDef::new(ExamEvent::Detail).string())
            .to_owned(),
        // 后台操作日志
        Table::create()
            .table(AuditLog::Table)
            .if_not_exists()
            .col(ColumnDef::new(AuditLog::Id).integer().not_null().auto_increment().primary_key())
            .col(ColumnDef::new(AuditLog::Operator).string().not_null())
            .col(ColumnDef::new(AuditLog::Action).string().not_null())
            .col(ColumnDef::new(AuditLog::Target).string())
            .col(ColumnDef::new(AuditLog::Detail).string())
            .col(ColumnDef::new(AuditLog::Ip).string())
            .col(ColumnDef::new(AuditLog::CreatedAt).string().not_null())
            .to_owned(),
        // 系统配置
        Table::create()
            .table(AppSetting::Table)
            .if_not_exists()
            .col(ColumnDef::new(AppSetting::Key).string().not_null().primary_key())
            .col(ColumnDef::new(AppSetting::Value).string().not_null())
            .to_owned(),
    ]
}

/// 索引 + 复合唯一约束（DDL 中的 INDEX / UNIQUE）。
pub fn index_statements() -> Vec<IndexCreateStatement> {
    vec![
        Index::create().name("idx_question_bank").table(Question::Table).col(Question::BankId).to_owned(),
        Index::create().name("idx_question_type").table(Question::Table).col(Question::BankId).col(Question::Type).col(Question::Difficulty).to_owned(),
        Index::create().name("idx_option_question").table(QuestionOption::Table).col(QuestionOption::QuestionId).to_owned(),
        Index::create().name("idx_part_paper").table(PaperPart::Table).col(PaperPart::PaperId).col(PaperPart::Sort).to_owned(),
        Index::create().name("idx_exam_status").table(Exam::Table).col(Exam::Status).col(Exam::EarliestEnterAt).to_owned(),
        // UNIQUE (exam_id, account) —— 名单本场账号唯一
        Index::create().name("uq_candidate_exam_account").table(ExamCandidate::Table).col(ExamCandidate::ExamId).col(ExamCandidate::Account).unique().to_owned(),
        Index::create().name("idx_candidate_exam").table(ExamCandidate::Table).col(ExamCandidate::ExamId).to_owned(),
        // UNIQUE (exam_id, candidate_id) —— 一场一人一份答卷
        Index::create().name("uq_sheet_exam_candidate").table(AnswerSheet::Table).col(AnswerSheet::ExamId).col(AnswerSheet::CandidateId).unique().to_owned(),
        Index::create().name("idx_sheet_status").table(AnswerSheet::Table).col(AnswerSheet::ExamId).col(AnswerSheet::Status).to_owned(),
        // UNIQUE (sheet_id, question_id) —— 自建题 question_id 为空，由应用层保证
        Index::create().name("uq_item_sheet_question").table(AnswerItem::Table).col(AnswerItem::SheetId).col(AnswerItem::QuestionId).unique().to_owned(),
        Index::create().name("idx_item_sheet").table(AnswerItem::Table).col(AnswerItem::SheetId).to_owned(),
        Index::create().name("idx_event_sheet").table(ExamEvent::Table).col(ExamEvent::SheetId).col(ExamEvent::OccurredAt).to_owned(),
    ]
}

// ---- Iden 定义 ----

#[derive(DeriveIden)]
enum AdminUser {
    Table,
    Id,
    Username,
    PasswordHash,
    Status,
    CreatedAt,
}

#[derive(DeriveIden)]
enum QuestionBank {
    Table,
    Id,
    Name,
    Description,
    Status,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Question {
    Table,
    Id,
    PublicId,
    BankId,
    #[sea_orm(iden = "type")]
    Type,
    Stem,
    ScoreX100,
    Analysis,
    Difficulty,
    Status,
    CreatedAt,
}

#[derive(DeriveIden)]
enum QuestionOption {
    Table,
    Id,
    QuestionId,
    Label,
    Content,
    IsCorrect,
    Sort,
}

#[derive(DeriveIden)]
enum Paper {
    Table,
    Id,
    Name,
    TotalScoreX100,
    ShuffleQuestions,
    ShuffleOptions,
    Status,
    CreatedAt,
}

#[derive(DeriveIden)]
enum PaperPart {
    Table,
    Id,
    PaperId,
    Kind,
    QuestionId,
    AdhocSnapshot,
    ScoreX100,
    BankId,
    QuestionType,
    Difficulty,
    Count,
    PerScoreX100,
    Sort,
}

#[derive(DeriveIden)]
enum Exam {
    Table,
    Id,
    PublicId,
    Name,
    SessionName,
    PaperId,
    EarliestEnterAt,
    LatestEnterAt,
    DurationMinutes,
    Notice,
    PassScoreX100,
    UnifiedPasswordHash,
    MultiScoreStrategy,
    PaperTemplate,
    Status,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum ExamCandidate {
    Table,
    Id,
    ExamId,
    Name,
    Account,
    Dept,
    Status,
    AttemptLimit,
    AttemptsUsed,
}

#[derive(DeriveIden)]
enum AnswerSheet {
    Table,
    Id,
    PublicId,
    ExamId,
    CandidateId,
    PaperSnapshot,
    StartedAt,
    SubmitAt,
    SubmitType,
    ObjectiveScoreX100,
    SubjectiveScoreX100,
    TotalScoreX100,
    IsPass,
    Status,
    ScoreAttempts,
    ScoreError,
    GradedAt,
}

#[derive(DeriveIden)]
enum AnswerItem {
    Table,
    Id,
    PublicId,
    SheetId,
    QuestionId,
    QuestionSnapshot,
    Answer,
    ScoreX100,
    IsCorrect,
    GradedBy,
    GradedAt,
    Comment,
}

#[derive(DeriveIden)]
enum ExamEvent {
    Table,
    Id,
    SheetId,
    EventType,
    OccurredAt,
    Detail,
}

#[derive(DeriveIden)]
enum AuditLog {
    Table,
    Id,
    Operator,
    Action,
    Target,
    Detail,
    Ip,
    CreatedAt,
}

#[derive(DeriveIden)]
enum AppSetting {
    Table,
    Key,
    Value,
}
