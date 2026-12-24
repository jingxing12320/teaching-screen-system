use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, TS, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "../../shared/contracts/")]
pub enum Role {
    Admin,
    Student,
}

#[derive(Clone, Serialize, Deserialize, TS, ToSchema)]
#[ts(export, export_to = "../../shared/contracts/")]
pub struct Identity {
    pub id: String,
    pub name: String,
    pub role: Role,
}

#[derive(Deserialize, TS, ToSchema)]
#[ts(export, export_to = "../../shared/contracts/")]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Deserialize, TS, ToSchema)]
#[ts(export, export_to = "../../shared/contracts/")]
pub struct StudentLoginRequest {
    #[serde(rename = "studentId")]
    pub student_id: String,
    pub password: String,
}

#[derive(Deserialize, TS, ToSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../shared/contracts/")]
pub struct CreateStudentRequest {
    pub student_id: String,
    pub name: String,
    pub password: String,
}

#[derive(Deserialize, TS, ToSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../shared/contracts/")]
pub struct ResolveTieRequest {
    pub slot_ids: Vec<i32>,
    pub reason: String,
}

#[derive(Deserialize, TS, ToSchema)]
#[ts(export, export_to = "../../shared/contracts/")]
pub struct CreateActivityRequest {
    pub title: String,
    pub capacity: i32,
    pub slots: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, TS, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export, export_to = "../../shared/contracts/")]
pub enum ActivityStatus {
    Round1Voting,
    PendingAdmin,
    Round2Scramble,
    Completed,
}

#[derive(Deserialize, TS, ToSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../shared/contracts/")]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

pub fn parse<T: serde::de::DeserializeOwned>(value: &serde_json::Value) -> crate::Result<T> {
    serde_json::from_value(value.clone())
        .map_err(|e| crate::ApiError::bad(format!("请求字段无效: {e}")))
}
