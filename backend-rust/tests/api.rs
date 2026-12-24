use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use teaching_screen_server::{AppState, app, db};
use tempfile::TempDir;
use tower::ServiceExt;

fn fixture() -> (TempDir, AppState, Router) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    for name in ["admin-frontend", "big-screen-frontend"] {
        std::fs::create_dir_all(root.join(name).join("dist")).unwrap();
        std::fs::write(
            root.join(name).join("dist/index.html"),
            "<!doctype html><title>test</title>",
        )
        .unwrap();
    }
    let state = AppState::open(root.clone(), root.join("data"), root.join("data/app.db")).unwrap();
    {
        let db = state.db.lock().unwrap();
        for (token, subject, role) in
            std::iter::once(("test-admin".to_owned(), "admin".to_owned(), "admin"))
                .chain((0..100).map(|i| (format!("test-s{i}"), format!("s{i}"), "student")))
                .chain([
                    ("test-s".into(), "s".into(), "student"),
                    ("test-a".into(), "a".into(), "student"),
                    ("test-b".into(), "b".into(), "student"),
                    ("test-c".into(), "c".into(), "student"),
                ])
        {
            db.execute(
                "INSERT INTO auth_session VALUES (?,?,?,unixepoch()+3600)",
                rusqlite::params![
                    teaching_screen_server::auth::token_hash(&token),
                    subject,
                    role
                ],
            )
            .unwrap();
        }
    }
    (dir, state.clone(), app(state))
}
async fn call(router: &Router, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let token = body
        .get("studentId")
        .and_then(Value::as_str)
        .map(|id| format!("test-{id}"))
        .unwrap_or_else(|| "test-admin".into());
    let request = Request::builder()
        .header("cookie", format!("teaching_session={token}"))
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(if body.is_null() {
            Body::empty()
        } else {
            Body::from(body.to_string())
        })
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let value =
        serde_json::from_slice(&bytes).unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes)));
    (status, value)
}
async fn ok(router: &Router, method: &str, path: &str, body: Value) -> Value {
    let (s, v) = call(router, method, path, body).await;
    assert!(s.is_success(), "{method} {path}: {s} {v}");
    v
}
async fn create_activity(router: &Router, capacity: u32, slots: Value) -> (i64, Vec<Value>) {
    let r = ok(
        router,
        "POST",
        "/api/reservations/create",
        json!({"title":"实验预约","capacity":capacity,"slots":slots}),
    )
    .await;
    let n = r["data"]["activityId"].as_i64().unwrap();
    let current = ok(router, "GET", "/api/reservations/current", Value::Null).await;
    (n, current["data"]["slots"].as_array().unwrap().clone())
}

#[tokio::test]
async fn configuration_persistence_and_spa() {
    let (dir, state, router) = fixture();
    assert_eq!(
        ok(&router, "GET", "/api/labs", Value::Null)
            .await
            .as_array()
            .unwrap()
            .len(),
        5
    );
    for path in [
        "/health",
        "/admin/",
        "/admin/projects",
        "/screen/",
        "/screen/nested",
        "/api/config/all-config",
        "/api/config/visualization",
        "/api/settings/config",
    ] {
        ok(&router, "GET", path, Value::Null).await;
    }
    assert_eq!(
        ok(
            &router,
            "PUT",
            "/api/config/semesterStart",
            json!({"date":"2026-12-27"})
        )
        .await["semesterStartMonday"],
        "2026-12-21"
    );
    ok(&router,"PUT","/api/announcement/banner",json!({"content":"保留公告","level":"warning","visible":true,"scrollable":true,"scrollTime":20})).await;
    ok(&router,"POST","/api/settings/config",json!({"middleCharts":{"0":"line","1":"pie"},"kpi":{"selected":["projectCount","labCount","attendance"]}})).await;
    drop(router);
    drop(state);
    let root = dir.path().to_owned();
    let reopened =
        app(AppState::open(root.clone(), root.join("data"), root.join("data/app.db")).unwrap());
    assert_eq!(
        ok(&reopened, "GET", "/api/announcement/banner", Value::Null).await["content"],
        "保留公告"
    );
    assert_eq!(
        ok(&reopened, "GET", "/api/settings/config", Value::Null).await["middleCharts"],
        json!(["line", "pie"])
    );
    assert_eq!(
        call(
            &reopened,
            "PUT",
            "/api/config/semesterStart",
            json!({"date":"2026-02-30"})
        )
        .await
        .0,
        400
    );
}

