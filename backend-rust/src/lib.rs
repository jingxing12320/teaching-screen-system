pub mod auth;
mod auth_routes;
mod classes;
mod config;
pub mod contracts;
pub mod db;
mod files;
mod labs;
pub mod maintenance;
mod projects;
mod render;
mod reservation_routes;
mod reservations;
pub mod time;

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{DefaultBodyLimit, Query, Request, State},
    http::StatusCode,
    middleware,
    response::{IntoResponse, Redirect, Response},
    routing::{any, get},
};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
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
    pub database: PathBuf,
    pub readers: Arc<Vec<Mutex<Connection>>>,
    pub next_reader: Arc<AtomicUsize>,
    pub login_attempts: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
    pub allowed_origins: Arc<Vec<String>>,
    pub secure_cookie: bool,
    pub login_slots: Arc<tokio::sync::Semaphore>,
}
impl AppState {
    pub fn open(root: PathBuf, data: PathBuf, database: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(data.join("uploads"))?;
        if let Some(parent) = database.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut db = Connection::open(&database)?;
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        db::initialize(&db)?;
        auth::initialize(&mut db, &data)?;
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
        let mut readers = Vec::new();
        for _ in 0..4 {
            let reader =
                Connection::open_with_flags(&database, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            reader.busy_timeout(std::time::Duration::from_secs(5))?;
            readers.push(Mutex::new(reader));
        }
        Ok(Self {
            db: Arc::new(Mutex::new(db)),
            root,
            data,
            database,
            readers: Arc::new(readers),
            next_reader: Arc::new(AtomicUsize::new(0)),
            login_attempts: Arc::new(Mutex::new(HashMap::new())),
            allowed_origins: Arc::new(std::env::var("ALLOWED_ORIGINS").unwrap_or_else(|_|"http://localhost:5173,http://localhost:5174,http://127.0.0.1:5173,http://127.0.0.1:5174".into()).split(',').map(str::trim).filter(|s|!s.is_empty()).map(str::to_owned).collect()),
            secure_cookie: std::env::var("COOKIE_SECURE").as_deref()==Ok("true"),
            login_slots: Arc::new(tokio::sync::Semaphore::new(4)),
        })
    }
}
pub fn app(state: AppState) -> Router {
    let admin = state.root.join("admin-frontend/dist");
    let screen = state.root.join("big-screen-frontend/dist");
    let origins: Vec<axum::http::HeaderValue> = state
        .allowed_origins
        .iter()
        .filter_map(|s| s.parse().ok())
        .collect();
    Router::new()
        .merge(auth_routes::router())
        .route(
            "/api/reservations/create",
            axum::routing::post(reservation_routes::create),
        )
        .route(
            "/api/reservations/{id}/resolve-tie",
            axum::routing::post(reservation_routes::resolve_tie),
        )
        .route("/", get(|| async { Redirect::temporary("/admin/") }))
        .route(
            "/health",
            get(|| async {
                Json(json!({"status":"ok","timestamp":chrono::Utc::now().to_rfc3339()}))
            }),
        )
        .route("/favicon.ico", get(|| async { StatusCode::NO_CONTENT }))
        .route("/ready", get(maintenance::ready))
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
        .layer(middleware::from_fn_with_state(state.clone(), auth::guard))
        .layer(
            CorsLayer::new()
                .allow_origin(origins)
                .allow_credentials(true)
                .allow_methods([
                    axum::http::Method::GET,
                    axum::http::Method::POST,
                    axum::http::Method::PUT,
                    axum::http::Method::PATCH,
                    axum::http::Method::DELETE,
                    axum::http::Method::OPTIONS,
                ])
                .allow_headers([axum::http::header::CONTENT_TYPE]),
        )
        .layer(
            TraceLayer::new_for_http().on_response(
                tower_http::trace::DefaultOnResponse::new().level(tracing::Level::INFO),
            ),
        )
        .with_state(state)
}
pub async fn api(
    State(state): State<AppState>,
    Query(mut query): Query<HashMap<String, String>>,
    request: Request,
) -> Result<Response> {
    let path = request
        .uri()
        .path()
        .trim_start_matches("/api/")
        .trim_end_matches('/')
        .to_owned();
    let method = request.method().to_string();
    let identity = request.extensions().get::<contracts::Identity>().cloned();
    let bytes = to_bytes(request.into_body(), 5 * 1024 * 1024)
        .await
        .map_err(|_| ApiError::bad("请求体超过 5MB"))?;
    let mut body: Value = if bytes.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&bytes).map_err(|_| ApiError::bad("JSON 格式错误"))?
    };
    if path.starts_with("reservations/")
        && let Some(who) = &identity
        && who.role == contracts::Role::Student
    {
        if !body.is_object() {
            return Err(ApiError::bad("请求体必须是对象"));
        }
        body["studentId"] = who.id.clone().into();
        query.insert("studentId".into(), who.id.clone());
    }
    let status = if method == "POST"
        && !path.ends_with("/login")
        && !path.ends_with("/scramble")
        && !path.ends_with("/end")
    {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    let data = tokio::task::spawn_blocking(move || -> Result<Value> {
        if matches!(method.as_str(), "GET" | "HEAD") {
            let index = state.next_reader.fetch_add(1, Ordering::Relaxed) % state.readers.len();
            let conn = state.readers[index].lock().map_err(ApiError::internal)?;
            // Keep multi-query responses on one consistent WAL snapshot.
            let tx = conn.unchecked_transaction()?;
            let result = dispatch(&tx, &state, &method, &path, &query, &body)?;
            tx.commit()?;
            Ok(result)
        } else {
            let mut conn = state.db.lock().map_err(ApiError::internal)?;
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let result = dispatch(&tx, &state, &method, &path, &query, &body)?;
            if let Some(who) = identity {
                let details = if path.ends_with("/resolve-tie") {
                    body.clone()
                } else {
                    json!({})
                };
                auth::audit(&tx, &who.id, &format!("{method} {path}"), details)?;
            }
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
