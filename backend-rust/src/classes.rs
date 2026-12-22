use crate::{ApiError, Result, array, db, id, integer, required};
use rusqlite::Connection;
use serde_json::{Value, json};
fn create(db: &Connection, b: &Value) -> Result<Value> {
    required(b, "name")?;
    integer(b, "student_count", 0, 1000000)?;
    let n = db::insert(db, "classes", b, &["name", "major", "student_count"])?;
    db::one(db, "SELECT * FROM classes WHERE id=?", &[n.into()])
}
pub fn names(s: &str) -> impl Iterator<Item = &str> {
    s.split([',', '，', '、'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
}
pub fn total(db: &Connection, s: &str) -> Result<i64> {
    let mut n = 0;
    for name in names(s) {
        let c = db::one(
            db,
            "SELECT student_count FROM classes WHERE name=?",
            &[name.into()],
        )
        .map_err(|_| ApiError::bad(format!("班级不存在：{name}")))?;
        n += crate::number(&c, "student_count");
    }
    Ok(n)
}
pub fn handle(db: &Connection, m: &str, p: &[&str], b: &Value) -> Result<Value> {
    match (m, p.get(1).copied()) {
        ("GET", None) => Ok(json!(db::query(
            db,
            "SELECT * FROM classes ORDER BY name",
            &[]
        )?)),
        ("POST", None) => create(db, b),
        ("POST", Some("batch")) => {
            let mut errors = vec![];
            let mut success = 0;
            for row in array(b, "classes")? {
                match create(db, row) {
                    Ok(_) => success += 1,
                    Err(e) => errors.push(e.1),
                }
            }
            Ok(json!({"success":success,"failed":errors.len(),"errors":errors}))
        }
        ("POST", Some("clear-all-classes")) => {
            db::exec(db, "DELETE FROM classes", &[])?;
            Ok(json!({"success":true,"message":"所有班级已删除"}))
        }
        (m, Some(s)) if p.len() == 2 => {
            let n = id(s)?;
            let old = db::one(db, "SELECT * FROM classes WHERE id=?", &[n.into()])?;
            match m {
                "GET" => Ok(old),
                "PUT" => {
                    if b.get("name").is_some() {
                        required(b, "name")?;
                    }
                    if b.get("student_count").is_some() {
                        integer(b, "student_count", 0, 1000000)?;
                    }
                    db::update(db, "classes", n, b, &["name", "major", "student_count"])?;
                    db::one(db, "SELECT * FROM classes WHERE id=?", &[n.into()])
                }
                "DELETE" => {
                    db::exec(db, "DELETE FROM classes WHERE id=?", &[n.into()])?;
                    Ok(json!({"success":true}))
                }
                _ => Err(ApiError::not_found("接口不存在")),
            }
        }
        _ => Err(ApiError::not_found("接口不存在")),
    }
}