#[tokio::test]
async fn timetable_atomic_replace_and_render_statistics() {
    let (_dir, _state, router) = fixture();
    ok(
        &router,
        "PUT",
        "/api/config/semesterStart",
        json!({"date":"2026-12-21"}),
    )
    .await;
    ok(
        &router,
        "POST",
        "/api/classes",
        json!({"name":"计算机1班","major":"计算机","student_count":30}),
    )
    .await;
    let row = json!({"date":"2026-12-21","period":1,"course":"电路实验","teacher":"张老师","classNames":"计算机1班","duration":2});
    let path = "/api/labs/1/timetable?date=2026-12-22";
    let week = ok(&router, "PUT", path, json!({"sessions":[row.clone()]})).await;
    assert_eq!(week["days"][0]["slots"][0]["session"]["planned"], 30);
    let mut invalid = row.clone();
    invalid["date"] = json!("2026-12-28");
    assert_eq!(
        call(&router, "PUT", path, json!({"sessions":[invalid]}))
            .await
            .0,
        400
    );
    assert_eq!(
        call(&router, "PUT", path, json!({"sessions":[row.clone(),row]}))
            .await
            .0,
        400
    );
    assert_eq!(ok(&router, "GET", path, Value::Null).await, week);
    let render = ok(&router, "GET", "/api/render?date=2026-12-22", Value::Null).await;
    assert_eq!(render["kpi"]["attendance"], 30);
    assert_eq!(render["kpi"]["totalClassHours"], 2);
    assert_eq!(render["kpi"]["involvedMajors"], 1);
    assert_eq!(render["heatmap"]["matrix"][0][0], 1);
    assert_eq!(
        render["chartData"]["courseMajorDistribution"],
        json!([{"name":"计算机","value":30}])
    );
    assert_eq!(
        render["chartData"]["majorCourseStackedAll"]["series"][0]["data"],
        json!([2])
    );
    let daily = ok(
        &router,
        "GET",
        "/api/lab-schedule/1/schedule?date=2026-12-21",
        Value::Null,
    )
    .await;
    assert_eq!(daily["data"]["schedule"][0]["time"], "08:00-09:50");
}

#[tokio::test]
async fn batch_import_dry_run_and_project_lifecycle() {
    let (_dir, _state, router) = fixture();
    let row = json!({"date":"2026-12-21","period":1,"course":"实验","teacher":"老师","lab":"西116","planned":12});
    let batch = json!({"sessions":[row]});
    ok(
        &router,
        "POST",
        "/api/labs/1/timetable/batch?dryRun=true",
        batch.clone(),
    )
    .await;
    assert_eq!(
        ok(&router, "GET", "/api/labs/courses", Value::Null).await,
        json!([])
    );
    assert_eq!(
        ok(
            &router,
            "POST",
            "/api/labs/1/timetable/batch",
            batch.clone()
        )
        .await["inserted"],
        1
    );
    assert_eq!(
        ok(&router, "POST", "/api/labs/1/timetable/batch", batch).await["updated"],
        1
    );
    let p=ok(&router,"POST","/api/projects",json!({"title":"测试项目","mentor":"导师","member_count":2,"team_members":["甲","乙"],"year":2026})).await;
    let path = format!("/api/projects/{}", p["id"]);
    let updated = ok(&router, "PATCH", &path, json!({"excellent":true})).await;
    assert_eq!(updated["status"], "done");
    assert!(updated["project_end_date"].is_string());
    assert_eq!(updated["team_members"], json!(["甲", "乙"]));
    let result=ok(&router,"POST","/api/projects/batch",json!({"projects":[{"title":"测试项目","mentor":"导师","team_members":"乙,甲","year":2026}]})).await;
    assert_eq!(result["failed"], 1);
    ok(&router, "DELETE", &path, Value::Null).await;
    assert_eq!(call(&router, "GET", &path, Value::Null).await.0, 404);
}

