use crate::{
    ApiError, Result, array,
    contracts::{self, ActivityStatus, CreateActivityRequest, ResolveTieRequest},
    db, id, integer, number, required, text,
};
use rand::seq::SliceRandom;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
fn activity(db: &Connection, n: i64) -> Result<Value> {
    db::one(
        db,
        "SELECT * FROM reservation_activity WHERE id=?",
        &[n.into()],
    )
}
fn check_phase(a: &Value, phase: &str) -> Result<()> {
    let actual: ActivityStatus = contracts::parse(&a["status"])?;
    let expected: ActivityStatus = contracts::parse(&json!(phase))?;
    if actual != expected {
        Err(ApiError::bad("当前活动阶段不允许此操作"))
    } else {
        Ok(())
    }
}
fn records(db: &Connection, n: i64, student: Option<&str>) -> Result<Vec<Value>> {
    let mut args = vec![json!(n)];
    let cond = if let Some(s) = student {
        args.push(s.into());
        "AND studentId=?"
    } else {
        ""
    };
    let mut rows = db::query(
        db,
        &format!(
            "SELECT * FROM reservation_record WHERE activityId=? {cond} ORDER BY createdAt DESC,id DESC"
        ),
        &args,
    )?;
    for r in &mut rows {
        r["timeSlot"] = db::one(
            db,
            "SELECT * FROM time_slot WHERE id=?",
            &[r["timeSlotId"].clone()],
        )?;
        r["timeSlot"].as_object_mut().unwrap().remove("activityId");
        r.as_object_mut().unwrap().remove("timeSlotId");
        r.as_object_mut().unwrap().remove("activityId");
    }
    Ok(rows)
}
pub fn handle(
    db: &Connection,
    m: &str,
    p: &[&str],
    q: &HashMap<String, String>,
    b: &Value,
) -> Result<Value> {
    let result = match (m, p.get(1).copied()) {
        ("GET", Some("current")) | ("GET", Some("scramble")) => {
            let a = db::query(
                db,
                "SELECT * FROM reservation_activity ORDER BY id DESC LIMIT 1",
                &[],
            )?
            .into_iter()
            .next();
            if let Some(a) = a {
                let cond = if p.get(1) == Some(&"scramble") {
                    "AND isTop5=1"
                } else {
                    ""
                };
                let mut slots = db::query(
                    db,
                    &format!("SELECT * FROM time_slot WHERE activityId=? {cond} ORDER BY id"),
                    &[a["id"].clone()],
                )?;
                for s in &mut slots {
                    s.as_object_mut().unwrap().remove("activityId");
                }
                json!({"activity":a,"slots":slots})
            } else {
                json!({"activity":null,"slots":[]})
            }
        }
        ("POST", Some("create")) => {
            let request: CreateActivityRequest = contracts::parse(b)?;
            if request.title.trim().is_empty() || request.title.len() > 200 {
                return Err(ApiError::bad("标题长度须为 1–200 字节"));
            }
            let cap = integer(b, "capacity", 1, 1000000)?;
            let slots = array(b, "slots")?;
            if slots.is_empty() || slots.len() > 1000 {
                return Err(ApiError::bad("时间段数量必须为 1–1000"));
            }
            let mut unique = HashSet::new();
            for s in slots {
                let s = s
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| ApiError::bad("无效时间段"))?;
                if !unique.insert(s) {
                    return Err(ApiError::bad("时间段重复"));
                }
            }
            let n = db::insert(
                db,
                "reservation_activity",
                &json!({"title":b["title"],"capacityPerSlot":cap}),
                &["title", "capacityPerSlot"],
            )?;
            for s in slots {
                db::exec(
                    db,
                    "INSERT INTO time_slot(activityId,dayOfWeek,periodStr) VALUES (?,1,?)",
                    &[n.into(), s.clone()],
                )?;
            }
            json!({"message":"新排课任务发布成功！","activityId":n})
        }
        (_, Some(s)) if p.len() == 3 => {
            let n = id(s)?;
            let a = activity(db, n)?;
            match (m, p[2]) {
                ("GET", "records") => json!(records(db, n, None)?),
                ("GET", "result") => {
                    let student = q
                        .get("studentId")
                        .filter(|s| !s.trim().is_empty())
                        .ok_or_else(|| ApiError::bad("studentId 必填"))?;
                    records(db, n, Some(student))?
                        .into_iter()
                        .next()
                        .unwrap_or(Value::Null)
                }
                ("POST", "vote") => {
                    check_phase(&a, "ROUND1_VOTING")?;
                    let student = required(b, "studentId")?;
                    let slots = ["slots", "slotIds", "slotKeys"]
                        .iter()
                        .find_map(|k| b.get(*k))
                        .and_then(Value::as_array)
                        .ok_or_else(|| ApiError::bad("slots 必须为数组"))?;
                    let mut ids = HashSet::new();
                    for s in slots {
                        let slot = s
                            .as_i64()
                            .or_else(|| s.as_str().and_then(|s| s.parse().ok()))
                            .ok_or_else(|| ApiError::bad("无效时间段 ID"))?;
                        db::one(
                            db,
                            "SELECT id FROM time_slot WHERE id=? AND activityId=?",
                            &[slot.into(), n.into()],
                        )
                        .map_err(|_| ApiError::bad("时间段不属于当前活动"))?;
                        ids.insert(slot);
                    }
                    db::exec(
                        db,
                        "DELETE FROM student_vote WHERE activityId=? AND studentId=?",
                        &[n.into(), student.into()],
                    )?;
                    for slot in &ids {
                        db::exec(
                            db,
                            "INSERT INTO student_vote(activityId,studentId,timeSlotId) VALUES (?,?,?)",
                            &[n.into(), student.into(), (*slot).into()],
                        )?;
                    }
                    db::exec(
                        db,
                        "UPDATE time_slot SET voteCount=(SELECT count(*) FROM student_vote WHERE timeSlotId=time_slot.id) WHERE activityId=?",
                        &[n.into()],
                    )?;
                    json!({"message":"志愿提交成功！已覆盖旧数据。","count":ids.len()})
                }
                ("POST", "scramble") => {
                    check_phase(&a, "ROUND2_SCRAMBLE")?;
                    let student = required(b, "studentId")?;
                    let slot = integer(b, "slotId", 1, i64::MAX)?;
                    if !db::query(
                        db,
                        "SELECT id FROM reservation_record WHERE activityId=? AND studentId=?",
                        &[n.into(), student.into()],
                    )?
                    .is_empty()
                    {
                        return Err(ApiError::bad("你已成功预约，无需重复抢课"));
                    }
                    let affected = db::exec(
                        db,
                        "UPDATE time_slot SET currentBooked=currentBooked+1 WHERE id=? AND activityId=? AND isTop5=1 AND currentBooked<?",
                        &[slot.into(), n.into(), a["capacityPerSlot"].clone()],
                    )?;
                    if affected == 0 {
                        return Err(ApiError::bad("该时间段不开放或已满员"));
                    }
                    db::exec(
                        db,
                        "INSERT INTO reservation_record(activityId,studentId,timeSlotId,method) VALUES (?,?,?,'SCRAMBLE')",
                        &[n.into(), student.into(), slot.into()],
                    )?;
                    let slot = db::one(db, "SELECT * FROM time_slot WHERE id=?", &[slot.into()])?;
                    json!({"message":format!("抢课成功！实验时间：{}",text(&slot,"periodStr"))})
                }
                ("POST", "settle") => settle(db, &a)?,
                ("POST", "resolve-tie") => resolve_tie(db, &a, b)?,
                ("POST", "end") => {
                    db::exec(
                        db,
                        "UPDATE reservation_activity SET status='COMPLETED' WHERE id=?",
                        &[n.into()],
                    )?;
                    json!({"message":"排课活动已结束，所有通道已关闭！"})
                }
                _ => return Err(ApiError::not_found("接口不存在")),
            }
        }
        _ => return Err(ApiError::not_found("接口不存在")),
    };
    Ok(json!({"success":true,"data":result}))
}
fn settle(db: &Connection, a: &Value) -> Result<Value> {
    check_phase(a, "ROUND1_VOTING")?;
    let n = number(a, "id");
    db::exec(
        db,
        "UPDATE time_slot SET voteCount=(SELECT count(DISTINCT studentId) FROM student_vote WHERE timeSlotId=time_slot.id AND activityId=?) WHERE activityId=?",
        &[n.into(), n.into()],
    )?;
    let slots = db::query(
        db,
        "SELECT * FROM time_slot WHERE activityId=? ORDER BY voteCount DESC,id ASC",
        &[n.into()],
    )?;
    if slots.len() > 5
        && number(&slots[4], "voteCount") > 0
        && slots[4]["voteCount"] == slots[5]["voteCount"]
    {
        db::exec(
            db,
            "UPDATE reservation_activity SET status='PENDING_ADMIN' WHERE id=?",
            &[n.into()],
        )?;
        return Ok(json!({"message":"第5名和第6名平票，请管理员处理！"}));
    }
    allocate(db, a, &slots[..slots.len().min(5)])
}
fn resolve_tie(db: &Connection, a: &Value, body: &Value) -> Result<Value> {
    check_phase(a, "PENDING_ADMIN")?;
    let request: ResolveTieRequest = contracts::parse(body)?;
    if request.reason.trim().is_empty() || request.reason.len() > 1000 {
        return Err(ApiError::bad("请填写 1–1000 字节的裁决原因"));
    }
    let selected: HashSet<i64> = request.slot_ids.iter().map(|n| i64::from(*n)).collect();
    if selected.len() != 5 || request.slot_ids.len() != 5 {
        return Err(ApiError::bad("必须选择 5 个不同时间段"));
    }
    let slots = db::query(
        db,
        "SELECT * FROM time_slot WHERE activityId=? ORDER BY voteCount DESC,id ASC",
        &[a["id"].clone()],
    )?;
    if slots.len() < 6 {
        return Err(ApiError::bad("没有需要裁决的平票"));
    }
    let cutoff = number(&slots[4], "voteCount");
    if selected.iter().any(|id| {
        !slots
            .iter()
            .any(|s| number(s, "id") == *id && number(s, "voteCount") >= cutoff)
    }) || slots
        .iter()
        .any(|s| number(s, "voteCount") > cutoff && !selected.contains(&number(s, "id")))
    {
        return Err(ApiError::bad("必须保留高票时间段，只能在分界平票中选择"));
    }
    let selected_slots: Vec<_> = slots
        .into_iter()
        .filter(|s| selected.contains(&number(s, "id")))
        .collect();
    allocate(db, a, &selected_slots)
}
fn allocate(db: &Connection, a: &Value, slots: &[Value]) -> Result<Value> {
    let n = number(a, "id");
    let mut lucky = 0;
    let mut rng = rand::thread_rng();
    for slot in slots.iter().take(5) {
        let sid = number(slot, "id");
        db::exec(
            db,
            "UPDATE time_slot SET isTop5=1 WHERE id=?",
            &[sid.into()],
        )?;
        let mut votes = db::query(
            db,
            "SELECT DISTINCT studentId FROM student_vote WHERE activityId=? AND timeSlotId=?",
            &[n.into(), sid.into()],
        )?;
        votes.shuffle(&mut rng);
        let mut booked = number(slot, "currentBooked");
        for vote in votes {
            if booked >= number(a, "capacityPerSlot") {
                break;
            }
            if db::query(
                db,
                "SELECT id FROM reservation_record WHERE activityId=? AND studentId=?",
                &[n.into(), vote["studentId"].clone()],
            )?
            .is_empty()
            {
                db::exec(
                    db,
                    "INSERT INTO reservation_record(activityId,studentId,timeSlotId,method) VALUES (?,?,?,'LOTTERY')",
                    &[n.into(), vote["studentId"].clone(), sid.into()],
                )?;
                booked += 1;
                lucky += 1;
            }
        }
        db::exec(
            db,
            "UPDATE time_slot SET currentBooked=? WHERE id=?",
            &[booked.into(), sid.into()],
        )?;
    }
    db::exec(
        db,
        "UPDATE reservation_activity SET status='ROUND2_SCRAMBLE' WHERE id=?",
        &[n.into()],
    )?;
    Ok(json!({"message":"第一轮结算并摇号成功！已开启第二轮补选！","luckyCount":lucky}))
}
