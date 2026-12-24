use crate::{ApiError, AppState, Result};
use axum::{Json, extract::State};
use serde_json::json;
use std::path::{Path, PathBuf};

pub async fn ready(State(state): State<AppState>) -> Result<Json<serde_json::Value>> {
    tokio::task::spawn_blocking(move || -> Result<()> {
        let db = state.readers[0].lock().map_err(ApiError::internal)?;
        db.query_row("SELECT count(*) FROM config_kv", [], |r| r.get::<_, i64>(0))?;
        std::fs::read_dir(state.data.join("uploads"))?;
        Ok(())
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(Json(json!({"status":"ready"})))
}
pub fn backup(state: &AppState) -> Result<PathBuf> {
    let destination = state.data.join("backups").join(format!(
        "snapshot-{}-{}",
        chrono::Utc::now().format("%Y%m%dT%H%M%S"),
        &crate::auth::random_token()[..8]
    ));
    std::fs::create_dir_all(&destination)?;
    let result = (|| -> Result<()> {
        // Serialize writers during DB snapshot + media copy for a recoverable pair.
        let db = state.db.lock().map_err(ApiError::internal)?;
        db.execute(
            "VACUUM INTO ?",
            [destination.join("app.db").to_string_lossy().as_ref()],
        )?;
        copy_tree(&state.data.join("uploads"), &destination.join("uploads"))?;
        let config = state.root.join("backend/screen-config.json");
        if config.exists() {
            std::fs::copy(config, destination.join("screen-config.json"))?;
        }
        verify(&destination.join("app.db"))?;
        std::fs::write(
            destination.join("COMPLETE"),
            "database integrity_check=ok\nuploads copied\n",
        )?;
        Ok(())
    })();
    result?;
    rotate(
        &state.data.join("backups"),
        std::env::var("BACKUP_KEEP")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(7),
    )?;
    tracing::info!(path=%destination.display(),"数据库和媒体备份完成");
    Ok(destination)
}
fn rotate(root: &Path, keep: usize) -> Result<()> {
    if keep == 0 {
        return Ok(());
    }
    let root = root.canonicalize()?;
    let mut snapshots = Vec::new();
    for entry in std::fs::read_dir(&root)? {
        let entry = entry?;
        if entry.file_type()?.is_dir()
            && entry.file_name().to_string_lossy().starts_with("snapshot-")
            && entry.path().join("COMPLETE").is_file()
        {
            let path = entry.path().canonicalize()?;
            if path.parent() == Some(root.as_path()) {
                snapshots.push(path);
            }
        }
    }
    snapshots.sort();
    let remove = snapshots.len().saturating_sub(keep);
    for path in snapshots.into_iter().take(remove) {
        std::fs::remove_dir_all(path)?;
    }
    Ok(())
}
pub fn verify(database: &Path) -> Result<()> {
    let db = rusqlite::Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let integrity: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" {
        return Err(ApiError::bad(format!("备份损坏: {integrity}")));
    }
    Ok(())
}
pub fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(ApiError::bad("备份目录不允许符号链接"));
        }
        if kind.is_dir() {
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}