#[tokio::test]
async fn voting_is_atomic_scoped_and_deduplicated() {
    let (_dir, state, router) = fixture();
    let (a, slots) = create_activity(&router, 2, json!(["周一", "周二"])).await;
    let (_, other) = create_activity(&router, 2, json!(["周三"])).await;
    let path = format!("/api/reservations/{a}/vote");
    assert_eq!(
        ok(
            &router,
            "POST",
            &path,
            json!({"studentId":"s1","slotIds":[slots[0]["id"],slots[0]["id"]]})
        )
        .await["data"]["count"],
        1
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &path,
            json!({"studentId":"s1","slots":[other[0]["id"]]})
        )
        .await
        .0,
        400
    );
    let db = state.db.lock().unwrap();
    let votes = db::query(&db, "SELECT * FROM student_vote", &[]).unwrap();
    assert_eq!(votes.len(), 1);
    assert_eq!(votes[0]["timeSlotId"], slots[0]["id"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn scramble_never_oversells_or_books_twice() {
    let (_dir, state, router) = fixture();
    let (a, slots) = create_activity(&router, 3, json!(["周一"])).await;
    ok(
        &router,
        "POST",
        &format!("/api/reservations/{a}/settle"),
        json!({}),
    )
    .await;
    let mut tasks = vec![];
    for i in 0..24 {
        let router = router.clone();
        let sid = slots[0]["id"].clone();
        tasks.push(tokio::spawn(async move {
            call(
                &router,
                "POST",
                &format!("/api/reservations/{a}/scramble"),
                json!({"studentId":format!("s{}",i%8),"slotId":sid}),
            )
            .await
            .0
        }));
    }
    let mut success = 0;
    for t in tasks {
        if t.await.unwrap().is_success() {
            success += 1;
        }
    }
    assert_eq!(success, 3);
    let db = state.db.lock().unwrap();
    let rows = db::query(&db, "SELECT * FROM reservation_record", &[]).unwrap();
    assert_eq!(rows.len(), 3);
    let unique: std::collections::HashSet<_> = rows
        .iter()
        .map(|r| r["studentId"].as_str().unwrap())
        .collect();
    assert_eq!(unique.len(), 3);
    assert_eq!(
        db::one(&db, "SELECT currentBooked FROM time_slot", &[]).unwrap()["currentBooked"],
        3
    );
}

#[tokio::test]
async fn failed_record_insert_rolls_back_capacity() {
    let (_dir, state, router) = fixture();
    let (a, slots) = create_activity(&router, 2, json!(["周一"])).await;
    ok(
        &router,
        "POST",
        &format!("/api/reservations/{a}/settle"),
        json!({}),
    )
    .await;
    state.db.lock().unwrap().execute_batch("CREATE TRIGGER fail_record BEFORE INSERT ON reservation_record BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("/api/reservations/{a}/scramble"),
            json!({"studentId":"s","slotId":slots[0]["id"]})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        db::one(
            &state.db.lock().unwrap(),
            "SELECT currentBooked FROM time_slot",
            &[]
        )
        .unwrap()["currentBooked"],
        0
    );
}

#[tokio::test]
async fn lottery_assigns_once_and_tie_preserves_manual_state() {
    let (_dir, _state, router) = fixture();
    let (a, slots) = create_activity(&router, 1, json!(["周一", "周二"])).await;
    for s in ["s1", "s2", "s3"] {
        ok(
            &router,
            "POST",
            &format!("/api/reservations/{a}/vote"),
            json!({"studentId":s,"slots":slots.iter().map(|s|s["id"].clone()).collect::<Vec<_>>()}),
        )
        .await;
    }
    assert_eq!(
        ok(
            &router,
            "POST",
            &format!("/api/reservations/{a}/settle"),
            json!({})
        )
        .await["data"]["luckyCount"],
        2
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("/api/reservations/{a}/settle"),
            json!({})
        )
        .await
        .0,
        400
    );
    let (b, slots) = create_activity(&router, 1, json!(["1", "2", "3", "4", "5", "6"])).await;
    ok(
        &router,
        "POST",
        &format!("/api/reservations/{b}/vote"),
        json!({"studentId":"s1","slots":slots.iter().map(|s|s["id"].clone()).collect::<Vec<_>>()}),
    )
    .await;
    ok(
        &router,
        "POST",
        &format!("/api/reservations/{b}/settle"),
        json!({}),
    )
    .await;
    assert_eq!(
        ok(&router, "GET", "/api/reservations/current", Value::Null).await["data"]["activity"]["status"],
        "PENDING_ADMIN"
    );
}

#[tokio::test]
async fn chinese_media_range_upload_delete_and_traversal() {
    let (_dir, state, router) = fixture();
    let p = ok(
        &router,
        "POST",
        "/api/projects",
        json!({"title":"中文项目","mentor":"导师","member_count":1}),
    )
    .await;
    let body = "--boundary\r\nContent-Disposition: form-data; name=\"paper\"; filename=\"测试.pdf\"\r\nContent-Type: application/pdf\r\n\r\n%PDF-test-data\r\n--boundary--\r\n";
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .header("cookie", "teaching_session=test-admin")
                .method("POST")
                .uri(format!("/api/projects/{}/papers", p["id"]))
                .header("content-type", "multipart/form-data; boundary=boundary")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let uploaded: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(uploaded["paper_filename"], "测试.pdf");
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .header("cookie", "teaching_session=test-admin")
                .uri(format!("/api/projects/{}/paper", p["id"]))
                .header("range", "bytes=0-4")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 206);
    assert_eq!(response.headers()["content-range"], "bytes 0-4/14");
    assert_eq!(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap()[..],
        b"%PDF-"
    );
    for path in [
        "/uploads/%2e%2e/app.db",
        "/uploads/%252e%252e/app.db",
        "/uploads/C%3A/windows/win.ini",
    ] {
        assert!(!call(&router, "GET", path, Value::Null).await.0.is_success());
    }
    ok(
        &router,
        "DELETE",
        &format!("/api/projects/{}/papers", p["id"]),
        Value::Null,
    )
    .await;
    assert_eq!(
        call(
            &router,
            "GET",
            &format!("/api/projects/{}/paper", p["id"]),
            Value::Null
        )
        .await
        .0,
        404
    );
    assert!(state.data.join("app.db").exists());
}

