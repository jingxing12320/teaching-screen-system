// Read-only verification utility; never initializes or migrates a database.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("Usage: inspect_data <app.db>")?;
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut counts = serde_json::Map::new();
    for table in [
        "projects",
        "sessions",
        "classes",
        "labs",
        "student",
        "student_vote",
        "reservation_activity",
        "reservation_record",
        "time_slot",
        "config_kv",
        "banner",
    ] {
        let count: i64 =
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?;
        counts.insert(table.into(), count.into());
    }
    let legacy: i64 = db.query_row(
        "SELECT count(*) FROM student WHERE password NOT LIKE '$argon2id$%'",
        [],
        |r| r.get(0),
    )?;
    let integrity: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    println!(
        "{}",
        serde_json::json!({"tables":counts,"legacyPasswords":legacy,"integrity":integrity})
    );
    Ok(())
}
