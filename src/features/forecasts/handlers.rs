use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use axum_macros::debug_handler;
use axum_valid::Valid;

use crate::{
    error::{ApiError, ApiResult},
    features::zones::repository::ZoneAccess,
    http::{
        authorization::{Authenticated, AuthenticatedPrincipal, AuthenticatedUser, Principal},
        permissions::{GlobalRole, Permission, ServicePermission},
        validation::{ValidatedJson, ValidatedPath, ValidatedQuery},
    },
    state::ApiState,
};

use super::{repository::ForecastAccess, requests, responses, service};

fn read_access(role: GlobalRole) -> ForecastAccess {
    match role {
        GlobalRole::User => ForecastAccess::Public,
        GlobalRole::Admin => ForecastAccess::All,
    }
}

// GET /forecasts
#[debug_handler]
pub async fn list_forecasts(
    user: Option<AuthenticatedUser>,
    State(state): State<ApiState>,
    query: ValidatedQuery<requests::ListForecasts>,
) -> ApiResult<responses::ListForecasts> {
    let Valid(Query(query)) = query?;
    let access = match user {
        Some(AuthenticatedUser(user)) => {
            user.require(Permission::ForecastsView)?;
            read_access(user.global_role)
        }
        None if query.view == requests::ForecastView::Map => ForecastAccess::Public,
        None => return Err(ApiError::Unauthenticated),
    };
    service::list_forecasts(&state, query, access).await
}

// GET /forecasts/{forecast_id}
#[debug_handler]
pub async fn get_forecast(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<ApiState>,
    path: ValidatedPath<requests::ForecastId>,
) -> ApiResult<responses::ForecastPoint> {
    user.require(Permission::ForecastsView)?;
    let Valid(Path(path)) = path?;
    service::get_forecast(&state, path.forecast_id, read_access(user.global_role)).await
}

// POST /forecasts/new
#[debug_handler]
pub async fn create_forecast(
    AuthenticatedPrincipal(caller): AuthenticatedPrincipal,
    State(state): State<ApiState>,
    input: ValidatedJson<requests::CreateForecast>,
) -> ApiResult<(StatusCode, responses::CreatedForecast)> {
    let (scope, created_by) = match caller {
        Principal::User(user) => {
            user.require(Permission::ForecastsWrite)?;
            (ZoneAccess::for_user_write(&user), Some(user.user_id))
        }
        Principal::Service(service) => {
            service.require(ServicePermission::ForecastsWrite)?;
            (ZoneAccess::All, None)
        }
    };
    let Valid(Json(input)) = input?;
    let created = service::create_forecast(&state, input, scope, created_by).await?;
    Ok((StatusCode::CREATED, created))
}

// PUT /forecasts/{forecast_id}
#[debug_handler]
pub async fn update_forecast(
    AuthenticatedPrincipal(caller): AuthenticatedPrincipal,
    State(state): State<ApiState>,
    path: ValidatedPath<requests::ForecastId>,
    input: ValidatedJson<requests::UpdateForecast>,
) -> ApiResult<responses::ForecastPoint> {
    let access = match caller {
        Principal::User(user) => {
            user.require(Permission::ForecastsWrite)?;
            ForecastAccess::All
        }
        Principal::Service(service) => {
            service.require(ServicePermission::ForecastsWrite)?;
            ForecastAccess::ServiceGenerated
        }
    };
    let Valid(Path(path)) = path?;
    let Valid(Json(input)) = input?;
    service::update_forecast(&state, path.forecast_id, input, access).await
}

// DELETE /forecasts/{forecast_id}
#[debug_handler]
pub async fn delete_forecast(
    AuthenticatedPrincipal(caller): AuthenticatedPrincipal,
    State(state): State<ApiState>,
    path: ValidatedPath<requests::ForecastId>,
) -> ApiResult<StatusCode> {
    let Principal::User(user) = caller else {
        return Err(ApiError::Forbidden(Permission::ForecastsDelete));
    };
    user.require(Permission::ForecastsDelete)?;
    let Valid(Path(path)) = path?;
    service::delete_forecast(&state, path.forecast_id, ForecastAccess::All).await?;
    Ok(StatusCode::NO_CONTENT)
}
