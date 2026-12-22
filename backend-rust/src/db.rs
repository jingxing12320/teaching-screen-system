use crate::{ApiError, Result};
use rusqlite::{
    Connection, params_from_iter,
    types::{Value as SqlValue, ValueRef},
};
use serde_json::{Map, Value};

pub fn query(db: &Connection, sql: &str, args: &[Value]) -> Result<Vec<Value>> {
    let mut stmt = db.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let rows = stmt.query_map(params_from_iter(args.iter().map(sql_value)), |row| {
        let mut obj = Map::new();
        for (i, name) in names.iter().enumerate() {
            let value = match row.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(n) if ["excellent", "isTop5"].contains(&name.as_str()) => {
                    Value::Bool(n != 0)
                }
                ValueRef::Integer(n) => n.into(),
                ValueRef::Real(n) => n.into(),
                ValueRef::Text(s) => {
                    let s = String::from_utf8_lossy(s).into_owned();
                    if [
                        "created_at",
                        "updated_at",
                        "project_start_date",
                        "project_end_date",
                        "createdAt",
                        "round1EndTime",
                    ]
                    .contains(&name.as_str())
                    {
                        // TypeORM serializes SQLite datetime columns as UTC ISO strings.
                        let parsed = chrono::DateTime::parse_from_rfc3339(&s)
                            .map(|d| d.with_timezone(&chrono::Utc))
                            .ok()
                            .or_else(|| {
                                chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S%.f")
                                    .ok()
                                    .map(|d| d.and_utc())
                            });
                        parsed
                            .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
                            .unwrap_or(s)
                            .into()
                    } else {
                        s.into()
                    }
                }
                ValueRef::Blob(_) => Value::Null,
            };
            obj.insert(name.clone(), value);
        }
        Ok(Value::Object(obj))
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}
pub fn one(db: &Connection, sql: &str, args: &[Value]) -> Result<Value> {
    query(db, sql, args)?
        .into_iter()
        .next()
        .ok_or_else(|| ApiError::not_found("记录不存在"))
}
pub fn exec(db: &Connection, sql: &str, args: &[Value]) -> Result<usize> {
    Ok(db.execute(sql, params_from_iter(args.iter().map(sql_value)))?)
}
fn sql_value(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(i64::from(*b)),
        Value::Number(n) => n
            .as_i64()
            .map(SqlValue::Integer)
            .unwrap_or_else(|| SqlValue::Real(n.as_f64().unwrap_or_default())),
        Value::String(s) => SqlValue::Text(s.clone()),
        _ => SqlValue::Text(v.to_string()),
    }
}
// Table and column identifiers are supplied only by internal, fixed allowlists.
pub fn insert(db: &Connection, table: &str, body: &Value, fields: &[&str]) -> Result<i64> {
    let keys: Vec<_> = fields
        .iter()
        .filter(|k| body.get(**k).is_some())
        .copied()
        .collect();
    let columns = keys
        .iter()
        .map(|s| format!("\"{s}\""))
        .collect::<Vec<_>>()
        .join(",");
    let placeholders = vec!["?"; keys.len()].join(",");
    let args: Vec<_> = keys.iter().map(|k| body[*k].clone()).collect();
    exec(
        db,
        &format!("INSERT INTO {table} ({columns}) VALUES ({placeholders})"),
        &args,
    )?;
    Ok(db.last_insert_rowid())
}
pub fn update(db: &Connection, table: &str, id: i64, body: &Value, fields: &[&str]) -> Result<()> {
    let keys: Vec<_> = fields
        .iter()
        .filter(|k| body.get(**k).is_some())
        .copied()
        .collect();
    if keys.is_empty() {
        return Ok(());
    }
    let assignments = keys
        .iter()
        .map(|s| format!("\"{s}\"=?"))
        .collect::<Vec<_>>()
        .join(",");
    let mut args: Vec<_> = keys.iter().map(|k| body[*k].clone()).collect();
    args.push(id.into());
    exec(
        db,
        &format!("UPDATE {table} SET {assignments} WHERE id=?"),
        &args,
    )?;
    Ok(())
}
pub fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch(include_str!("schema.sql"))?;
    Ok(())
}
