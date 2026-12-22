use std::path::PathBuf;
use teaching_screen_server::{AppState, app};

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
    let state = AppState::open(root, data, db)?;
    let port: u16 = std::env::var("PORT")
        .unwrap_or_else(|_| "3000".into())
        .parse()?;
    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    tracing::info!(%host, port, "管理端 /admin；大屏 /screen；接口 /api");
    axum::serve(listener, app(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
