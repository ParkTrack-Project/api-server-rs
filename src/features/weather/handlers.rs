use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use axum_macros::debug_handler;
use axum_valid::Valid;

use crate::{
    error::ApiResult,
    http::{
        authorization::AuthenticatedService,
        permissions::ServicePermission,
        validation::{ValidatedJson, ValidatedPath, ValidatedQuery},
    },
    state::ApiState,
};

use super::{requests, responses, service};

// GET /weather
#[debug_handler]
pub(crate) async fn list_weather(
    AuthenticatedService(caller): AuthenticatedService,
    State(state): State<ApiState>,
    query: ValidatedQuery<requests::ListWeather>,
) -> ApiResult<responses::ListWeather> {
    caller.require(ServicePermission::WeatherView)?;
    let Valid(Query(query)) = query?;
    service::list_weather(&state, query).await
}

// GET /weather/{camera_id}/{observed_at}
#[debug_handler]
pub(crate) async fn get_weather(
    AuthenticatedService(caller): AuthenticatedService,
    State(state): State<ApiState>,
    key: ValidatedPath<requests::WeatherKey>,
) -> ApiResult<responses::WeatherObservation> {
    caller.require(ServicePermission::WeatherView)?;
    let Valid(Path(key)) = key?;
    service::get_weather(&state, key).await
}

// PUT /weather/{camera_id}/{observed_at}
#[debug_handler]
pub(crate) async fn upsert_weather(
    AuthenticatedService(caller): AuthenticatedService,
    State(state): State<ApiState>,
    key: ValidatedPath<requests::WeatherKey>,
    input: ValidatedJson<requests::UpsertWeather>,
) -> ApiResult<(StatusCode, responses::WeatherKey)> {
    caller.require(ServicePermission::WeatherWrite)?;
    let Valid(Path(key)) = key?;
    let Valid(Json(input)) = input?;
    let (key, inserted) = service::upsert_weather(&state, key, input).await?;
    let status = if inserted {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, key))
}