#[test]
fn seasonal_boundaries_and_shanghai_week() {
    use teaching_screen_server::time::*;
    for (d, start) in [
        ("2026-04-30", "14:00"),
        ("2026-05-01", "14:30"),
        ("2026-10-07", "14:30"),
        ("2026-10-08", "14:00"),
    ] {
        assert_eq!(periods(date(d).unwrap())[4]["start"], start);
    }
    assert_eq!(
        monday(date("2027-01-03").unwrap()).to_string(),
        "2026-12-28"
    );
    assert!(date("2026-02-30").is_err());
}

#[tokio::test]
async fn season_and_calendar_settings_apply_atomically() {
    let (_dir, _state, router) = fixture();
    ok(
        &router,
        "PUT",
        "/api/configs/season",
        json!({"summerStart":"2026-03-31T16:00:00.000Z","summerEnd":"2026-10-07"}),
    )
    .await;
    let week = ok(
        &router,
        "GET",
        "/api/labs/1/timetable?date=2026-04-01",
        Value::Null,
    )
    .await;
    assert_eq!(week["periods"][4]["start"], "14:30");
    let overrides = json!({"overrides":[{"date":"2026-12-21","type":"off"}]});
    let original = ok(&router, "POST", "/api/config/calendar", overrides).await;
    assert_eq!(
        call(
            &router,
            "POST",
            "/api/config/calendar",
            json!({"reset":true,"overrides":[{"date":"2026-12-22","type":"invalid"}]})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        ok(&router, "GET", "/api/config/calendar", Value::Null).await,
        original
    );
    assert_eq!(
        call(
            &router,
            "GET",
            "/api/render?dataAnalysisConfig=bad",
            Value::Null
        )
        .await
        .0,
        400
    );
    assert_eq!(
        call(&router, "GET", "/api/nonexistent", Value::Null)
            .await
            .0,
        404
    );
}

#[tokio::test]
async fn existing_typeorm_database_is_readable_without_modifying_source() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let original = root.join("backend/data/app.db");
    if !original.exists() {
        return;
    }
    let source = rusqlite::Connection::open_with_flags(
        &original,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let original_count: i64 = source
        .query_row("SELECT count(*) FROM projects", [], |r| r.get(0))
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("app.db");
    source
        .execute("VACUUM INTO ?", [target.to_str().unwrap()])
        .unwrap();
    let state = AppState::open(root, dir.path().to_owned(), target).unwrap();
    let router = app(state);
    let projects = ok(&router, "GET", "/api/projects", Value::Null).await;
    assert_eq!(projects.as_array().unwrap().len() as i64, original_count);
    for p in [
        "/api/render?date=2026-12-22",
        "/api/labs/1/timetable?date=2026-12-22",
        "/api/classes",
        "/api/reservations/current",
        "/api/config/all-config",
        "/api/settings/config",
    ] {
        ok(&router, "GET", p, Value::Null).await;
    }
}

async fn raw(
    router: &Router,
    method: &str,
    path: &str,
    body: Value,
    cookie: Option<&str>,
) -> (StatusCode, Value, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(cookie) = cookie {
        request = request.header("cookie", cookie);
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let cookie = response
        .headers()
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        cookie,
    )
}
#[tokio::test]
async fn authentication_roles_expiry_and_csrf() {
    let (_dir, state, router) = fixture();
    assert_eq!(
        raw(
            &router,
            "POST",
            "/api/classes",
            json!({"name":"unauthorized"}),
            None
        )
        .await
        .0,
        401
    );
    assert_eq!(
        raw(
            &router,
            "GET",
            "/api/reservations/1/records",
            Value::Null,
            None
        )
        .await
        .0,
        401
    );
    assert_eq!(
        raw(
            &router,
            "POST",
            "/api/classes",
            json!({}),
            Some("teaching_session=test-s1")
        )
        .await
        .0,
        403
    );
    assert_eq!(
        raw(
            &router,
            "GET",
            "/api/reservations/init-students",
            Value::Null,
            Some("teaching_session=test-admin")
        )
        .await
        .0,
        404
    );
    let request = Request::builder()
        .method("POST")
        .uri("/api/classes")
        .header("origin", "https://untrusted.invalid")
        .header("host", "localhost:3000")
        .header("cookie", "teaching_session=test-admin")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(router.clone().oneshot(request).await.unwrap().status(), 403);
    state
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE auth_session SET expires_at=0 WHERE subject='s1'",
            [],
        )
        .unwrap();
    assert_eq!(
        raw(
            &router,
            "POST",
            "/api/reservations/1/vote",
            json!({}),
            Some("teaching_session=test-s1")
        )
        .await
        .0,
        401
    );
}
#[tokio::test]
async fn identity_is_bound_to_session_and_tie_resolution_is_audited() {
    let (_dir, state, router) = fixture();
    let (activity, slots) =
        create_activity(&router, 3, json!(["1", "2", "3", "4", "5", "6"])).await;
    let body = json!({"studentId":"someone-else","slots":slots.iter().map(|s|s["id"].clone()).collect::<Vec<_>>()});
    assert!(
        raw(
            &router,
            "POST",
            &format!("/api/reservations/{activity}/vote"),
            body,
            Some("teaching_session=test-s1")
        )
        .await
        .0
        .is_success()
    );
    assert_eq!(
        db::one(
            &state.db.lock().unwrap(),
            "SELECT studentId FROM student_vote LIMIT 1",
            &[]
        )
        .unwrap()["studentId"],
        "s1"
    );
    ok(
        &router,
        "POST",
        &format!("/api/reservations/{activity}/settle"),
        json!({}),
    )
    .await;
    let path = format!("/api/reservations/{activity}/resolve-tie");
    let selected: Vec<_> = slots[..5].iter().map(|s| s["id"].clone()).collect();
    assert_eq!(
        call(
            &router,
            "POST",
            &path,
            json!({"slotIds":[1,1,1,1,1],"reason":"重复"})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        raw(
            &router,
            "POST",
            &path,
            json!({"slotIds":selected,"reason":"学生越权"}),
            Some("teaching_session=test-s1")
        )
        .await
        .0,
        403
    );
    ok(
        &router,
        "POST",
        &path,
        json!({"slotIds":selected,"reason":"管理员确认平票结果"}),
    )
    .await;
    assert_eq!(
        call(
            &router,
            "POST",
            &path,
            json!({"slotIds":selected,"reason":"重复裁决"})
        )
        .await
        .0,
        400
    );
    let conn = state.db.lock().unwrap();
    assert_eq!(
        db::one(
            &conn,
            "SELECT status FROM reservation_activity WHERE id=?",
            &[activity.into()]
        )
        .unwrap()["status"],
        "ROUND2_SCRAMBLE"
    );
    assert!(
        db::one(
            &conn,
            "SELECT details FROM audit_log WHERE action LIKE '%resolve-tie'",
            &[]
        )
        .unwrap()["details"]
            .as_str()
            .unwrap()
            .contains("管理员确认")
    );
}
#[tokio::test]
async fn legacy_password_migration_login_logout_and_rate_limit() {
    let (dir, state, router) = fixture();
    state.db.lock().unwrap().execute("INSERT INTO student(studentId,name,password) VALUES ('legacy','旧学生','old-password')",[]).unwrap();
    drop(router);
    drop(state);
    let state = AppState::open(
        dir.path().into(),
        dir.path().join("data"),
        dir.path().join("data/app.db"),
    )
    .unwrap();
    let hash: String = state
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT password FROM student WHERE studentId='legacy'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));
    let router = app(state.clone());
    let (status, _, cookie) = raw(
        &router,
        "POST",
        "/api/reservations/login",
        json!({"studentId":"legacy","password":"old-password"}),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    let cookie = cookie.split(';').next().unwrap();
    assert_eq!(
        raw(&router, "GET", "/api/auth/me", Value::Null, Some(cookie))
            .await
            .1["id"],
        "legacy"
    );
    assert_eq!(
        raw(
            &router,
            "POST",
            "/api/auth/password",
            json!({"currentPassword":"old-password","newPassword":"new-password-long"}),
            Some(cookie)
        )
        .await
        .0,
        204
    );
    assert_eq!(
        raw(&router, "GET", "/api/auth/me", Value::Null, Some(cookie))
            .await
            .0,
        401
    );
    let (_, _, second) = raw(
        &router,
        "POST",
        "/api/reservations/login",
        json!({"studentId":"legacy","password":"new-password-long"}),
        None,
    )
    .await;
    let second = second.split(';').next().unwrap();
    assert_eq!(
        raw(&router, "POST", "/api/auth/logout", json!({}), Some(second))
            .await
            .0,
        204
    );
    assert_eq!(
        raw(&router, "GET", "/api/auth/me", Value::Null, Some(second))
            .await
            .0,
        401
    );
    for _ in 0..5 {
        assert_eq!(
            raw(
                &router,
                "POST",
                "/api/reservations/login",
                json!({"studentId":"legacy","password":"wrong"}),
                None
            )
            .await
            .0,
            401
        );
    }
    assert_eq!(
        raw(
            &router,
            "POST",
            "/api/reservations/login",
            json!({"studentId":"legacy","password":"wrong"}),
            None
        )
        .await
        .0,
        429
    );
}
#[tokio::test]
#[allow(clippy::await_holding_lock)] // Deliberately hold the writer to prove independent readers progress.
async fn backup_restore_media_and_readers_during_writer_lock() {
    let (dir, state, router) = fixture();
    std::fs::write(state.data.join("uploads/sample.txt"), "media").unwrap();
    ok(
        &router,
        "POST",
        "/api/classes",
        json!({"name":"backup-class","student_count":20,"major":"test"}),
    )
    .await;
    let snapshot = teaching_screen_server::maintenance::backup(&state).unwrap();
    assert!(snapshot.join("COMPLETE").exists());
    teaching_screen_server::maintenance::verify(&snapshot.join("app.db")).unwrap();
    let restored = dir.path().join("restored");
    teaching_screen_server::maintenance::copy_tree(&snapshot, &restored).unwrap();
    let recovered =
        AppState::open(dir.path().into(), restored.clone(), restored.join("app.db")).unwrap();
    assert_eq!(
        std::fs::read_to_string(restored.join("uploads/sample.txt")).unwrap(),
        "media"
    );
    assert_eq!(
        db::one(
            &recovered.db.lock().unwrap(),
            "SELECT name FROM classes LIMIT 1",
            &[]
        )
        .unwrap()["name"],
        "backup-class"
    );
    // Public readers use independent WAL connections, even while the writer mutex is occupied.
    let guard = state.db.lock().unwrap();
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        raw(&router, "GET", "/api/labs", Value::Null, None),
    )
    .await
    .unwrap();
    assert_eq!(response.0, 200);
    drop(guard);
    assert_eq!(
        raw(&router, "GET", "/ready", Value::Null, None).await.0,
        200
    );
}
