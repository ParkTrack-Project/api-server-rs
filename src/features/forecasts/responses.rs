use axum::{
    Json,
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::FromRow;

#[derive(Debug, FromRow, Serialize)]
pub struct ForecastPoint {
    pub forecast_id: i32,
    pub zone_id: i32,
    pub camera_id: Option<i32>,
    pub partner_id: Option<i32>,
    pub model_type: String,
    pub model_version: Option<String>,
    pub generated_at: DateTime<Utc>,
    pub predicted_for: DateTime<Utc>,
    pub capacity: i32,
    pub predicted_occupied: i32,
    pub predicted_free_count: i32,
    pub probability_free_space: f64,
    pub confidence: f64,
    pub confidence_level: Option<String>,
    pub metadata: Option<Value>,
    pub created_by_user_id: Option<i32>,
}

#[derive(Debug, FromRow, Serialize)]
pub struct ForecastSeriesPoint {
    pub model_type: String,
    pub generated_at: DateTime<Utc>,
    pub predicted_for: DateTime<Utc>,
    pub capacity: i32,
    pub predicted_occupied: i32,
    pub predicted_free_count: i32,
    pub probability_free_space: f64,
    pub confidence: f64,
    pub confidence_level: Option<String>,
}

#[derive(Debug, FromRow, Serialize)]
pub struct ForecastMapItem {
    pub zone_id: i32,
    pub camera_id: Option<i32>,
    pub generated_at: DateTime<Utc>,
    pub predicted_for: DateTime<Utc>,
    pub capacity: i32,
    pub predicted_occupied: i32,
    pub predicted_free_count: i32,
    pub probability_free_space: f64,
    pub confidence: f64,
    pub confidence_level: Option<String>,
    pub geometry: Value,
    pub pay: i32,
    pub zone_type: String,
    pub location_type: Option<String>,
    pub is_accessible: Option<bool>,
    pub is_active: bool,
}

#[derive(Debug, Serialize)]
pub struct CreatedForecast {
    pub forecast_id: i32,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum ListForecasts {
    Points(Vec<ForecastPoint>),
    Series(Vec<ForecastSeriesPoint>),
    Map(Vec<ForecastMapItem>),
}

impl IntoResponse for ForecastPoint {
    fn into_response(self) -> Response {
        Json(self).into_response()
    }
}

impl IntoResponse for CreatedForecast {
    fn into_response(self) -> Response {
        Json(self).into_response()
    }
}

impl IntoResponse for ListForecasts {
    fn into_response(self) -> Response {
        Json(self).into_response()
    }
}
