use crate::{ApiError, AppState, Result, auth, contracts::*};
use axum::{
    Extension, Json, Router,
    extract::{Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::json;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/login", post(admin_login))
        .route("/api/reservations/login", post(student_login))
        .route("/api/auth/me", get(me))
        .route("/api/auth/logout", post(logout))
        .route("/api/auth/password", post(password))
        .route("/api/auth/audit", get(audit))
        .route("/api/auth/students", post(create_student))
        .route("/api/openapi.json", get(openapi))
        .layer(axum::extract::DefaultBodyLimit::max(16 * 1024))
}
async fn login(
    state: AppState,
    username: String,
    password: String,
    role: Role,
) -> Result<Response> {
    let permit = state
        .login_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError(StatusCode::TOO_MANY_REQUESTS, "登录繁忙，请稍后重试".into()))?;
    let secure = state.secure_cookie;
    let (identity, token) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        auth::login(&state, &username, &password, role)
    })
    .await
    .map_err(ApiError::internal)??;
    let response = json!({"success":true,"data":{"user":identity,"student":{"studentId":identity.id,"name":identity.name},"message":"登录成功"}});
    Ok((
        [(header::SET_COOKIE, auth::cookie(&token, secure))],
        Json(response),
    )
        .into_response())
}
#[utoipa::path(post,path="/api/auth/login",request_body=LoginRequest,responses((status=200,description="登录成功，设置 HttpOnly 会话 Cookie"),(status=401,description="凭据无效"),(status=429,description="登录限流")))]
async fn admin_login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> Result<Response> {
    login(state, body.username, body.password, Role::Admin).await
}
#[utoipa::path(post,path="/api/reservations/login",request_body=StudentLoginRequest,responses((status=200,description="学生会话建立")))]
async fn student_login(
    State(state): State<AppState>,
    Json(body): Json<StudentLoginRequest>,
) -> Result<Response> {
    login(state, body.student_id, body.password, Role::Student).await
}
#[utoipa::path(get,path="/api/auth/me",responses((status=200,body=Identity),(status=401,description="未登录")))]
async fn me(Extension(identity): Extension<Identity>) -> Json<Identity> {
    Json(identity)
}
async fn logout(State(state): State<AppState>, request: Request) -> Result<Response> {
    let cookie = request
        .headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let token = cookie
        .split(';')
        .find_map(|s| s.trim().strip_prefix("teaching_session="))
        .unwrap_or("")
        .to_owned();
    let secure = state.secure_cookie;
    tokio::task::spawn_blocking(move || -> Result<()> {
        state.db.lock().map_err(ApiError::internal)?.execute(
            "DELETE FROM auth_session WHERE token_hash=?",
            [auth::token_hash(&token)],
        )?;
        Ok(())
    })
    .await
    .map_err(ApiError::internal)??;
    Ok((
        [(header::SET_COOKIE, auth::cookie("", secure))],
        StatusCode::NO_CONTENT,
    )
        .into_response())
}
#[utoipa::path(post,path="/api/auth/password",request_body=ChangePasswordRequest,responses((status=204,description="密码已更改，所有会话已退出")))]
async fn password(
    State(state): State<AppState>,
    Extension(identity): Extension<Identity>,
    Json(body): Json<ChangePasswordRequest>,
) -> Result<StatusCode> {
    tokio::task::spawn_blocking(move || {
        auth::change_password(
            &state,
            &identity,
            &body.current_password,
            &body.new_password,
        )
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(StatusCode::NO_CONTENT)
}
async fn audit(State(state): State<AppState>) -> Result<Json<serde_json::Value>> {
    let data = tokio::task::spawn_blocking(move || {
        let db = state.db.lock().map_err(ApiError::internal)?;
        crate::db::query(
            &db,
            "SELECT * FROM audit_log ORDER BY id DESC LIMIT 200",
            &[],
        )
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(Json(json!(data)))
}
#[utoipa::path(post,path="/api/auth/students",request_body=CreateStudentRequest,responses((status=201,description="管理员创建学生账号")))]
async fn create_student(
    State(state): State<AppState>,
    Extension(actor): Extension<Identity>,
    Json(body): Json<CreateStudentRequest>,
) -> Result<StatusCode> {
    if body.student_id.trim().is_empty()
        || body.student_id.len() > 128
        || body.name.trim().is_empty()
        || body.name.len() > 200
        || body.password.len() < 12
        || body.password.len() > 1024
    {
        return Err(ApiError::bad(
            "学号、姓名不能为空，密码至少 12 个字符；字段超长时请缩短",
        ));
    }
    let permit = state
        .login_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError(StatusCode::TOO_MANY_REQUESTS, "账号操作繁忙".into()))?;
    tokio::task::spawn_blocking(move || -> Result<()> {
        let _permit = permit;
        let hash = auth::hash_password(&body.password)?;
        let mut db = state.db.lock().map_err(ApiError::internal)?;
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO student(studentId,name,password) VALUES (?,?,?)",
            rusqlite::params![body.student_id.trim(), body.name.trim(), hash],
        )?;
        auth::audit(
            &tx,
            &actor.id,
            "student_created",
            json!({"studentId":body.student_id}),
        )?;
        tx.commit()?;
        Ok(())
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(StatusCode::CREATED)
}
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        admin_login,
        student_login,
        me,
        password,
        create_student,
        crate::reservation_routes::create,
        crate::reservation_routes::resolve_tie
    ),
    components(schemas(
        LoginRequest,
        StudentLoginRequest,
        Identity,
        Role,
        ResolveTieRequest,
        CreateActivityRequest,
        ActivityStatus,
        ChangePasswordRequest,
        CreateStudentRequest
    ))
)]
struct ApiDoc;
async fn openapi() -> Json<utoipa::openapi::OpenApi> {
    use utoipa::OpenApi;
    Json(ApiDoc::openapi())
}
