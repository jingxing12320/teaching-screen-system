use crate::{ApiError, AppState, Result, db, id, number, projects, text};
use axum::{
    Extension, Json,
    extract::{Multipart, Path, Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::path::{Component, Path as FsPath, PathBuf};
use tokio::io::AsyncWriteExt;
use tower::ServiceExt;
use tower_http::services::ServeFile;
pub fn decode(s: &str) -> Result<String> {
    let mut s = s.to_owned();
    for _ in 0..5 {
        let decoded = percent_encoding::percent_decode_str(&s)
            .decode_utf8()
            .map_err(|_| ApiError::bad("文件路径编码错误"))?
            .into_owned();
        if decoded == s {
            break;
        }
        s = decoded;
    }
    Ok(s)
}
pub fn local_path(state: &AppState, url: &str) -> Result<PathBuf> {
    let decoded = decode(url.split('?').next().unwrap_or(""))?;
    let relative = decoded
        .strip_prefix("/uploads/")
        .or_else(|| decoded.strip_prefix("uploads/"))
        .unwrap_or(&decoded);
    if relative.is_empty()
        || relative.contains('\\')
        || relative.contains(':')
        || relative.contains('\0')
        || relative.split('/').any(|s| s.starts_with('.'))
        || FsPath::new(relative)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(ApiError::bad("无效文件路径"));
    }
    let root = state.data.join("uploads").canonicalize()?;
    let target = root.join(relative);
    // Check existing ancestors as well, preventing writes through directory symlinks.
    let mut existing = target.as_path();
    while !existing.exists() {
        existing = existing.parent().ok_or_else(|| ApiError::bad("无效路径"))?;
    }
    if !existing.canonicalize()?.starts_with(&root) {
        return Err(ApiError::bad("文件路径越界"));
    }
    Ok(target)
}
pub fn remove_local(state: &AppState, url: &str) -> Result<bool> {
    if url.is_empty() {
        return Ok(false);
    }
    let path = local_path(state, url)?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
async fn serve(path: PathBuf, request: Request) -> Result<Response> {
    if !path.is_file() {
        return Err(ApiError::not_found("文件不存在"));
    }
    let response = ServeFile::new(path)
        .oneshot(request)
        .await
        .map_err(ApiError::internal)?;
    let mut response = response.map(axum::body::Body::new);
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_static("inline"),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("public, max-age=3600"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}
pub async fn uploaded(
    State(state): State<AppState>,
    Path(path): Path<String>,
    request: Request,
) -> Result<Response> {
    serve(local_path(&state, &path)?, request).await
}
pub async fn download(
    State(state): State<AppState>,
    Path((n, kind)): Path<(String, String)>,
    request: Request,
) -> Result<Response> {
    let key = match kind.as_str() {
        "paper" => "paper_url",
        "video" => "video_url",
        _ => return Err(ApiError::not_found("接口不存在")),
    };
    let n = id(&n)?;
    let copy = state.clone();
    let row = tokio::task::spawn_blocking(move || {
        let db = copy.db.lock().map_err(ApiError::internal)?;
        projects::detail(&db, n)
    })
    .await
    .map_err(ApiError::internal)??;
    if text(&row, key).is_empty() {
        return Err(ApiError::not_found("项目没有此文件"));
    }
    serve(local_path(&state, text(&row, key))?, request).await
}
fn kind_fields(
    kind: &str,
) -> Result<(
    &'static str,
    &'static str,
    &'static str,
    usize,
    &'static [&'static str],
)> {
    match kind {
        "images" => Ok((
            "image",
            "cover_url",
            "",
            5 * 1024 * 1024,
            &["jpg", "jpeg", "png", "gif", "webp"],
        )),
        "papers" => Ok((
            "paper",
            "paper_url",
            "paper_filename",
            20 * 1024 * 1024,
            &["pdf"],
        )),
        "videos" => Ok((
            "video",
            "video_url",
            "video_filename",
            100 * 1024 * 1024,
            &["mp4", "webm", "ogg", "mov"],
        )),
        _ => Err(ApiError::not_found("接口不存在")),
    }
}
struct PendingFile(PathBuf, bool);
impl Drop for PendingFile {
    fn drop(&mut self) {
        if self.1 {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}
fn segment(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(120)
        .collect();
    let s = s.trim_matches([' ', '.']);
    if s.is_empty() {
        "project".into()
    } else {
        s.into()
    }
}
pub async fn upload(
    State(state): State<AppState>,
    Path((n, kind)): Path<(String, String)>,
    Extension(actor): Extension<crate::contracts::Identity>,
    mut multipart: Multipart,
) -> Result<Response> {
    let n = id(&n)?;
    let (field_name, url_key, name_key, limit, extensions) = kind_fields(&kind)?;
    let copy = state.clone();
    let row = tokio::task::spawn_blocking(move || {
        let db = copy.db.lock().map_err(ApiError::internal)?;
        projects::detail(&db, n)
    })
    .await
    .map_err(ApiError::internal)??;
    let mut result: Option<(PendingFile, String, String)> = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::bad(e.to_string()))?
    {
        if field.name() != Some(field_name) || result.is_some() {
            return Err(ApiError::bad("上传字段不匹配或包含多个文件"));
        }
        let original = segment(
            field
                .file_name()
                .ok_or_else(|| ApiError::bad("缺少文件名"))?,
        );
        let ext = FsPath::new(&original)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !extensions.contains(&ext.as_str()) {
            return Err(ApiError::bad("不支持的文件格式"));
        }
        if kind == "papers" && field.content_type() != Some("application/pdf") {
            return Err(ApiError::bad("论文必须为 PDF"));
        }
        let dir = format!(
            "projects/{}/{}-{}",
            number(&row, "year"),
            n,
            segment(text(&row, "title"))
        );
        let filename = format!(
            "{}-{:016x}.{}",
            segment(
                FsPath::new(&original)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file")
            ),
            rand::random::<u64>(),
            ext
        );
        let url = format!("/uploads/{dir}/{filename}");
        let destination = local_path(&state, &url)?;
        tokio::fs::create_dir_all(destination.parent().unwrap()).await?;
        let guard = PendingFile(destination.clone(), true);
        let mut output = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
            .await?;
        let mut size = 0usize;
        let mut prefix: Vec<u8> = vec![];
        while let Some(chunk) = field
            .chunk()
            .await
            .map_err(|e| ApiError::bad(e.to_string()))?
        {
            size = size
                .checked_add(chunk.len())
                .ok_or_else(|| ApiError::bad("文件过大"))?;
            if size > limit {
                drop(output);
                return Err(ApiError::bad(format!(
                    "文件不能超过 {} MB",
                    limit / 1024 / 1024
                )));
            }
            if prefix.len() < 5 {
                prefix.extend(chunk.iter().take(5 - prefix.len()));
            }
            output.write_all(&chunk).await?;
        }
        output.flush().await?;
        drop(output);
        if size == 0 {
            return Err(ApiError::bad("文件不能为空"));
        }
        if kind == "papers" && prefix != b"%PDF-" {
            return Err(ApiError::bad("无效 PDF 文件"));
        }
        result = Some((guard, url, original));
    }
    let (mut guard, url, original) = result.ok_or_else(|| ApiError::bad("请选择上传文件"))?;
    let mut body = json!({});
    body[url_key] = json!(url);
    if !name_key.is_empty() {
        body[name_key] = json!(original);
    }
    let copy = state.clone();
    let updated = body.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut db = copy.db.lock().map_err(ApiError::internal)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        projects::detail(&tx, n)?;
        db::update(
            &tx,
            "projects",
            n,
            &updated,
            &[
                "cover_url",
                "paper_url",
                "paper_filename",
                "video_url",
                "video_filename",
            ],
        )?;
        crate::auth::audit(
            &tx,
            &actor.id,
            "media_uploaded",
            json!({"projectId":n,"field":url_key}),
        )?;
        tx.commit()?;
        Ok(())
    })
    .await
    .map_err(ApiError::internal)??;
    // Database now owns this file. Old files are retained to avoid breaking shared legacy URLs.
    guard.1 = false;
    Ok((StatusCode::CREATED, Json(body)).into_response())
}
pub async fn delete(
    State(state): State<AppState>,
    Path((n, kind)): Path<(String, String)>,
    Extension(actor): Extension<crate::contracts::Identity>,
) -> Result<Json<Value>> {
    let n = id(&n)?;
    let (_, url_key, name_key, _, _) = kind_fields(&kind)?;
    tokio::task::spawn_blocking(move || -> Result<Value> {
        let mut conn = state.db.lock().map_err(ApiError::internal)?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let row = projects::detail(&tx, n)?;
        let url = text(&row, url_key);
        if url.is_empty() {
            return Err(ApiError::bad("项目没有此文件"));
        }
        let mut body = json!({});
        body[url_key] = Value::Null;
        if !name_key.is_empty() {
            body[name_key] = Value::Null;
        }
        db::update(
            &tx,
            "projects",
            n,
            &body,
            &[
                "cover_url",
                "paper_url",
                "paper_filename",
                "video_url",
                "video_filename",
            ],
        )?;
        // A legacy file may be shared by multiple project records.
        let references = db::query(
            &tx,
            "SELECT id FROM projects WHERE cover_url=? OR paper_url=? OR video_url=?",
            &[url.into(), url.into(), url.into()],
        )?;
        if references.is_empty() {
            remove_local(&state, url)?;
        }
        crate::auth::audit(
            &tx,
            &actor.id,
            "media_deleted",
            json!({"projectId":n,"field":url_key}),
        )?;
        tx.commit()?;
        Ok(json!({"message":"文件删除成功"}))
    })
    .await
    .map_err(ApiError::internal)?
    .map(Json)
}
