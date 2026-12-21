use super::{repository::ZoneAccess, requests, responses, service};
use crate::{
    error::{ApiError, ApiResult},
    features::cameras::repository::CameraAccess,
    http::{
        authorization::{Authenticated, AuthenticatedPrincipal, AuthenticatedUser, Principal},
        permissions::{Permission, ServicePermission},
        validation::{ValidatedJson, ValidatedPath, ValidatedQuery},
    },
    state::ApiState,
    types::CameraView,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use axum_macros::debug_handler;
use axum_valid::Valid;

// GET /zones
#[debug_handler]
pub async fn list_zones(
    maybe_principal: Option<AuthenticatedPrincipal>,
    State(state): State<ApiState>,
    input: ValidatedQuery<requests::ListZones>,
) -> ApiResult<responses::ListZones> {
    // Приходится сначала валидировать из-за view
    let Valid(Query(input)) = input?;

    if let Some(AuthenticatedPrincipal(principal)) = maybe_principal {
        principal.require(Permission::ZonesView)?;
        return service::list_with_scope(&state, input, ZoneAccess::for_read(&principal)).await;
    }

    if input.view == CameraView::Map {
        return service::list_with_scope(&state, input, ZoneAccess::Public).await;
    }

    Err(ApiError::Unauthenticated)
}

// GET /zones/{zone_id}
#[debug_handler]
pub async fn get_zone(
    user: Option<AuthenticatedUser>,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::ZoneId>,
) -> ApiResult<responses::Zone> {
    let access = match user {
        Some(AuthenticatedUser(user)) => {
            user.require(Permission::ZonesView)?;
            ZoneAccess::for_user_read(&user)
        }
        None => ZoneAccess::Public,
    };
    let Valid(Path(id)) = id?;
    service::get_with_scope(&state, id.zone_id, access).await
}

// POST /zones/new
#[debug_handler]
pub async fn create_zone(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<ApiState>,
    input: ValidatedJson<requests::CreateZone>,
) -> ApiResult<(StatusCode, responses::Created)> {
    user.require(Permission::ZonesWrite)?;
    let Valid(Json(input)) = input?;
    let camera_scope = CameraAccess::for_user_read(&user);
    let created =
        service::create_with_scope(&state, input, Some(user.user_id), camera_scope).await?;
    Ok((StatusCode::CREATED, created))
}

// PUT /zones/{zone_id}
#[debug_handler]
pub async fn update_zone(
    AuthenticatedPrincipal(principal): AuthenticatedPrincipal,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::ZoneId>,
    input: ValidatedJson<requests::UpdateZone>,
) -> ApiResult<responses::Zone> {
    let (scope, camera_scope) = match &principal {
        Principal::User(user) => {
            user.require(Permission::ZonesWrite)?;
            (
                ZoneAccess::for_user_write(user),
                CameraAccess::for_user_read(user),
            )
        }
        Principal::Service(caller) => {
            caller.require(ServicePermission::ZoneOccupancyWrite)?;
            (ZoneAccess::All, CameraAccess::All)
        }
    };
    let Valid(Path(id)) = id?;
    let Valid(Json(input)) = input?;
    if matches!(principal, Principal::Service(_)) && input.has_configuration_changes() {
        return Err(ApiError::AccessDenied);
    }

    service::update_with_scope(&state, id.zone_id, input, scope, camera_scope).await
}

// DELETE /zones/{zone_id}
#[debug_handler]
pub async fn delete_zone(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::ZoneId>,
) -> ApiResult<StatusCode> {
    user.require(Permission::ZonesDelete)?;
    let Valid(Path(id)) = id?;
    service::delete_with_scope(&state, id.zone_id, ZoneAccess::for_user_write(&user)).await?;
    Ok(StatusCode::NO_CONTENT)
}
