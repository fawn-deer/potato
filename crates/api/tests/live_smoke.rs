//! 考生端 live HTTP 冒烟：登录 → 入场 → 试卷 → 作答 → 交卷 → 成绩单。
//!
//! 运行前提：已执行 `cd web && bun run build`，使 rust-embed 能打包 `web/dist`。
//! 运行命令：`cargo test -p potato-api --test live_smoke -- --ignored --nocapture`

use std::sync::Arc;
use std::time::Duration;

use potato_api::config::AppConfig;
use potato_api::state::JobContextImpl;
use potato_api::{app_router, AppState};
use potato_db::{DbConn, RunMode};
use potato_entity::enums::{Difficulty, QuestionType};
use potato_jobs::JobScheduler;
use potato_queue::ScoreQueue;
use potato_store::MemoryStore;
use serde_json::{json, Value};

async fn setup() -> (u16, String, AppState) {
    let db = DbConn::connect_with_mode(RunMode::Standalone, "sqlite::memory:", false, false)
        .await
        .expect("连接内存库");
    db.migrate().await.expect("执行迁移");
    let config = AppConfig::default();
    let state = AppState::new(
        db.conn.clone(),
        Arc::new(MemoryStore::new()),
        ScoreQueue::new(64),
        config,
    );

    let bank = potato_db::repos::bank::create(&db.conn, "冒烟题库", None)
        .await
        .expect("建题库");
    let question = potato_db::repos::question::create(
        &db.conn,
        potato_db::repos::question::NewQuestion {
            bank_id: bank.id,
            qtype: QuestionType::Radio,
            stem: "单选题题干".to_owned(),
            score_x100: 10000,
            analysis: None,
            difficulty: Difficulty::Easy,
            options: vec![
                potato_db::repos::question::NewOption {
                    label: "A".to_owned(),
                    content: "正确项".to_owned(),
                    is_correct: true,
                    sort: 1,
                },
                potato_db::repos::question::NewOption {
                    label: "B".to_owned(),
                    content: "错误项".to_owned(),
                    is_correct: false,
                    sort: 2,
                },
            ],
        },
    )
    .await
    .expect("建题目");
    let paper = potato_db::repos::paper::create(&db.conn, "冒烟试卷", 10000)
        .await
        .expect("建试卷");
    potato_db::repos::paper::save(
        &db.conn,
        paper.id,
        "冒烟试卷",
        10000,
        false,
        false,
        vec![potato_db::repos::paper::PartInput {
            kind: potato_core::sampling::PartKind::Fixed,
            question_id: Some(question.question.id),
            adhoc_snapshot: None,
            score_x100: Some(10000),
            bank_id: None,
            question_type: None,
            difficulty: None,
            count: None,
            per_score_x100: None,
            sort: 1,
        }],
        false,
    )
    .await
    .expect("保存试卷");
    let hash = argon2_hash("exam2026");
    let now = chrono::Utc::now();
    let earliest = (now - chrono::Duration::hours(1)).to_rfc3339();
    let latest = (now + chrono::Duration::hours(1)).to_rfc3339();
    let exam = potato_db::repos::exam::create(
        &db.conn,
        potato_db::repos::exam::NewExam {
            name: "冒烟考试".to_owned(),
            session_name: "第 1 场".to_owned(),
            paper_id: paper.id,
            earliest_enter_at: earliest,
            latest_enter_at: latest,
            duration_minutes: 60,
            notice: None,
            pass_score_x100: 6000,
            unified_password_hash: hash,
            multi_score_strategy: None,
        },
    )
    .await
    .expect("建考试");
    potato_db::repos::exam::add_candidate(&db.conn, exam.id, "张伟", "A001", None)
        .await
        .expect("加名单");
    let frozen = potato_db::repos::paper::freeze(&db.conn, paper.id)
        .await
        .expect("冻结试卷");
    let template = serde_json::to_string(&frozen).expect("序列化模板");
    potato_db::repos::exam::publish(&db.conn, exam.id, &template, true)
        .await
        .expect("发布考试");
    let ctx = Arc::new(JobContextImpl { state: state.clone() });
    let scheduler = JobScheduler::new(ctx);
    let _job = scheduler.spawn();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("绑定端口");
    let port = listener.local_addr().expect("本地地址").port();
    let router = app_router(state.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    (port, exam.public_id.clone(), state)
}

fn argon2_hash(password: &str) -> String {
    use argon2::password_hash::PasswordHasher;
    argon2::Argon2::default()
        .hash_password(password.as_bytes())
        .expect("生成口令哈希")
        .to_string()
}

fn is_ulid(s: &str) -> bool {
    s.len() == 26 && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

async fn envelope(resp: reqwest::Response) -> Value {
    let status = resp.status();
    let body: Value = resp.json().await.expect("响应为 JSON");
    assert_eq!(body["code"], 0, "status={status} body={body}");
    body
}

#[tokio::test]
#[ignore = "需要本地跑通考生端 live 流程；见文件头运行命令"]
async fn candidate_live_smoke() {
    let (port, public_id, state) = setup().await;
    let base = format!("http://127.0.0.1:{port}");
    let client = reqwest::Client::new();

    let index = client.get(format!("{base}/")).send().await.expect("前端首页");
    assert_eq!(index.status(), 200);
    let index_body = index.text().await.expect("首页内容");
    assert!(index_body.contains("<div id=\"root\""), "首页缺少挂载点");
    let spa = client.get(format!("{base}/e/{public_id}")).send().await.expect("考生链接");
    assert_eq!(spa.status(), 200);
    let asset_path = index_body
        .split("src=\"./")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .map(|s| format!("/{s}"))
        .expect("首页引用了 JS 资源");
    let asset = client.get(format!("{base}{asset_path}")).send().await.expect("静态资源");
    assert_eq!(asset.status(), 200, "资源未嵌入: {asset_path}");

    let entry = envelope(
        client
            .get(format!("{base}/api/exam/entry/{public_id}"))
            .send()
            .await
            .expect("入场请求"),
    )
    .await;
    let data = &entry["data"];
    assert!(data["notices"].as_array().map(|a| !a.is_empty()).unwrap_or(false));

    let login = envelope(
        client
            .post(format!("{base}/api/exam/login"))
            .json(&json!({"public_id": public_id, "account": "A001", "password": "exam2026"}))
            .send()
            .await
            .expect("登录请求"),
    )
    .await;
    let sid = login["data"]["sid"].as_str().expect("返回会话 sid").to_owned();
    assert!(is_ulid(&sid));
    let attempt_id = login["data"]["attempt_id"].as_str().expect("返回答卷标识").to_owned();
    assert!(is_ulid(&attempt_id));
    assert_eq!(login["data"]["finished"], false);
    let auth = client.clone();
    let sid_header = sid.clone();

    let session = envelope(
        auth.get(format!("{base}/api/exam/session"))
            .header("X-Session-Id", &sid_header)
            .send().await.expect("会话请求"),
    ).await;
    assert_eq!(session["data"]["attempt_id"], attempt_id);

    let paper = envelope(
        auth.get(format!("{base}/api/exam/paper"))
            .header("X-Session-Id", &sid_header)
            .send().await.expect("试卷请求"),
    ).await;
    let items = paper["data"]["items"].as_array().expect("试卷为对象且含 items");
    assert_eq!(items.len(), 1);
    let q = &items[0];
    assert!(is_ulid(q["public_id"].as_str().expect("题目标识")), "题目标识不是 ULID: {q}");
    assert!(is_ulid(q["item_public_id"].as_str().expect("作答项标识")));
    assert!(q.get("answer").is_none() && q.get("analysis").is_none(), "试卷泄漏答案字段");
    assert!(q.get("is_correct").is_none(), "试卷选项泄漏正确性");
    let option_label = q["options"][0]["label"].as_str().expect("选项 label").to_owned();

    let item_id = q["item_public_id"].as_str().unwrap().to_owned();
    envelope(
        auth.put(format!("{base}/api/exam/answers/{item_id}"))
            .header("X-Session-Id", &sid_header)
            .json(&json!({"answer": [option_label]}))
            .send().await.expect("保存答案"),
    ).await;

    envelope(
        auth.post(format!("{base}/api/exam/events"))
            .header("X-Session-Id", &sid_header)
            .json(&json!({"type": "switch_screen", "detail": "smoke"}))
            .send().await.expect("记录事件"),
    ).await;

    envelope(
        auth.post(format!("{base}/api/exam/submit"))
            .header("X-Session-Id", &sid_header)
            .send().await.expect("交卷"),
    ).await;

    let sheet = potato_db::repos::sheet::find_sheet_by_public_id(&state.db, &attempt_id)
        .await
        .expect("查答卷")
        .expect("答卷存在");
    potato_db::repos::sheet::score_sheet(&state.db, sheet.id, "no_partial")
        .await
        .expect("判分任务");

    let mut result = None;
    for _ in 0..20 {
        let resp = auth.get(format!("{base}/api/exam/result"))
            .header("X-Session-Id", &sid_header)
            .send().await.expect("成绩单请求");
        let body: Value = resp.json().await.expect("成绩单 JSON");
        if body["code"] == 0 && body["data"]["status"] == "graded" {
            result = Some(body);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let result = result.expect("判分完成后应返回 graded");
    assert_eq!(result["data"]["name"], "张伟");
    assert_eq!(result["data"]["session_name"], "第 1 场");
    assert_eq!(result["data"]["exam_name"], "冒烟考试");
    assert_eq!(result["data"]["total_score"], 100.0);
    assert_eq!(result["data"]["is_pass"], true);
    assert_eq!(result["data"]["switches"], 1);

    let exam_model = potato_db::repos::exam::find_by_public_id(&state.db, &public_id)
        .await
        .expect("查考试")
        .expect("考试存在");
    potato_db::repos::exam::close(&state.db, exam_model.id, false)
        .await
        .expect("结束考试");
    let relogin = envelope(
        client
            .post(format!("{base}/api/exam/login"))
            .json(&json!({"public_id": public_id, "account": "A001", "password": "exam2026"}))
            .send()
            .await
            .expect("二次登录"),
    )
    .await;
    assert_eq!(relogin["data"]["finished"], true, "考试结束后二次进入应直接看成绩单");
    let sid2 = relogin["data"]["sid"].as_str().unwrap();
    let result2 = envelope(
        client.get(format!("{base}/api/exam/result"))
            .header("X-Session-Id", sid2)
            .send().await.expect("二次成绩单"),
    ).await;
    assert_eq!(result2["data"]["total_score"], 100.0);
}
