use crate::{
    error::{ApiError, ApiResult},
    features::zones::{repository::ZoneAccess, service as zones},
    state::ApiState,
};

use super::{
    repository::{self, ForecastAccess},
    requests, responses,
};

fn missing() -> ApiError {
    ApiError::NotFound("forecast".into())
}

fn invalid_capacity() -> ApiError {
    ApiError::UnprocessableEntity("predicted_occupied must not exceed capacity".into())
}

#[tracing::instrument(skip(state), err)]
pub async fn list_forecasts(
    state: &ApiState,
    query: requests::ListForecasts,
    access: ForecastAccess,
) -> ApiResult<responses::ListForecasts> {
    if query.view == requests::ForecastView::Map && query.is_active == Some(false) {
        return Ok(responses::ListForecasts::Map(Vec::new()));
    }
    repository::list_forecasts(&state.pool, query, access).await
}

#[tracing::instrument(skip(state), err)]
pub async fn get_forecast(
    state: &ApiState,
    id: i32,
    access: ForecastAccess,
) -> ApiResult<responses::ForecastPoint> {
    repository::get_forecast(&state.pool, id, access)
        .await?
        .ok_or_else(missing)
}

#[tracing::instrument(skip(state, input), err)]
pub async fn create_forecast(
    state: &ApiState,
    input: requests::CreateForecast,
    scope: ZoneAccess,
    created_by: Option<i32>,
) -> ApiResult<responses::CreatedForecast> {
    if input.predicted_for < input.generated_at {
        return Err(ApiError::UnprocessableEntity(
            "predicted_for must be at or after generated_at".into(),
        ));
    }
    if input
        .capacity
        .is_some_and(|capacity| input.predicted_occupied > capacity)
    {
        return Err(invalid_capacity());
    }

    let zone_id = input.zone_id;
    match repository::create_forecast(&state.pool, input, scope, created_by).await? {
        Some(forecast_id) => Ok(responses::CreatedForecast { forecast_id }),
        None => match zones::observation_insert_error(state, zone_id, scope).await {
            ApiError::UnprocessableEntity(_) => Err(invalid_capacity()),
            error => Err(error),
        },
    }
}

#[tracing::instrument(skip(state, input), err)]
pub async fn update_forecast(
    state: &ApiState,
    id: i32,
    input: requests::UpdateForecast,
    access: ForecastAccess,
) -> ApiResult<responses::ForecastPoint> {
    if input.is_empty() {
        return get_forecast(state, id, access).await;
    }

    if let Some(forecast) = repository::update_forecast(&state.pool, id, input, access).await? {
        return Ok(forecast);
    }

    if !repository::forecast_exists(&state.pool, id, access).await? {
        return Err(missing());
    }

    Err(ApiError::UnprocessableEntity(
        "predicted_occupied must not exceed capacity and predicted_for must be at or after generated_at".into(),
    ))
}

#[tracing::instrument(skip(state), err)]
pub async fn delete_forecast(state: &ApiState, id: i32, access: ForecastAccess) -> ApiResult<()> {
    if !repository::delete_forecast(&state.pool, id, access).await? {
        return Err(missing());
    }
    Ok(())
}
