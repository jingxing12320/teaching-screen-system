use crate::{
    ApiError, AppState, Result, array, config, db, files, id, integer, number, required, text,
};
use chrono::Datelike;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
const FIELDS: &[&str] = &[
    "title",
    "mentor",
    "member_count",
    "status",
    "year",
    "excellent",
    "description",
    "students_json",
    "team_members_json",
    "cover_url",
    "paper_url",
    "paper_filename",
    "video_url",
    "video_filename",
    "project_start_date",
    "project_end_date",
    "updated_at",
];
pub fn enrich(mut row: Value) -> Value {
    row["team_members"] =
        serde_json::from_str(text(&row, "team_members_json")).unwrap_or(json!([]));
    row
}
pub fn list(db: &Connection, year: Option<i64>) -> Result<Vec<Value>> {
    let args = year.map(|y| vec![json!(y)]).unwrap_or_default();
    let clause = if year.is_some() { "WHERE year=?" } else { "" };
    Ok(db::query(db,&format!("SELECT * FROM projects {clause} ORDER BY CASE status WHEN 'ongoing' THEN 2 WHEN 'reviewing' THEN 1 ELSE 0 END DESC,id DESC"),&args)?.into_iter().map(enrich).collect())
}
pub fn detail(db: &Connection, n: i64) -> Result<Value> {
    Ok(enrich(db::one(
        db,
        "SELECT * FROM projects WHERE id=?",
        &[n.into()],
    )?))
}
fn prepare(db: &Connection, b: &Value, old: Option<&Value>) -> Result<Value> {
    let mut row = b.clone();
    if !row.is_object() {
        return Err(ApiError::bad("需要对象"));
    }
    if old.is_none() {
        required(b, "title")?;
        required(b, "mentor")?;
        if row.get("status").is_none() {
            row["status"] = json!("reviewing");
        }
        if row.get("year").is_none() {
            row["year"] = json!(
                crate::time::date(&config::get(db, "semesterStartMondayISO", "2025-09-01")?)?
                    .year()
            );
        }
        if row.get("member_count").is_none() {
            row["member_count"] = json!(0);
        }
    }
    for key in ["title", "mentor"] {
        if row.get(key).is_some() {
            required(&row, key)?;
        }
    }
    if row.get("status").is_some()
        && !["reviewing", "ongoing", "done"].contains(&text(&row, "status"))
    {
        return Err(ApiError::bad("无效项目状态"));
    }
    if row.get("year").is_some() {
        integer(&row, "year", 1900, 9999)?;
    }
    if row.get("member_count").is_some() {
        integer(&row, "member_count", 0, 1000000)?;
    }
    for (key, col) in [
        ("students", "students_json"),
        ("team_members", "team_members_json"),
    ] {
        if let Some(v) = row.get(key) {
            if !v.is_array() {
                return Err(ApiError::bad(format!("{key} 必须为数组")));
            }
            row[col] = json!(v.to_string());
        }
    }
    if let Some(old) = old {
        let now = chrono::Utc::now().to_rfc3339();
        if row["excellent"] == true {
            row["status"] = json!("done");
        }
        if row["status"] == "ongoing"
            && old["project_start_date"].is_null()
            && row.get("project_start_date").is_none()
        {
            row["project_start_date"] = json!(now);
        }
        if row["status"] == "done"
            && old["project_end_date"].is_null()
            && row.get("project_end_date").is_none()
        {
            row["project_end_date"] = json!(now);
        }
        row["updated_at"] = json!(now);
    }
    Ok(row)
}
fn create(db: &Connection, b: &Value) -> Result<Value> {
    let row = prepare(db, b, None)?;
    let n = db::insert(db, "projects", &row, FIELDS)?;
    detail(db, n)
}
pub fn handle(
    db: &Connection,
    state: &AppState,
    m: &str,
    p: &[&str],
    q: &HashMap<String, String>,
    b: &Value,
) -> Result<Value> {
    match (m, p.get(1).copied()) {
        ("GET", None) => Ok(json!(list(
            db,
            q.get("year")
                .map(|s| s.parse::<i64>().map_err(|_| ApiError::bad("无效年份")))
                .transpose()?
        )?)),
        ("POST", None) => {
            integer(b, "member_count", 0, 1000000)?;
            create(db, b)
        }
        ("GET", Some("years")) => Ok(json!(
            db::query(
                db,
                "SELECT DISTINCT year FROM projects ORDER BY year DESC",
                &[]
            )?
            .iter()
            .map(|r| r["year"].clone())
            .collect::<Vec<_>>()
        )),
        ("POST", Some("batch")) => {
            let mut results = vec![];
            let mut errors = vec![];
            for (index, b) in array(b, "projects")?.iter().enumerate() {
                let result = (|| {
                    let mut row = b.clone();
                    required(&row, "title")?;
                    required(&row, "mentor")?;
                    let members: Vec<Value> = if let Some(s) = b["team_members"].as_str() {
                        s.split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|s| json!(s))
                            .collect()
                    } else {
                        array(b, "team_members")?.clone()
                    };
                    if members.is_empty() {
                        return Err(ApiError::bad("团队成员必填"));
                    }
                    row["member_count"] = json!(members.len());
                    row["team_members"] = json!(members);
                    if row.get("year").is_none() {
                        row["year"] = json!(crate::time::today().year());
                    }
                    let mut sorted = members.iter().map(Value::to_string).collect::<Vec<_>>();
                    sorted.sort();
                    for other in db::query(
                        db,
                        "SELECT * FROM projects WHERE title=? AND year=?",
                        &[row["title"].clone(), row["year"].clone()],
                    )? {
                        let mut existing = enrich(other)["team_members"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default()
                            .iter()
                            .map(Value::to_string)
                            .collect::<Vec<_>>();
                        existing.sort();
                        if existing == sorted {
                            return Err(ApiError::bad("已存在完全相同的项目"));
                        }
                    }
                    create(db, &row)
                })();
                match result {
                    Ok(r) => results.push(r),
                    Err(e) => errors.push(format!("第{}行：{}", index + 1, e.1)),
                }
            }
            Ok(
                json!({"success":results.len(),"failed":errors.len(),"results":results,"errors":errors}),
            )
        }
        ("POST", Some("clear-projects")) => {
            let count = if b.get("year").is_some() {
                db::exec(
                    db,
                    "DELETE FROM projects WHERE year=?",
                    &[b["year"].clone()],
                )?
            } else {
                db::exec(db, "DELETE FROM projects", &[])?
            };
            Ok(
                json!({"success":true,"deletedCount":count,"message":format!("已删除 {count} 条项目记录")}),
            )
        }
        ("POST", Some("clear-all-data")) => {
            for row in list(db, None)? {
                remove_media(state, &row)?;
            }
            db.execute_batch("DELETE FROM projects; DELETE FROM sessions; DELETE FROM banner; DELETE FROM classes;")?;
            Ok(json!({"success":true,"message":"所有业务数据已清空，配置信息已保留"}))
        }
        ("POST", Some("clear-all-videos")) => {
            let rows = db::query(
                db,
                "SELECT * FROM projects WHERE video_url IS NOT NULL",
                &[],
            )?;
            let mut count = 0;
            for row in &rows {
                if files::remove_local(state, text(row, "video_url"))? {
                    count += 1;
                }
            }
            db::exec(
                db,
                "UPDATE projects SET video_url=NULL,video_filename=NULL",
                &[],
            )?;
            Ok(
                json!({"success":true,"message":format!("已删除 {} 个项目的视频，共删除 {count} 个视频文件",rows.len())}),
            )
        }
        ("POST", Some("fix-all-paper-urls")) => {
            let rows = list(db, None)?;
            let mut results = vec![];
            let mut papers = 0;
            for row in &rows {
                if !text(row, "paper_url").is_empty() {
                    papers += 1;
                    let result = fix_paper(db, row)?;
                    if result["old_url"] != result["new_url"] {
                        results.push(result);
                    }
                }
            }
            Ok(
                json!({"message":"批量修复PDF URL完成","total_projects":rows.len(),"projects_with_papers":papers,"fixed_count":results.len(),"error_count":0,"results":results}),
            )
        }
        (_, Some(s)) => {
            let n = id(s)?;
            let old = detail(db, n)?;
            if p.get(2) == Some(&"fix-paper-url") && m == "PATCH" {
                return fix_paper(db, &old);
            }
            if p.len() != 2 {
                return Err(ApiError::not_found("接口不存在"));
            }
            match m {
                "GET" => Ok(old),
                "PATCH" => {
                    let row = prepare(db, b, Some(&old))?;
                    db::update(db, "projects", n, &row, FIELDS)?;
                    detail(db, n)
                }
                "DELETE" => {
                    if q.get("purgeImages").map(String::as_str) == Some("true") {
                        remove_media(state, &old)?;
                    }
                    db::exec(db, "DELETE FROM projects WHERE id=?", &[n.into()])?;
                    Ok(old)
                }
                _ => Err(ApiError::not_found("接口不存在")),
            }
        }
        _ => Err(ApiError::not_found("接口不存在")),
    }
}
fn remove_media(state: &AppState, row: &Value) -> Result<()> {
    for key in ["cover_url", "paper_url", "video_url"] {
        if !text(row, key).is_empty() {
            files::remove_local(state, text(row, key))?;
        }
    }
    Ok(())
}
fn fix_paper(db: &Connection, row: &Value) -> Result<Value> {
    let old = text(row, "paper_url");
    let mut new = files::decode(old)?;
    if !new.starts_with("/uploads/") {
        new = format!(
            "/uploads/projects/{}/{}/{}",
            number(row, "year"),
            text(row, "title"),
            text(row, "paper_filename")
        );
    }
    db::update(
        db,
        "projects",
        number(row, "id"),
        &json!({"paper_url":new}),
        &["paper_url"],
    )?;
    Ok(
        json!({"id":row["id"],"title":row["title"],"message":"论文链接已修复","old_url":old,"new_url":new,"paper_url":new}),
    )
}
