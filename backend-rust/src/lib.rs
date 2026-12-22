mod classes;
mod config;
pub mod db;
mod files;
mod labs;
mod projects;
mod render;
mod reservations;
pub mod time;

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{DefaultBodyLimit, Query, Request, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::{any, get},
};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
};

pub type Result<T> = std::result::Result<T, ApiError>;
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);
impl ApiError {
    pub fn bad(message: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, message.into())
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        Self(StatusCode::NOT_FOUND, message.into())
    }
    pub fn internal(message: impl std::fmt::Display) -> Self {
        tracing::error!(error = %message, "server error");
        Self(StatusCode::INTERNAL_SERVER_ERROR, "服务器内部错误".into())
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"statusCode":self.0.as_u16(), "message":self.1, "error":self.0.canonical_reason()}))).into_response()
    }
}
impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        if let rusqlite::Error::SqliteFailure(ref code, _) = e
            && code.code == rusqlite::ErrorCode::ConstraintViolation
        {
            return Self::bad("数据重复或不满足约束");
        }
        Self::internal(e)
    }
}
impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        Self::internal(e)
    }
}
impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.1)
    }
}
impl std::error::Error for ApiError {}

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<Connection>>,
    pub root: PathBuf,
    pub data: PathBuf,
}
impl AppState {
    pub fn open(root: PathBuf, data: PathBuf, database: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(data.join("uploads"))?;
        if let Some(parent) = database.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let db = Connection::open(database)?;
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        db::initialize(&db)?;
        let empty_labs: bool = db.query_row("SELECT count(*)=0 FROM labs", [], |r| r.get(0))?;
        if empty_labs {
            db.execute_batch("INSERT OR IGNORE INTO labs VALUES (1,'西116',40),(2,'西108',36),(3,'西106',32),(4,'西102',30),(5,'东131',28);")?;
        }
        let initial = root.join("backend/screen-config.json");
        if let Ok(contents) = std::fs::read_to_string(initial)
            && let Ok(value) = serde_json::from_str::<Value>(&contents)
        {
            db::exec(
                &db,
                "INSERT OR IGNORE INTO config_kv(k,v) VALUES ('figureConfig',?)",
                &[value.to_string().into()],
            )?;
        }
        Ok(Self {
            db: Arc::new(Mutex::new(db)),
            root,
            data,
        })
    }
}
pub fn app(state: AppState) -> Router {
    let admin = state.root.join("admin-frontend/dist");
    let screen = state.root.join("big-screen-frontend/dist");
    Router::new()
        .route("/", get(|| async { Redirect::temporary("/admin/") }))
        .route(
            "/health",
            get(|| async {
                Json(json!({"status":"ok","timestamp":chrono::Utc::now().to_rfc3339()}))
            }),
        )
        .route("/favicon.ico", get(|| async { StatusCode::NO_CONTENT }))
        .nest_service(
            "/admin",
            ServeDir::new(&admin).fallback(ServeFile::new(admin.join("index.html"))),
        )
        .nest_service(
            "/screen",
            ServeDir::new(&screen).fallback(ServeFile::new(screen.join("index.html"))),
        )
        .route("/uploads/{*path}", get(files::uploaded))
        .route(
            "/api/projects/{id}/{kind}",
            get(files::download)
                .post(files::upload)
                .delete(files::delete)
                .patch(api),
        )
        .route("/api/{*path}", any(api))
        .layer(DefaultBodyLimit::max(101 * 1024 * 1024))
        .layer(CorsLayer::very_permissive())
        .with_state(state)
}
pub async fn api(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
    request: Request,
) -> Result<Response> {
    let path = request
        .uri()
        .path()
        .trim_start_matches("/api/")
        .trim_end_matches('/')
        .to_owned();
    let method = request.method().to_string();
    let bytes = to_bytes(request.into_body(), 5 * 1024 * 1024)
        .await
        .map_err(|_| ApiError::bad("请求体超过 5MB"))?;
    let body: Value = if bytes.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&bytes).map_err(|_| ApiError::bad("JSON 格式错误"))?
    };
    let status = if method == "POST"
        && !path.ends_with("/login")
        && !path.ends_with("/scramble")
        && !path.ends_with("/end")
    {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    let data = tokio::task::spawn_blocking(move || {
        let mut conn = state.db.lock().map_err(ApiError::internal)?;
        if matches!(method.as_str(), "GET" | "HEAD") {
            dispatch(&conn, &state, &method, &path, &query, &body)
        } else {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let result = dispatch(&tx, &state, &method, &path, &query, &body)?;
            tx.commit()?;
            Ok(result)
        }
    })
    .await
    .map_err(ApiError::internal)??;
    Ok((status, Json(data)).into_response())
}
fn dispatch(
    db: &Connection,
    state: &AppState,
    method: &str,
    path: &str,
    q: &HashMap<String, String>,
    body: &Value,
) -> Result<Value> {
    let parts: Vec<_> = path.split('/').collect();
    match parts[0] {
        "config" | "configs" | "settings" | "announcement" => {
            config::handle(db, method, &parts, body)
        }
        "classes" => classes::handle(db, method, &parts, body),
        "labs" | "lab-schedule" => labs::handle(db, method, &parts, q, body),
        "projects" => projects::handle(db, state, method, &parts, q, body),
        "reservations" => reservations::handle(db, method, &parts, q, body),
        "render" if method == "GET" => render::build(db, q),
        "user-guide" if method == "GET" => Ok(
            json!({"content":std::fs::read_to_string(state.root.join("教学屏幕应用使用说明.md"))?,"source":"教学屏幕应用使用说明.md"}),
        ),
        _ => Err(ApiError::not_found("接口不存在")),
    }
}
pub(crate) fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
pub(crate) fn number(v: &Value, key: &str) -> i64 {
    v[key]
        .as_i64()
        .or_else(|| v[key].as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(0)
}
pub(crate) fn required<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    let s = text(v, key).trim();
    if s.is_empty() {
        Err(ApiError::bad(format!("{key} 必填")))
    } else {
        Ok(s)
    }
}
pub(crate) fn integer(v: &Value, key: &str, min: i64, max: i64) -> Result<i64> {
    let n = v[key]
        .as_i64()
        .ok_or_else(|| ApiError::bad(format!("{key} 必须为整数")))?;
    if n < min || n > max {
        return Err(ApiError::bad(format!("{key} 超出范围")));
    }
    Ok(n)
}
pub(crate) fn id(s: &str) -> Result<i64> {
    s.parse::<i64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| ApiError::bad("无效 ID"))
}
pub(crate) fn array<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    v[key]
        .as_array()
        .ok_or_else(|| ApiError::bad(format!("{key} 必须为数组")))
}
