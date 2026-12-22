use crate::{ApiError, Result, array, db, integer, number, required, text, time};
use chrono::Datelike;
use rusqlite::Connection;
use serde_json::{Value, json};
pub const KPI: &[&str] = &[
    "courseTotals",
    "attendance",
    "utilization",
    "projectCount",
    "participantCount",
    "labCount",
    "activeLabs",
    "completionRate",
    "totalPlannedAttendance",
    "totalClassHours",
    "totalCourses",
    "currentClassHours",
    "involvedMajors",
    "involvedClasses",
    "avgStudentsPerCourse",
];
pub fn get(db: &Connection, k: &str, default: &str) -> Result<String> {
    Ok(
        db::query(db, "SELECT v FROM config_kv WHERE k=?", &[k.into()])?
            .first()
            .map(|v| text(v, "v").to_owned())
            .unwrap_or_else(|| default.into()),
    )
}
pub fn set(db: &Connection, k: &str, v: &str) -> Result<()> {
    db::exec(
        db,
        "INSERT INTO config_kv(k,v) VALUES (?,?) ON CONFLICT(k) DO UPDATE SET v=excluded.v",
        &[k.into(), v.into()],
    )?;
    Ok(())
}
fn json_config(db: &Connection, key: &str, default: Value) -> Result<Value> {
    Ok(serde_json::from_str(&get(db, key, &default.to_string())?).unwrap_or(default))
}
pub fn visualization(db: &Connection) -> Result<Value> {
    Ok(json!({
        "kpi":{"available":json_config(db,"visualization_kpi_available",json!(KPI))?,"selected":json_config(db,"visualization_kpi_selected",json!(["courseTotals","attendance","utilization"]))?},
        "middleSection":{"mode":get(db,"visualization_middle_mode","large")?,"largeChart":{"type":get(db,"visualization_large_chart_type","heatmap")?,"config":{}},"smallCharts":{"charts":json_config(db,"visualization_small_charts",json!([{"type":"pie","title":"实验室使用率"},{"type":"bar","title":"项目状态分布"},{"type":"line","title":"时间趋势"},{"type":"ranking","title":"热门项目"}]))?}}
    }))
}
fn fixed(db: &Connection) -> Result<Value> {
    Ok(
        json!({"width":get(db,"screenFixedWidth","1920")?.parse::<u32>().unwrap_or(1920),"height":get(db,"screenFixedHeight","1080")?.parse::<u32>().unwrap_or(1080),"scale":get(db,"screenFixedScale","100")?.parse::<u32>().unwrap_or(100)}),
    )
}
pub fn banner(db: &Connection) -> Result<Value> {
    let mut b = db::query(db, "SELECT * FROM banner WHERE id=1", &[])?
        .into_iter()
        .next()
        .unwrap_or(Value::Null);
    if !b.is_null() {
        b["visible"] = json!(number(&b, "visible") != 0);
        b["scrollable"] = json!(number(&b, "scrollable") != 0);
    }
    Ok(b)
}
pub fn handle(db: &Connection, m: &str, p: &[&str], b: &Value) -> Result<Value> {
    let route = p.join("/");
    match (m, route.as_str()) {
        ("GET", "configs/season") => season(db),
        ("PUT", "configs/season") => {
            let start = season_date(required(b, "summerStart")?)?;
            let end = season_date(required(b, "summerEnd")?)?;
            if (start.month(), start.day()) > (end.month(), end.day()) {
                return Err(ApiError::bad("夏令时结束月日不能早于开始月日"));
            }
            set(db, "summerStart", &start.to_string())?;
            set(db, "summerEnd", &end.to_string())?;
            season(db)
        }
        ("GET", "announcement/banner") => banner(db),
        ("PUT", "announcement/banner") => {
            if !["info", "warning", "urgent"].contains(&text(b, "level")) {
                return Err(ApiError::bad("无效公告级别"));
            }
            let row = json!({"content":text(b,"content"),"level":b["level"],"expiresAt":b.get("expiresAt").filter(|v|v.as_str()!=Some("")).unwrap_or(&Value::Null),"visible":i64::from(b["visible"].as_bool().unwrap_or(false)),"scrollable":i64::from(b["scrollable"].as_bool().unwrap_or(false)),"scrollTime":b["scrollTime"].as_i64().unwrap_or(15).max(1)});
            db::exec(
                db,
                "INSERT OR IGNORE INTO banner(id,content,level) VALUES (1,'','info')",
                &[],
            )?;
            db::update(
                db,
                "banner",
                1,
                &row,
                &[
                    "content",
                    "level",
                    "expiresAt",
                    "visible",
                    "scrollable",
                    "scrollTime",
                ],
            )?;
            db::one(db, "SELECT * FROM banner WHERE id=1", &[])
        }
        ("GET", "settings/config") => figure(db),
        ("POST", "settings/config") => {
            let mut v = figure(db)?;
            if b["kpi"]["selected"].is_array() {
                v["kpi"]["selected"] = b["kpi"]["selected"].clone();
            }
            let charts = b["middleCharts"].as_array().cloned().or_else(|| {
                b["middleCharts"]
                    .as_object()
                    .map(|o| o.values().cloned().collect())
            });
            if let Some(charts) = charts.filter(|a| a.len() >= 2) {
                v["middleCharts"] = json!(&charts[..2]);
            }
            set(db, "figureConfig", &v.to_string())?;
            Ok(json!({"success":true,"message":"大屏配置保存成功！","data":v}))
        }
        ("GET", "config/semesterStart") => {
            Ok(json!({"semesterStartMonday":get(db,"semesterStartMondayISO","2025-09-01")?}))
        }
        ("PUT", "config/semesterStart") => {
            let day = time::monday(time::date(required(b, "date")?)?).to_string();
            set(db, "semesterStartMondayISO", &day)?;
            Ok(json!({"semesterStartMonday":day}))
        }
        ("GET", "config/calendar") => Ok(json!(db::query(
            db,
            "SELECT * FROM calendar_override ORDER BY date",
            &[]
        )?)),
        ("POST", "config/calendar") => {
            let rows = array(b, "overrides")?;
            for r in rows {
                time::date(required(r, "date")?)?;
                if !["work", "off"].contains(&text(r, "type")) {
                    return Err(ApiError::bad("无效调休类型"));
                }
            }
            if b["reset"] == true {
                db::exec(db, "DELETE FROM calendar_override", &[])?;
            }
            for r in rows {
                db::exec(
                    db,
                    "INSERT INTO calendar_override(date,type) VALUES (?,?) ON CONFLICT(date) DO UPDATE SET type=excluded.type",
                    &[r["date"].clone(), r["type"].clone()],
                )?;
            }
            Ok(json!(db::query(
                db,
                "SELECT * FROM calendar_override ORDER BY date",
                &[]
            )?))
        }
        ("DELETE", _) if p.len() == 3 && p[1] == "calendar" => {
            time::date(p[2])?;
            db::exec(
                db,
                "DELETE FROM calendar_override WHERE date=?",
                &[p[2].into()],
            )?;
            Ok(json!(db::query(
                db,
                "SELECT * FROM calendar_override ORDER BY date",
                &[]
            )?))
        }
        ("GET", "config/version") | ("POST", "config/bump") => {
            let mut n = get(db, "screenVersion", "0")?.parse::<u64>().unwrap_or(0);
            if m == "POST" {
                n += 1;
                set(db, "screenVersion", &n.to_string())?;
            }
            Ok(json!({"value":n}))
        }
        ("GET", "config/screen/display-mode") => {
            Ok(json!({"mode":get(db,"screenDisplayMode","adaptive")?}))
        }
        ("PUT", "config/screen/display-mode") => {
            let mode = required(b, "mode")?;
            if !["fixed", "adaptive"].contains(&mode) {
                return Err(ApiError::bad("mode 必须为 fixed 或 adaptive"));
            }
            set(db, "screenDisplayMode", mode)?;
            Ok(json!({"mode":mode}))
        }
        ("GET", "config/screen/fixed-config") => fixed(db),
        ("PUT", "config/screen/fixed-config") => {
            integer(b, "width", 800, 3840)?;
            integer(b, "height", 600, 2160)?;
            integer(b, "scale", 50, 200)?;
            for (k, col) in [
                ("screenFixedWidth", "width"),
                ("screenFixedHeight", "height"),
                ("screenFixedScale", "scale"),
            ] {
                set(db, k, &b[col].to_string())?;
            }
            fixed(db)
        }
        ("GET", "config/visualization") => visualization(db),
        ("PUT", "config/visualization") => {
            for (path, key) in [
                ("/kpi/available", "visualization_kpi_available"),
                ("/kpi/selected", "visualization_kpi_selected"),
                (
                    "/middleSection/smallCharts/charts",
                    "visualization_small_charts",
                ),
            ] {
                if let Some(v) = b.pointer(path) {
                    let arr = v
                        .as_array()
                        .ok_or_else(|| ApiError::bad("图表配置必须为数组"))?;
                    if (path.ends_with("selected") && arr.len() != 3)
                        || (path.ends_with("charts") && arr.len() != 4)
                    {
                        return Err(ApiError::bad("KPI 需 3 项，小图表需 4 项"));
                    }
                    set(db, key, &v.to_string())?;
                }
            }
            for (path, key) in [
                ("/middleSection/mode", "visualization_middle_mode"),
                (
                    "/middleSection/largeChart/type",
                    "visualization_large_chart_type",
                ),
            ] {
                if let Some(v) = b.pointer(path).and_then(Value::as_str) {
                    if path.ends_with("mode") && !["large", "four-small"].contains(&v) {
                        return Err(ApiError::bad("无效图表布局"));
                    }
                    set(db, key, v)?;
                }
            }
            visualization(db)
        }
        ("POST", "config/visualization/update-kpi") => {
            set(db, "visualization_kpi_available", &json!(KPI).to_string())?;
            set(
                db,
                "visualization_kpi_selected",
                &json!(["courseTotals", "attendance", "utilization"]).to_string(),
            )?;
            visualization(db)
        }
        ("GET", "config/project-list-title") => {
            Ok(json!({"title":get(db,"projectListTitle","第1期训练营")?}))
        }
        ("PUT", "config/project-list-title") => {
            let title = required(b, "title")?;
            set(db, "projectListTitle", title)?;
            Ok(json!({"title":title}))
        }
        ("GET", "config/all-config") => Ok(
            json!({"displayMode":{"mode":get(db,"screenDisplayMode","adaptive")?},"fixedConfig":fixed(db)?,"visualization":visualization(db)?,"version":{"value":get(db,"screenVersion","0")?.parse::<u64>().unwrap_or(0)},"projectListTitle":get(db,"projectListTitle","第1期训练营")?}),
        ),
        _ => Err(ApiError::not_found("接口不存在")),
    }
}
fn season_date(s: &str) -> Result<chrono::NaiveDate> {
    if s.len() == 10 {
        return time::date(s);
    }
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|d| {
            d.with_timezone(&chrono::FixedOffset::east_opt(28800).unwrap())
                .date_naive()
        })
        .map_err(|_| ApiError::bad("无效夏令时日期"))
}
fn season(db: &Connection) -> Result<Value> {
    let year = time::today().year();
    Ok(
        json!({"summerStart":get(db,"summerStart",&format!("{year}-05-01"))?,"summerEnd":get(db,"summerEnd",&format!("{year}-10-07"))?}),
    )
}
pub fn periods(db: &Connection, day: chrono::NaiveDate) -> Result<Vec<Value>> {
    let config = season(db)?;
    let start = season_date(text(&config, "summerStart"))?;
    let end = season_date(text(&config, "summerEnd"))?;
    let md = (day.month(), day.day());
    Ok(time::periods_for_season(
        md >= (start.month(), start.day()) && md <= (end.month(), end.day()),
    ))
}
fn figure(db: &Connection) -> Result<Value> {
    json_config(
        db,
        "figureConfig",
        json!({"kpi":{"selected":["involvedClasses","involvedMajors","attendance"],"available":KPI},"middleCharts":["bar","donut"]}),
    )
}
