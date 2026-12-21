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
        authorization::{Authenticated, AuthenticatedPrincipal, Principal},
        permissions::{GlobalRole, Permission, ServicePermission},
        validation::{ValidatedJson, ValidatedPath, ValidatedQuery},
    },
    state::ApiState,
};

use super::{repository::ObservationAccess, requests, responses, service};

// GET /occupancy
#[debug_handler]
pub async fn list_observations(
    AuthenticatedPrincipal(caller): AuthenticatedPrincipal,
    State(state): State<ApiState>,
    query: ValidatedQuery<requests::ListObservations>,
) -> ApiResult<responses::ListObservations> {
    let access = match caller {
        Principal::User(user) => {
            user.require(Permission::OccupancyView)?;
            if user.global_role == GlobalRole::Admin {
                ObservationAccess::All
            } else {
                ObservationAccess::Public
            }
        }
        Principal::Service(service) => {
            service.require(ServicePermission::OccupancyView)?;
            ObservationAccess::All
        }
    };
    let Valid(Query(query)) = query?;
    service::list_observations(&state, query, access).await
}

// GET /occupancy/{observation_id}
#[debug_handler]
pub async fn get_observation(
    AuthenticatedPrincipal(caller): AuthenticatedPrincipal,
    State(state): State<ApiState>,
    path: ValidatedPath<requests::ObservationId>,
) -> ApiResult<responses::Observation> {
    let access = match caller {
        Principal::User(user) => {
            user.require(Permission::OccupancyView)?;
            if user.global_role == GlobalRole::Admin {
                ObservationAccess::All
            } else {
                ObservationAccess::Public
            }
        }
        Principal::Service(service) => {
            service.require(ServicePermission::OccupancyView)?;
            ObservationAccess::All
        }
    };
    let Valid(Path(path)) = path?;
    service::get_observation(&state, path.observation_id, access).await
}

// POST /occupancy/new
#[debug_handler]
pub async fn create_observation(
    AuthenticatedPrincipal(caller): AuthenticatedPrincipal,
    State(state): State<ApiState>,
    input: ValidatedJson<requests::CreateObservation>,
) -> ApiResult<(StatusCode, responses::CreatedObservation)> {
    let (scope, created_by) = match caller {
        Principal::User(user) => {
            user.require(Permission::OccupancyWrite)?;
            (ZoneAccess::for_user_write(&user), Some(user.user_id))
        }
        Principal::Service(service) => {
            service.require(ServicePermission::OccupancyWrite)?;
            (ZoneAccess::All, None)
        }
    };
    let Valid(Json(input)) = input?;
    let created = service::create_observation(&state, input, scope, created_by).await?;
    Ok((StatusCode::CREATED, created))
}

// PUT /occupancy/{observation_id}
#[debug_handler]
pub async fn update_observation(
    AuthenticatedPrincipal(caller): AuthenticatedPrincipal,
    State(state): State<ApiState>,
    path: ValidatedPath<requests::ObservationId>,
    input: ValidatedJson<requests::UpdateObservation>,
) -> ApiResult<responses::Observation> {
    let access = match caller {
        Principal::User(user) => {
            user.require(Permission::OccupancyWrite)?;
            ObservationAccess::All
        }
        Principal::Service(service) => {
            service.require(ServicePermission::OccupancyWrite)?;
            ObservationAccess::Detector
        }
    };
    let Valid(Path(path)) = path?;
    let Valid(Json(input)) = input?;
    service::update_observation(&state, path.observation_id, input, access).await
}

// DELETE /occupancy/{observation_id}
#[debug_handler]
pub async fn delete_observation(
    AuthenticatedPrincipal(caller): AuthenticatedPrincipal,
    State(state): State<ApiState>,
    path: ValidatedPath<requests::ObservationId>,
) -> ApiResult<StatusCode> {
    let Principal::User(user) = caller else {
        return Err(ApiError::Forbidden(Permission::OccupancyDelete));
    };
    user.require(Permission::OccupancyDelete)?;
    if user.global_role != GlobalRole::Admin {
        return Err(ApiError::AccessDenied);
    }
    let Valid(Path(path)) = path?;
    service::delete_observation(&state, path.observation_id, ObservationAccess::All).await?;
    Ok(StatusCode::NO_CONTENT)
}
