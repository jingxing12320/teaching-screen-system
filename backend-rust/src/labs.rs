use crate::{ApiError, Result, array, classes, db, id, integer, number, required, text, time};
use chrono::{Datelike, Duration};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
pub fn timetable(db: &Connection, n: i64, day: chrono::NaiveDate) -> Result<Value> {
    let lab = db::one(db, "SELECT * FROM labs WHERE id=?", &[n.into()])?;
    let mon = time::monday(day);
    let sun = mon + Duration::days(6);
    let rows = db::query(
        db,
        "SELECT * FROM sessions WHERE lab_id=? AND date BETWEEN ? AND ? ORDER BY date,period",
        &[n.into(), mon.to_string().into(), sun.to_string().into()],
    )?;
    let periods = crate::config::periods(db, day)?;
    let days:Vec<_>=(0..7).map(|i|{let d=(mon+Duration::days(i)).to_string();let slots:Vec<_>=periods.iter().map(|p|json!({"period":p["p"],"start":p["start"],"end":p["end"],"session":rows.iter().find(|r|r["date"]==d&&r["period"]==p["p"])})).collect();json!({"date":d,"dayOfWeek":i+1,"slots":slots})}).collect();
    Ok(
        json!({"lab":lab,"week":{"monday":mon.to_string(),"sunday":sun.to_string()},"periods":periods,"days":days}),
    )
}
fn normalized(db: &Connection, n: i64, b: &Value) -> Result<Value> {
    let lab = db::one(db, "SELECT * FROM labs WHERE id=?", &[n.into()])?;
    time::date(required(b, "date")?)?;
    let period = integer(b, "period", 1, 8)?;
    required(b, "course")?;
    required(b, "teacher")?;
    let capacity = if b.get("capacity").is_some() {
        integer(b, "capacity", 1, 1000000)?
    } else {
        number(&lab, "capacity")
    };
    let planned = if b.get("planned").is_some() && !b["planned"].is_null() {
        integer(b, "planned", 0, 1000000)?
    } else {
        classes::total(db, text(b, "classNames"))?
    };
    let duration = if b.get("duration").is_some() {
        integer(b, "duration", 1, 8)?
    } else {
        2
    };
    if period + duration > 9 {
        return Err(ApiError::bad("课程不能超过第 8 节"));
    }
    Ok(
        json!({"lab_id":n,"date":b["date"],"period":period,"course":b["course"],"teacher":b["teacher"],"content":b["content"],"planned":planned,"capacity":capacity,"allow_makeup":i64::from(planned<capacity),"duration":duration,"class_names":if text(b,"classNames").is_empty(){Value::Null}else{b["classNames"].clone()}}),
    )
}
const FIELDS: &[&str] = &[
    "lab_id",
    "date",
    "period",
    "course",
    "teacher",
    "content",
    "planned",
    "capacity",
    "allow_makeup",
    "duration",
    "class_names",
];
pub fn handle(
    db: &Connection,
    m: &str,
    p: &[&str],
    q: &HashMap<String, String>,
    b: &Value,
) -> Result<Value> {
    let route = p.join("/");
    match (m, route.as_str()) {
        ("GET", "labs") => Ok(json!(db::query(db, "SELECT * FROM labs ORDER BY id", &[])?)),
        ("GET", "labs/courses") => Ok(json!(
            db::query(
                db,
                "SELECT DISTINCT course FROM sessions WHERE course<>'' ORDER BY course",
                &[]
            )?
            .iter()
            .map(|r| r["course"].clone())
            .collect::<Vec<_>>()
        )),
        ("POST", "labs/clear-timetable") => {
            if b.get("labId").is_some() {
                db::exec(
                    db,
                    "DELETE FROM sessions WHERE lab_id=?",
                    &[b["labId"].clone()],
                )?;
            } else {
                db::exec(db, "DELETE FROM sessions", &[])?;
            }
            Ok(json!({"success":true,"message":"课表数据已删除"}))
        }
        _ => {
            let n = id(p.get(1).copied().unwrap_or(""))?;
            let day = q
                .get("date")
                .map(|s| time::date(s))
                .transpose()?
                .unwrap_or_else(time::today);
            if p.len() == 2 && m == "PATCH" {
                integer(b, "capacity", 1, 1000000)?;
                db::one(db, "SELECT * FROM labs WHERE id=?", &[n.into()])?;
                db::update(db, "labs", n, b, &["capacity"])?;
                return db::one(db, "SELECT * FROM labs WHERE id=?", &[n.into()]);
            }
            if p.first() == Some(&"lab-schedule") && m == "GET" {
                return schedule(db, n, p.get(2).copied().unwrap_or(""), day, q);
            }
            match (m, p.get(2).copied(), p.get(3).copied()) {
                ("GET", Some("timetable"), None) => timetable(db, n, day),
                ("PUT", Some("timetable"), None) => {
                    let mon = time::monday(day);
                    let sun = mon + Duration::days(6);
                    let mut rows = vec![];
                    for row in array(b, "sessions")? {
                        let r = normalized(db, n, row)?;
                        let d = time::date(text(&r, "date"))?;
                        if d < mon || d > sun {
                            return Err(ApiError::bad("课程日期不在目标周"));
                        }
                        rows.push(r);
                    }
                    db::exec(
                        db,
                        "DELETE FROM sessions WHERE lab_id=? AND date BETWEEN ? AND ?",
                        &[n.into(), mon.to_string().into(), sun.to_string().into()],
                    )?;
                    for row in rows {
                        db::insert(db, "sessions", &row, FIELDS)?;
                    }
                    timetable(db, n, day)
                }
                ("POST", Some("timetable"), Some("batch")) => {
                    let mut rows = vec![];
                    let mut errors = vec![];
                    for (i, row) in array(b, "sessions")?.iter().enumerate() {
                        let result = (|| {
                            let lab_id = if number(row, "labId") > 0 {
                                number(row, "labId")
                            } else {
                                let name = ["教室", "实验室", "lab"]
                                    .iter()
                                    .map(|k| text(row, k))
                                    .find(|s| !s.is_empty())
                                    .ok_or_else(|| ApiError::bad("教室字段必填"))?;
                                number(
                                    &db::one(
                                        db,
                                        "SELECT id FROM labs WHERE name=?",
                                        &[name.into()],
                                    )?,
                                    "id",
                                )
                            };
                            let mut row = row.clone();
                            if !text(&row, "classNames").is_empty() {
                                row.as_object_mut().unwrap().remove("planned");
                            }
                            normalized(db, lab_id, &row)
                        })();
                        match result {
                            Ok(r) => rows.push(r),
                            Err(e) => errors.push(json!({"index":i+1,"message":e.1})),
                        }
                    }
                    if !errors.is_empty() {
                        return Ok(json!({"success":0,"failed":errors.len(),"errors":errors}));
                    }
                    if q.get("dryRun").map(String::as_str) == Some("true") {
                        return Ok(json!({"success":rows.len(),"failed":0,"results":rows}));
                    }
                    let mut inserted = 0;
                    let mut updated = 0;
                    for row in &rows {
                        let old = db::query(
                            db,
                            "SELECT id FROM sessions WHERE lab_id=? AND date=? AND period=?",
                            &[
                                row["lab_id"].clone(),
                                row["date"].clone(),
                                row["period"].clone(),
                            ],
                        )?;
                        if let Some(old) = old.first() {
                            db::update(db, "sessions", number(old, "id"), row, FIELDS)?;
                            updated += 1;
                        } else {
                            db::insert(db, "sessions", row, FIELDS)?;
                            inserted += 1;
                        }
                    }
                    Ok(
                        json!({"success":rows.len(),"failed":0,"inserted":inserted,"updated":updated,"results":rows}),
                    )
                }
                _ => Err(ApiError::not_found("接口不存在")),
            }
        }
    }
}
fn schedule(
    db: &Connection,
    n: i64,
    kind: &str,
    day: chrono::NaiveDate,
    q: &HashMap<String, String>,
) -> Result<Value> {
    let lab = db::one(db, "SELECT * FROM labs WHERE id=?", &[n.into()])?;
    let convert = |day: chrono::NaiveDate| -> Result<Vec<Value>> {
        let periods = crate::config::periods(db, day)?;
        let now = chrono::Utc::now()
            .with_timezone(&chrono::FixedOffset::east_opt(28800).unwrap())
            .naive_local();
        Ok(db::query(db,"SELECT * FROM sessions WHERE lab_id=? AND date=? ORDER BY period",&[n.into(),day.to_string().into()])?.into_iter().map(|r|{
            let start=(number(&r,"period")-1).clamp(0,7) as usize;let end=(start as i64+number(&r,"duration")-1).clamp(start as i64,7) as usize;
            let begin=chrono::NaiveTime::parse_from_str(text(&periods[start],"start"),"%H:%M").unwrap();let finish=chrono::NaiveTime::parse_from_str(text(&periods[end],"end"),"%H:%M").unwrap();
            let status=if now<day.and_time(begin){"upcoming"}else if now>day.and_time(finish){"completed"}else{"ongoing"};
            json!({"id":r["id"],"course":r["course"],"teacher":r["teacher"],"time":format!("{}-{}",text(&periods[start],"start"),text(&periods[end],"end")),"duration":r["duration"],"planned":r["planned"],"status":status,"content":text(&r,"content"),"room":""})
        }).collect())
    };
    if kind == "schedule" {
        return Ok(
            json!({"success":true,"message":"获取课表成功","data":{"lab":lab,"date":day.to_string(),"schedule":convert(day)?}}),
        );
    }
    if kind != "week-schedule" {
        return Err(ApiError::not_found("接口不存在"));
    }
    // Preserve the legacy YYYY-WW convention: seven-day blocks beginning January 1.
    let week = q.get("week").cloned().unwrap_or_else(|| {
        let jan = chrono::NaiveDate::from_ymd_opt(day.year(), 1, 1).unwrap();
        let w = ((day - jan).num_days() + jan.weekday().num_days_from_sunday() as i64 + 7) / 7;
        format!("{}-{:02}", day.year(), w)
    });
    let (year, w) = week
        .split_once('-')
        .ok_or_else(|| ApiError::bad("无效周数"))?;
    let year: i32 = year.parse().map_err(|_| ApiError::bad("无效年份"))?;
    let w: i64 = w.parse().map_err(|_| ApiError::bad("无效周数"))?;
    if !(1..=53).contains(&w) {
        return Err(ApiError::bad("无效周数"));
    }
    let first = chrono::NaiveDate::from_ymd_opt(year, 1, 1)
        .ok_or_else(|| ApiError::bad("无效年份"))?
        + Duration::days((w - 1) * 7);
    let mut days = serde_json::Map::new();
    for i in 0..7 {
        let d = first + Duration::days(i);
        days.insert(d.to_string(), json!(convert(d)?));
    }
    Ok(
        json!({"success":true,"message":"获取本周课表成功","data":{"lab":lab,"week":week,"schedule":days}}),
    )
}
