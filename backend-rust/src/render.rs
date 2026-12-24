use crate::{ApiError, Result, classes, config, db, number, projects, text, time};
use chrono::{Datelike, Duration, Months, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
fn sum(rows: &[Value], key: &str) -> i64 {
    rows.iter().map(|r| number(r, key)).sum()
}
fn range(rows: &[Value], start: NaiveDate, end: NaiveDate) -> Vec<Value> {
    let s = start.to_string();
    let e = end.to_string();
    rows.iter()
        .filter(|r| text(r, "date") >= s.as_str() && text(r, "date") <= e.as_str())
        .cloned()
        .collect()
}
fn rounded(n: f64, digits: i32) -> f64 {
    let p = 10f64.powi(digits);
    (n * p).round() / p
}
fn ratio(a: i64, b: i64) -> f64 {
    if b == 0 { 0.0 } else { a as f64 / b as f64 }
}
fn distinct(rows: &[Value], key: &str) -> BTreeSet<String> {
    rows.iter()
        .map(|r| text(r, key).to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}
pub fn build(db: &Connection, q: &HashMap<String, String>) -> Result<Value> {
    let day = q
        .get("date")
        .map(|s| time::date(s))
        .transpose()?
        .unwrap_or_else(time::today);
    let start = time::date(&config::get(db, "semesterStartMondayISO", "2025-09-01")?)?;
    let end = time::monday(day.max(start)) + Duration::days(6);
    let labs = db::query(db, "SELECT * FROM labs ORDER BY id", &[])?;
    let semester_end = start
        .checked_add_months(Months::new(4))
        .ok_or_else(|| ApiError::bad("学期日期超出范围"))?;
    let lower = start.min(time::monday(day));
    let upper = end.max(semester_end);
    let all = db::query(
        db,
        "SELECT * FROM sessions WHERE date BETWEEN ? AND ? ORDER BY id",
        &[lower.to_string().into(), upper.to_string().into()],
    )?;
    let rows = range(&all, start, end);
    let semester = range(
        &all,
        start,
        start
            .checked_add_months(Months::new(4))
            .ok_or_else(|| ApiError::bad("学期日期超出范围"))?,
    );
    let cls = db::query(db, "SELECT * FROM classes ORDER BY name", &[])?;
    let class_map: HashMap<String, Value> = cls
        .into_iter()
        .map(|c| (text(&c, "name").to_owned(), c))
        .collect();
    let periods = config::periods(db, day)?;
    let spotlight:Vec<_>=labs.iter().map(|lab|{
        let mut today:Vec<_>=all.iter().filter(|s|s["lab_id"]==lab["id"]&&text(s,"date")==day.to_string()).collect();today.sort_by_key(|s|number(s,"period"));
        let courses:Vec<_>=today.iter().map(|s|{let i=(number(s,"period")-1).clamp(0,7) as usize;let j=(i as i64+number(s,"duration").max(1)-1).clamp(i as i64,7) as usize;json!({"id":s["id"],"date":s["date"],"period":s["period"],"duration":s["duration"],"time":format!("{}-{}",text(&periods[i],"start"),text(&periods[j],"end")),"course":s["course"],"teacher":s["teacher"],"content":s["content"],"planned":s["planned"],"capacity":s["capacity"],"full":number(s,"planned")>=number(s,"capacity")})}).collect();
        json!({"lab_id":lab["id"],"lab":lab["name"],"capacity":lab["capacity"],"spotlight":if courses.is_empty(){Value::Null}else{json!(courses)}})
    }).collect();
    let calendar = db::query(db, "SELECT * FROM calendar_override", &[])?;
    let workdays = (0..=(end - start).num_days())
        .filter(|i| {
            let d = start + Duration::days(*i);
            match calendar
                .iter()
                .find(|r| text(r, "date") == d.to_string())
                .map(|r| text(r, "type"))
            {
                Some("work") => true,
                Some("off") => false,
                _ => d.weekday().num_days_from_monday() < 5,
            }
        })
        .count();
    let all_projects = projects::list(db, Some(start.year() as i64))?;
    let project_list: Vec<_> = all_projects
        .iter()
        .filter(|p| {
            q.get("showDone")
                .map(|s| s.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
                || p["status"] != "done"
        })
        .collect();
    let excellent: Vec<_> = db::query(
        db,
        "SELECT * FROM projects WHERE excellent=1 AND year<=? ORDER BY year DESC,id DESC",
        &[json!(start.year())],
    )?
    .into_iter()
    .map(projects::enrich)
    .collect();
    let heat = if q.get("scope").map(String::as_str) == Some("semester") {
        range(&all, start, day.max(start))
    } else {
        range(
            &all,
            time::monday(day),
            time::monday(day) + Duration::days(6),
        )
    };
    let lab = q
        .get("lab")
        .filter(|s| s.as_str() != "all")
        .map(|s| s.parse::<i64>().map_err(|_| ApiError::bad("无效实验室")))
        .transpose()?;
    let mut matrix = vec![vec![0; 7]; 8];
    for r in heat {
        if lab.is_some_and(|n| number(&r, "lab_id") != n) {
            continue;
        }
        let p = number(&r, "period");
        if (1..=8).contains(&p) {
            let d = time::date(text(&r, "date"))?;
            matrix[p as usize - 1][d.weekday().num_days_from_monday() as usize] += 1;
        }
    }
    let mut involved_classes = BTreeSet::new();
    let mut involved_majors = BTreeSet::new();
    for r in &semester {
        for name in classes::names(text(r, "class_names")) {
            involved_classes.insert(name);
            if let Some(c) = class_map.get(name)
                && !text(c, "major").is_empty()
            {
                involved_majors.insert(text(c, "major"));
            }
        }
    }
    let active: BTreeSet<_> = rows.iter().map(|r| number(r, "lab_id")).collect();
    let mut banner = config::banner(db)?;
    if !banner.is_null() {
        banner.as_object_mut().unwrap().remove("id");
        let expired = chrono::DateTime::parse_from_rfc3339(text(&banner, "expiresAt"))
            .map(|e| e < chrono::Utc::now())
            .unwrap_or(false);
        if text(&banner, "content").trim().is_empty() || banner["visible"] != true || expired {
            banner = Value::Null;
        }
    }
    let analysis = q
        .get("dataAnalysisConfig")
        .map(|s| {
            serde_json::from_str::<Value>(s)
                .map_err(|_| ApiError::bad("dataAnalysisConfig 格式错误"))
        })
        .transpose()?
        .unwrap_or(Value::Null);
    let charts = charts(
        &labs,
        &rows,
        &all_projects,
        &class_map,
        day,
        start,
        &analysis,
        &config::visualization(db)?,
    )?;
    let mut lab_names = vec![json!("全部")];
    lab_names.extend(labs.iter().map(|l| l["name"].clone()));
    Ok(
        json!({"date":day.to_string(),"banner":banner,"spotlight":spotlight,
            "kpi":{"courseTotals":rows.len(),"attendance":sum(&rows,"planned"),"utilization":rounded(ratio(rows.len() as i64,(workdays*8*labs.len()).max(1) as i64),4),
            "projectCount":all_projects.len(),"participantCount":sum(&all_projects,"member_count"),"labCount":labs.len(),"activeLabs":active.len(),
            "completionRate":ratio(all_projects.iter().filter(|p|p["status"]=="done").count() as i64,all_projects.len() as i64),
            "totalPlannedAttendance":sum(&semester,"planned"),"totalClassHours":sum(&semester,"duration"),"totalCourses":semester.len(),"currentClassHours":sum(&rows,"duration"),
            "involvedMajors":involved_majors.len(),"involvedClasses":involved_classes.len(),"avgStudentsPerCourse":rounded(ratio(sum(&semester,"planned"),distinct(&semester,"course").len() as i64),1)},
            "heatmap":{"labs":lab_names,"matrix":matrix,"weeks":(1..=16).collect::<Vec<_>>()},"excellent":excellent,"projects":project_list,
            "projectStats5y":db::query(db,"SELECT year,count(*) AS projects,coalesce(sum(member_count),0) AS participants FROM projects GROUP BY year ORDER BY year",&[])?,"chartData":charts
        }),
    )
}
fn add_count(stats: &mut Vec<(String, i64)>, name: &str, amount: i64) {
    if let Some((_, count)) = stats.iter_mut().find(|(key, _)| key == name) {
        *count += amount;
    } else {
        stats.push((name.into(), amount));
    }
}
fn ranking(mut rows: Vec<(String, i64)>, truncate: bool) -> Value {
    // Preserve source order for tied counts, matching JavaScript's stable sort.
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    rows.truncate(5);
    json!([{"categories":rows.iter().map(|(s,_)|if truncate&&s.chars().count()>8{format!("{}...",s.chars().take(8).collect::<String>())}else{s.clone()}).collect::<Vec<_>>(),"values":rows.iter().map(|(_,n)|*n).collect::<Vec<_>>() }])
}
fn first_four(v: &Value) -> Value {
    let cats = v["categories"].as_array().cloned().unwrap_or_default();
    let series: Vec<_> = v["series"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut s| {
            s["data"] = json!(
                s["data"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .take(4)
                    .collect::<Vec<_>>()
            );
            s
        })
        .collect();
    json!({"categories":cats.iter().take(4).collect::<Vec<_>>(),"series":series})
}
#[allow(clippy::too_many_arguments)]
fn charts(
    labs: &[Value],
    rows: &[Value],
    projects: &[Value],
    classes: &HashMap<String, Value>,
    day: NaiveDate,
    start: NaiveDate,
    analysis: &Value,
    visualization: &Value,
) -> Result<Value> {
    let mut rows = rows.to_vec();
    if let Some(selected) = analysis
        .pointer("/middleSection/dataAnalysis/selected")
        .and_then(Value::as_array)
    {
        let mut starts = vec![];
        let mut ends = vec![];
        let mut ids = vec![];
        for a in selected {
            if let Some(t) = a.pointer("/filters/timeRange") {
                starts.push(time::date(text(t, "start"))?);
                ends.push(time::date(text(t, "end"))?);
            }
            if let Some(v) = a.pointer("/filters/labId") {
                let n = v
                    .as_i64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                    .ok_or_else(|| ApiError::bad("无效实验室筛选"))?;
                ids.push(n);
            }
        }
        if let (Some(s), Some(e)) = (starts.iter().min(), ends.iter().max()) {
            rows = range(&rows, *s, *e);
        }
        if !ids.is_empty() {
            rows.retain(|r| ids.contains(&number(r, "lab_id")));
        }
    }
    let mut categories = vec![];
    let mut trend = vec![];
    let mut week_rows = vec![];
    for i in (0..6).rev() {
        let d = day - Duration::days(i * 7);
        let week = range(&rows, time::monday(d), time::monday(d) + Duration::days(6));
        categories.push(format!("第{}周", time::week_no(d, start)));
        trend.push(sum(&week, "planned"));
        week_rows.push(week);
    }
    let mut project_stats = vec![];
    for p in projects {
        add_count(
            &mut project_stats,
            text(p, "title"),
            number(p, "member_count"),
        );
    }
    let mut teachers = vec![];
    for r in &rows {
        add_count(&mut teachers, text(r, "teacher"), 1);
    }
    let courses: Vec<_> = distinct(&rows, "course").into_iter().collect();
    let mut majors = BTreeSet::new();
    let mut distribution = serde_json::Map::new();
    let mut course_major: BTreeMap<(String, String), i64> = BTreeMap::new();
    let mut coverage = vec![];
    for course in &courses {
        let mut counts = vec![];
        let mut names = BTreeSet::new();
        let mut total = 0;
        for row in rows.iter().filter(|s| text(s, "course") == course) {
            for name in crate::classes::names(text(row, "class_names")) {
                names.insert(name.to_owned());
                if let Some(c) = classes.get(name) {
                    total += number(c, "student_count");
                    let major = text(c, "major");
                    if !major.is_empty() {
                        add_count(&mut counts, major, number(c, "student_count"));
                        majors.insert(major.to_owned());
                    }
                }
            }
        }
        coverage.push(
            json!({"name":course,"majors":counts.len(),"classes":names.len(),"students":total}),
        );
        distribution.insert(
            course.clone(),
            json!(
                counts
                    .iter()
                    .map(|(name, n)| json!({"name":name,"value":n}))
                    .collect::<Vec<_>>()
            ),
        );
        for name in names {
            if let Some(c) = classes.get(&name) {
                let major = text(c, "major");
                if !major.is_empty() {
                    *course_major
                        .entry((course.clone(), major.into()))
                        .or_default() += number(c, "student_count");
                }
            }
        }
    }
    let majors: Vec<_> = majors.into_iter().collect();
    let stacked = json!({"categories":courses,"series":majors.iter().map(|m|json!({"name":m,"data":courses.iter().map(|c|course_major.get(&(c.clone(),m.clone())).copied().unwrap_or(0)).collect::<Vec<_>>()})).collect::<Vec<_>>()});
    let mut major_course: BTreeMap<(String, String), i64> = BTreeMap::new();
    let mut major_courses = BTreeSet::new();
    for major in &majors {
        let first = rows
            .iter()
            .flat_map(|r| crate::classes::names(text(r, "class_names")))
            .find(|name| {
                classes
                    .get(*name)
                    .is_some_and(|c| text(c, "major") == major)
            });
        if let Some(first) = first {
            for row in &rows {
                if crate::classes::names(text(row, "class_names")).any(|n| n == first) {
                    let course = text(row, "course").to_owned();
                    major_courses.insert(course.clone());
                    *major_course.entry((major.clone(), course)).or_default() +=
                        number(row, "duration").max(1);
                }
            }
        }
    }
    let major_stacked = json!({"categories":majors,"series":major_courses.iter().map(|c|json!({"name":c,"data":majors.iter().map(|m|major_course.get(&(m.clone(),c.clone())).copied().unwrap_or(0)).collect::<Vec<_>>()})).collect::<Vec<_>>()});
    let major_series: Vec<_> = majors
        .iter()
        .map(|m| {
            let values: Vec<i64> = week_rows
                .iter()
                .map(|week| {
                    week.iter()
                        .flat_map(|r| crate::classes::names(text(r, "class_names")))
                        .filter_map(|n| classes.get(n))
                        .filter(|c| text(c, "major") == m)
                        .map(|c| number(c, "student_count"))
                        .sum()
                })
                .collect();
            json!({"name":m,"data":values})
        })
        .collect();
    let mut donut = Value::Null;
    if let Some(charts) = visualization
        .pointer("/middleSection/smallCharts/charts")
        .and_then(Value::as_array)
    {
        for c in charts {
            if c["type"] == "donut"
                && let Some(name) = c.pointer("/config/courseName").and_then(Value::as_str)
            {
                donut = distribution.get(name).cloned().unwrap_or(Value::Null);
                break;
            }
        }
    }
    if donut.as_array().is_none_or(|a| a.is_empty()) {
        donut = courses
            .first()
            .and_then(|c| distribution.get(c))
            .cloned()
            .unwrap_or(json!([]));
    }
    let major_categories = if majors.is_empty() {
        vec![]
    } else {
        categories.clone()
    };
    Ok(json!({
        "projectStatusPie":[{"name":"进行中","value":projects.iter().filter(|p|p["status"]=="ongoing").count()},{"name":"审核中","value":projects.iter().filter(|p|p["status"]=="reviewing").count()},{"name":"已完成","value":projects.iter().filter(|p|p["status"]=="done").count()}],
        "weeklyTrend":[{"categories":categories,"values":trend}],
        "labUtilization":{"categories":labs.iter().map(|l|l["name"].clone()).collect::<Vec<_>>(),"values":labs.iter().map(|l|rounded(ratio(rows.iter().filter(|r|r["lab_id"]==l["id"]).count() as i64,rows.len() as i64)*100.0,0)).collect::<Vec<_>>()},
        "topProjects":ranking(project_stats,true),"gaugeData":{"value":rounded(ratio(sum(&rows,"planned"),sum(&rows,"capacity"))*100.0,0)},"teacherWorkload":ranking(teachers,false),
        "courseMajorDistribution":donut,"courseMajorDistributionMap":distribution,
        "courseMajorStacked":first_four(&stacked),"courseMajorStackedAll":stacked,
        "majorCourseStacked":first_four(&major_stacked),"majorCourseStackedAll":major_stacked,
        "majorTrend":{"categories":major_categories,"series":major_series.iter().take(4).collect::<Vec<_>>()},"majorTrendAll":{"categories":major_categories,"series":major_series},
        "courseCoverage":coverage.iter().take(4).collect::<Vec<_>>(),"courseCoverageAll":coverage,"allCourses":courses,"allMajors":majors
    }))
}
