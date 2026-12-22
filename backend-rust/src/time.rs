use crate::{ApiError, Result};
use chrono::{Datelike, Duration, FixedOffset, NaiveDate, Utc};
use serde_json::{Value, json};
pub fn today() -> NaiveDate {
    Utc::now()
        .with_timezone(&FixedOffset::east_opt(8 * 3600).unwrap())
        .date_naive()
}
pub fn date(s: &str) -> Result<NaiveDate> {
    if s.len() != 10 {
        return Err(ApiError::bad("日期必须为 YYYY-MM-DD"));
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| ApiError::bad("无效日期"))
}
pub fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}
pub fn periods(d: NaiveDate) -> Vec<Value> {
    let summer = (d.month(), d.day()) >= (5, 1) && (d.month(), d.day()) <= (10, 7);
    periods_for_season(summer)
}
pub fn periods_for_season(summer: bool) -> Vec<Value> {
    let mut ranges = vec![
        ("08:00", "08:50"),
        ("09:00", "09:50"),
        ("10:10", "11:00"),
        ("11:10", "12:00"),
    ];
    ranges.extend(if summer {
        vec![
            ("14:30", "15:20"),
            ("15:30", "16:20"),
            ("16:40", "17:30"),
            ("17:40", "18:30"),
        ]
    } else {
        vec![
            ("14:00", "14:50"),
            ("15:00", "15:50"),
            ("16:10", "17:00"),
            ("17:10", "18:00"),
        ]
    });
    ranges
        .iter()
        .enumerate()
        .map(|(i, (s, e))| json!({"p":i+1,"start":s,"end":e}))
        .collect()
}
pub fn week_no(d: NaiveDate, start: NaiveDate) -> i64 {
    if d < start {
        0
    } else {
        (d - start).num_days() / 7 + 1
    }
}
