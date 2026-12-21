use super::{repository::ZoneAccess, requests, responses, service};
use crate::{
    error::ApiResult,
    http::{
        authorization::{Authenticated, PartnerContext},
        permissions::{Permission, Scope, ScopeType},
        validation::{ValidatedJson, ValidatedPath, ValidatedQuery},
    },
    state::ApiState,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use axum_macros::debug_handler;
use axum_valid::Valid;

fn access(user: &PartnerContext, operation: ScopeType) -> ApiResult<ZoneAccess> {
    Ok(match user.resource_scope(operation)? {
        Scope::Own => ZoneAccess::PartnerOwned {
            partner_id: user.partner_id,
            user_id: user.user_id,
        },
        Scope::PartnerAll => ZoneAccess::Partner {
            partner_id: user.partner_id,
        },
        _ => return Err(crate::error::ApiError::AccessDenied),
    })
}

#[debug_handler]
pub async fn list(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    input: ValidatedQuery<requests::ListZones>,
) -> ApiResult<responses::ListZones> {
    current_user.require(Permission::ZonesView)?;
    let scope = access(&current_user, ScopeType::View)?;
    let Valid(Query(input)) = input?;
    service::list_with_scope(&state, input, scope).await
}

#[debug_handler]
pub async fn get_one(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::ZoneId>,
) -> ApiResult<responses::Zone> {
    current_user.require(Permission::ZonesView)?;
    let scope = access(&current_user, ScopeType::View)?;
    let Valid(Path(id)) = id?;
    service::get_with_scope(&state, id.zone_id, scope).await
}

#[debug_handler]
pub async fn create(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    input: ValidatedJson<requests::CreateZone>,
) -> ApiResult<(StatusCode, responses::Created)> {
    current_user.require(Permission::ZonesWrite)?;
    access(&current_user, ScopeType::Write)?;
    let Valid(Json(input)) = input?;
    Ok((
        StatusCode::CREATED,
        service::create_with_scope(
            &state,
            input,
            Some(current_user.user_id),
            crate::features::cameras::repository::CameraAccess::Partner {
                partner_id: current_user.partner_id,
            },
        )
        .await?,
    ))
}

#[debug_handler]
pub async fn update(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::ZoneId>,
    input: ValidatedJson<requests::UpdateZone>,
) -> ApiResult<responses::Zone> {
    current_user.require(Permission::ZonesWrite)?;
    let scope = access(&current_user, ScopeType::Write)?;
    let Valid(Path(id)) = id?;
    let Valid(Json(input)) = input?;
    service::update_with_scope(
        &state,
        id.zone_id,
        input,
        scope,
        crate::features::cameras::repository::CameraAccess::Partner {
            partner_id: current_user.partner_id,
        },
    )
    .await
}

#[debug_handler]
pub async fn delete(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::ZoneId>,
) -> ApiResult<StatusCode> {
    current_user.require(Permission::ZonesDelete)?;
    let scope = access(&current_user, ScopeType::Delete)?;
    let Valid(Path(id)) = id?;
    service::delete_with_scope(&state, id.zone_id, scope).await?;
    Ok(StatusCode::NO_CONTENT)
}
