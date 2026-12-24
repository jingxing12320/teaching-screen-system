use std::path::PathBuf;
use teaching_screen_server::{AppState, app, maintenance};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let root = std::env::var_os("APP_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if let Ok(cwd) = std::env::current_dir() {
                if cwd.join("admin-frontend").is_dir() {
                    return cwd;
                }
                if let Some(parent) = cwd.parent()
                    && parent.join("admin-frontend").is_dir()
                {
                    return parent.to_owned();
                }
            }
            if let Ok(executable) = std::env::current_exe() {
                for dir in executable.ancestors().skip(1) {
                    if dir.join("admin-frontend").is_dir() {
                        return dir.to_owned();
                    }
                }
            }
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .to_owned()
        });
    let data = std::env::var_os("DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if std::env::var("NODE_ENV").as_deref() == Ok("production")
                && let Some(home) =
                    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
            {
                return PathBuf::from(home).join("TeachingScreen/data");
            }
            root.join("backend/data")
        });
    let db = std::env::var_os("DB_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| data.join("app.db"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("verify-backup") {
        maintenance::verify(&PathBuf::from(
            args.get(1).ok_or("用法: verify-backup <app.db>")?,
        ))?;
        println!("备份完整性检查通过");
        return Ok(());
    }
    if args.first().map(String::as_str) == Some("restore") {
        let source = PathBuf::from(args.get(1).ok_or("用法: restore <备份目录> <空目标目录>")?);
        let target = PathBuf::from(args.get(2).ok_or("需要空目标目录")?);
        if !source.join("COMPLETE").is_file() {
            return Err("备份不完整".into());
        }
        maintenance::verify(&source.join("app.db"))?;
        if target.exists() && std::fs::read_dir(&target)?.next().is_some() {
            return Err("恢复目标必须为空目录，避免覆盖现有数据".into());
        }
        std::fs::create_dir_all(&target)?;
        if target.canonicalize()?.starts_with(source.canonicalize()?) {
            return Err("恢复目标不能位于源备份目录内部".into());
        }
        maintenance::copy_tree(&source, &target)?;
        // Backups may include sessions; invalidate them when restoring.
        let restored = rusqlite::Connection::open(target.join("app.db"))?;
        let has_sessions: bool = restored.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='auth_session')",
            [],
            |r| r.get(0),
        )?;
        if has_sessions {
            restored.execute("DELETE FROM auth_session", [])?;
        }
        println!(
            "恢复完成: {}；设置 DATA_DIR 指向该目录后启动",
            target.display()
        );
        return Ok(());
    }
    if !args.is_empty() && args[0] != "backup" {
        return Err("支持的命令: backup / verify-backup / restore".into());
    }
    let state = AppState::open(root, data, db)?;
    if args.first().map(String::as_str) == Some("backup") {
        maintenance::backup(&state)?;
        return Ok(());
    }
    let backup_hours: u64 = std::env::var("BACKUP_INTERVAL_HOURS")
        .unwrap_or_else(|_| "24".into())
        .parse()?;
    if backup_hours > 0 {
        let backup_state = state.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(
                backup_hours.saturating_mul(3600),
            ));
            loop {
                interval.tick().await;
                let state = backup_state.clone();
                match tokio::task::spawn_blocking(move || maintenance::backup(&state)).await {
                    Ok(Ok(_)) => {}
                    result => tracing::error!(?result, "定时备份失败"),
                }
            }
        });
    }
    let port: u16 = std::env::var("PORT")
        .unwrap_or_else(|_| "3000".into())
        .parse()?;
    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    tracing::info!(%host, port, "管理端 /admin；大屏 /screen；接口 /api");
    axum::serve(listener, app(state))
        .with_graceful_shutdown(async {
            #[cfg(unix)]
            {
                let mut terminate =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .expect("SIGTERM handler");
                tokio::select! { _=tokio::signal::ctrl_c()=>{}, _=terminate.recv()=>{} }
            }
            #[cfg(not(unix))]
            {
                let _ = tokio::signal::ctrl_c().await;
            }
        })
        .await?;
    Ok(())
}
