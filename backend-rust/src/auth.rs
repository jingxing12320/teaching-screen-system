use crate::{
    ApiError, AppState, Result,
    contracts::{Identity, Role},
    db,
};
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use axum::{
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::Response,
};
use rand::{RngCore, rngs::OsRng as Random};
use rusqlite::{Connection, OptionalExtension};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

pub fn hash_password(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|h| h.to_string())
        .map_err(ApiError::internal)
}
fn verify(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| {
        Argon2::default()
            .verify_password(password.as_bytes(), &h)
            .is_ok()
    })
}
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    Random.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn token_hash(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}
pub fn initialize(db: &mut Connection, data: &std::path::Path) -> Result<()> {
    let legacy_count: i64 = db.query_row(
        "SELECT count(*) FROM student WHERE password NOT LIKE '$argon2id$%'",
        [],
        |r| r.get(0),
    )?;
    if legacy_count > 0 {
        let directory = data
            .join("backups")
            .join(format!("before-auth-{}", &random_token()[..12]));
        std::fs::create_dir_all(&directory)?;
        db.execute(
            "VACUUM INTO ?",
            [directory.join("app.db").to_string_lossy().as_ref()],
        )?;
        crate::maintenance::copy_tree(&data.join("uploads"), &directory.join("uploads"))?;
        crate::maintenance::verify(&directory.join("app.db"))?;
        std::fs::write(
            directory.join("COMPLETE"),
            "Pre-authentication migration snapshot; protect legacy credentials.\n",
        )?;
    }
    db.execute_batch("CREATE TABLE IF NOT EXISTS auth_user (id TEXT PRIMARY KEY, name TEXT NOT NULL, password TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS auth_session (token_hash TEXT PRIMARY KEY, subject TEXT NOT NULL, role TEXT NOT NULL CHECK(role IN ('admin','student')), expires_at INTEGER NOT NULL);
        CREATE INDEX IF NOT EXISTS idx_auth_expiry ON auth_session(expires_at);
        CREATE TABLE IF NOT EXISTS audit_log (id INTEGER PRIMARY KEY, actor TEXT NOT NULL, action TEXT NOT NULL, details TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);")?;
    let tx = db.transaction()?;
    // Convert all legacy passwords before serving requests; never retain plaintext.
    let legacy = db::query(
        &tx,
        "SELECT studentId,password FROM student WHERE password NOT LIKE '$argon2id$%'",
        &[],
    )?;
    for row in legacy {
        tx.execute(
            "UPDATE student SET password=? WHERE studentId=?",
            rusqlite::params![
                hash_password(row["password"].as_str().unwrap_or(""))?,
                row["studentId"].as_str()
            ],
        )?;
    }
    let count: i64 = tx.query_row("SELECT count(*) FROM auth_user", [], |r| r.get(0))?;
    if count == 0 {
        let password = std::env::var("ADMIN_PASSWORD").ok();
        let generated = password.is_none();
        let password = password.unwrap_or_else(random_token);
        if password.len() < 12 {
            return Err(ApiError::bad("ADMIN_PASSWORD 至少 12 个字符"));
        }
        tx.execute(
            "INSERT INTO auth_user VALUES ('admin','管理员',?)",
            [hash_password(&password)?],
        )?;
        if generated {
            use std::io::Write;
            let path = data.join("admin-bootstrap.txt");
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&path)?;
            writeln!(
                file,
                "username=admin\npassword={password}\n首次登录后请更改密码并删除此文件。"
            )?;
            tracing::warn!(path=%path.display(), "首次管理员凭据已写入本机文件；请登录后更改密码");
        }
    }
    tx.commit()?;
    Ok(())
}
pub fn login(
    state: &AppState,
    username: &str,
    password: &str,
    role: Role,
) -> Result<(Identity, String)> {
    if username.is_empty() || username.len() > 128 || password.len() > 1024 {
        return Err(ApiError::bad("账号或密码长度无效"));
    }
    let key = format!("{role:?}:{username}");
    {
        let mut attempts = state.login_attempts.lock().map_err(ApiError::internal)?;
        attempts.retain(|_, (_, start)| start.elapsed() < Duration::from_secs(900));
        if attempts.len() >= 10000 && !attempts.contains_key(&key) {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "登录请求过多，请稍后重试".into(),
            ));
        }
        let entry = attempts.entry(key.clone()).or_insert((0, Instant::now()));
        if entry.0 >= 5 {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "尝试过多，请 15 分钟后重试".into(),
            ));
        }
        entry.0 += 1;
    }
    let row: Option<(String, String)> = {
        let conn = state.db.lock().map_err(ApiError::internal)?;
        let sql = if role == Role::Admin {
            "SELECT name,password FROM auth_user WHERE id=?"
        } else {
            "SELECT name,password FROM student WHERE studentId=?"
        };
        conn.query_row(sql, [username], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
    };
    let valid = row.as_ref().is_some_and(|(_, hash)| verify(password, hash));
    if !valid {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "账号或密码错误".into()));
    }
    state
        .login_attempts
        .lock()
        .map_err(ApiError::internal)?
        .remove(&key);
    let identity = Identity {
        id: username.into(),
        name: row.unwrap().0,
        role,
    };
    let token = random_token();
    let conn = state.db.lock().map_err(ApiError::internal)?;
    conn.execute("DELETE FROM auth_session WHERE expires_at<=unixepoch()", [])?;
    conn.execute(
        "INSERT INTO auth_session VALUES (?,?,?,unixepoch()+28800)",
        rusqlite::params![
            token_hash(&token),
            identity.id,
            if identity.role == Role::Admin {
                "admin"
            } else {
                "student"
            }
        ],
    )?;
    Ok((identity, token))
}
pub fn cookie(token: &str, secure: bool) -> String {
    format!(
        "teaching_session={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}",
        if token.is_empty() { 0 } else { 28800 },
        if secure { "; Secure" } else { "" }
    )
}
fn token(request: &Request) -> Option<String> {
    request
        .headers()
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|s| {
            s.trim()
                .strip_prefix("teaching_session=")
                .map(str::to_owned)
        })
}
pub async fn guard(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response> {
    let path = request.uri().path().trim_end_matches('/').to_owned();
    if !path.starts_with("/api/") {
        return Ok(next.run(request).await);
    }
    let write = !matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS");
    if write {
        if let Some(origin) = request.headers().get(header::ORIGIN) {
            let origin = origin.to_str().unwrap_or("");
            let host = request
                .headers()
                .get(header::HOST)
                .and_then(|h| h.to_str().ok())
                .unwrap_or("");
            if origin != format!("http://{host}")
                && origin != format!("https://{host}")
                && !state.allowed_origins.iter().any(|s| s == origin)
            {
                return Err(ApiError(StatusCode::FORBIDDEN, "请求来源不被允许".into()));
            }
        }
        if request
            .headers()
            .get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site")
        {
            return Err(ApiError(StatusCode::FORBIDDEN, "拒绝跨站修改请求".into()));
        }
    }
    let session_token = token(&request);
    let auth_state = state.clone();
    let identity = tokio::task::spawn_blocking(move || -> Result<Option<Identity>> {
        let Some(token) = session_token else { return Ok(None) };
        let index=auth_state.next_reader.fetch_add(1,std::sync::atomic::Ordering::Relaxed)%auth_state.readers.len();
        let conn = auth_state.readers[index].lock().map_err(ApiError::internal)?;
        let row: Option<(String,String)> = conn.query_row("SELECT subject,role FROM auth_session WHERE token_hash=? AND expires_at>unixepoch()",[token_hash(&token)],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        Ok(row.map(|(id,role)|Identity { name:id.clone(),id,role:if role=="admin"{Role::Admin}else{Role::Student} }))
    }).await.map_err(ApiError::internal)??;
    let public_login = path == "/api/auth/login" || path == "/api/reservations/login";
    let student_action = path.starts_with("/api/reservations/")
        && ["/vote", "/scramble", "/result"]
            .iter()
            .any(|s| path.ends_with(s))
        && path.split('/').count() == 5;
    let private_read =
        path.ends_with("/records") || path == "/api/auth/me" || path == "/api/auth/audit";
    if (write && !public_login)
        || student_action
        || private_read
        || path.ends_with("/init-students")
    {
        let who = identity
            .as_ref()
            .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "请先登录".into()))?;
        if student_action {
            if who.role != Role::Student {
                return Err(ApiError(StatusCode::FORBIDDEN, "请使用学生账号操作".into()));
            }
        } else if !matches!(
            path.as_str(),
            "/api/auth/me" | "/api/auth/logout" | "/api/auth/password"
        ) && who.role != Role::Admin
        {
            return Err(ApiError(StatusCode::FORBIDDEN, "需要管理员权限".into()));
        }
    }
    if let Some(identity) = identity {
        request.extensions_mut().insert(identity);
    }
    Ok(next.run(request).await)
}
pub fn audit(db: &Connection, actor: &str, action: &str, details: serde_json::Value) -> Result<()> {
    db.execute(
        "INSERT INTO audit_log(actor,action,details) VALUES (?,?,?)",
        rusqlite::params![actor, action, details.to_string()],
    )?;
    Ok(())
}
pub fn change_password(
    state: &AppState,
    identity: &Identity,
    current: &str,
    new: &str,
) -> Result<()> {
    if new.len() < 12 || new.len() > 1024 {
        return Err(ApiError::bad("新密码长度须为 12–1024 字节"));
    }
    let sql = if identity.role == Role::Admin {
        "SELECT password FROM auth_user WHERE id=?"
    } else {
        "SELECT password FROM student WHERE studentId=?"
    };
    let old: String =
        state
            .db
            .lock()
            .map_err(ApiError::internal)?
            .query_row(sql, [&identity.id], |r| r.get(0))?;
    if !verify(current, &old) {
        return Err(ApiError::bad("原密码错误"));
    }
    let hash = hash_password(new)?;
    let mut db = state.db.lock().map_err(ApiError::internal)?;
    let tx = db.transaction()?;
    let sql = if identity.role == Role::Admin {
        "UPDATE auth_user SET password=? WHERE id=?"
    } else {
        "UPDATE student SET password=? WHERE studentId=?"
    };
    tx.execute(sql, rusqlite::params![hash, identity.id])?;
    tx.execute(
        "DELETE FROM auth_session WHERE subject=? AND role=?",
        rusqlite::params![
            identity.id,
            if identity.role == Role::Admin {
                "admin"
            } else {
                "student"
            }
        ],
    )?;
    audit(&tx, &identity.id, "password_changed", json!({}))?;
    tx.commit()?;
    if identity.role == Role::Admin {
        let _ = std::fs::remove_file(state.data.join("admin-bootstrap.txt"));
    }
    Ok(())
}
