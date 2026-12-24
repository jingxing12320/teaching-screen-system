use crate::{ApiError, AppState, Result, auth, contracts::*, reservations};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde_json::{Value, json};
use std::collections::HashMap;

#[utoipa::path(post,path="/api/reservations/create",request_body=CreateActivityRequest,responses((status=201,description="创建预约活动")))]
pub async fn create(
    State(state): State<AppState>,
    Extension(actor): Extension<Identity>,
    Json(body): Json<CreateActivityRequest>,
) -> Result<(StatusCode, Json<Value>)> {
    let result = mutate(
        state,
        actor,
        "reservations/create".into(),
        json!({"title":body.title,"capacity":body.capacity,"slots":body.slots}),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(result)))
}
#[utoipa::path(post,path="/api/reservations/{id}/resolve-tie",params(("id"=i64,Path,description="活动 ID")),request_body=ResolveTieRequest,responses((status=200,description="裁决并完成摇号"),(status=400,description="选择无效或活动阶段不符")))]
pub async fn resolve_tie(
    State(state): State<AppState>,
    Extension(actor): Extension<Identity>,
    Path(id): Path<i64>,
    Json(body): Json<ResolveTieRequest>,
) -> Result<Json<Value>> {
    if id <= 0 {
        return Err(ApiError::bad("无效活动 ID"));
    }
    Ok(Json(
        mutate(
            state,
            actor,
            format!("reservations/{id}/resolve-tie"),
            json!({"slotIds":body.slot_ids,"reason":body.reason}),
        )
        .await?,
    ))
}
async fn mutate(state: AppState, actor: Identity, path: String, body: Value) -> Result<Value> {
    tokio::task::spawn_blocking(move || -> Result<Value> {
        let mut db = state.db.lock().map_err(ApiError::internal)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let result = reservations::handle(
            &tx,
            "POST",
            &path.split('/').collect::<Vec<_>>(),
            &HashMap::new(),
            &body,
        )?;
        auth::audit(&tx, &actor.id, &format!("POST {path}"), body)?;
        tx.commit()?;
        Ok(result)
    })
    .await
    .map_err(ApiError::internal)?
}
