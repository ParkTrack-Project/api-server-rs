use super::{requests, responses, service};
use crate::{
    error::ApiResult,
    http::{
        authorization::{Authenticated, AuthenticatedUser, PartnerContext},
        permissions::{GlobalRole, Permission},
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

// GET /partners
#[debug_handler]
pub async fn list_partners(
    AuthenticatedUser(current_user): AuthenticatedUser,
    State(state): State<ApiState>,
    input: ValidatedQuery<requests::ListPartners>,
) -> ApiResult<responses::Page<responses::Partner>> {
    if current_user.global_role == GlobalRole::Admin {
        current_user.require(Permission::AdminPartnersView)?;
    }
    let Valid(Query(input)) = input?;
    service::list(&state, &current_user, input).await
}

// GET /partners/{partner_id}
#[debug_handler]
pub async fn get_partner(
    AuthenticatedUser(current_user): AuthenticatedUser,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::PartnerId>,
) -> ApiResult<responses::Partner> {
    if current_user.global_role == GlobalRole::Admin {
        current_user.require(Permission::AdminPartnersView)?;
    }

    let Valid(Path(id)) = id?;
    service::get(&state, &current_user, id.partner_id).await
}

// POST /partners
#[debug_handler]
pub async fn create_partner(
    AuthenticatedUser(current_user): AuthenticatedUser,
    State(state): State<ApiState>,
    input: ValidatedJson<requests::CreatePartner>,
) -> ApiResult<(StatusCode, responses::Created)> {
    current_user.require(Permission::AdminPartnersManage)?;
    let Valid(Json(input)) = input?;
    Ok((StatusCode::CREATED, service::create(&state, input).await?))
}

// PUT /partners/{partner_id}
#[debug_handler]
pub async fn update_partner(
    AuthenticatedUser(current_user): AuthenticatedUser,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::PartnerId>,
    input: ValidatedJson<requests::UpdatePartner>,
) -> ApiResult<responses::Partner> {
    current_user.require(Permission::AdminPartnersManage)?;
    let Valid(Path(id)) = id?;
    let Valid(Json(input)) = input?;
    service::update(&state, &current_user, id.partner_id, input).await
}

// DELETE /partners/{partner_id}
#[debug_handler]
pub async fn disable_partner(
    AuthenticatedUser(current_user): AuthenticatedUser,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::PartnerId>,
) -> ApiResult<StatusCode> {
    current_user.require(Permission::AdminPartnersManage)?;
    let Valid(Path(id)) = id?;
    service::disable(&state, &current_user, id.partner_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// GET /partners/{partner_id}/members
#[debug_handler]
pub async fn list_members(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    input: ValidatedQuery<requests::ListMembers>,
) -> ApiResult<responses::Page<responses::Member>> {
    current_user.require(Permission::PartnerMembersView)?;
    let Valid(Query(input)) = input?;
    service::list_members(&state, &current_user, input).await
}

// GET /partners/{partner_id}/members/{user_id}
#[debug_handler]
pub async fn get_member(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::MemberId>,
) -> ApiResult<responses::Member> {
    current_user.require(Permission::PartnerMembersView)?;
    let Valid(Path(id)) = id?;
    service::get_member(&state, &current_user, id.user_id).await
}

// POST /partners/{partner_id}/members
#[debug_handler]
pub async fn create_member(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    input: ValidatedJson<requests::CreateMember>,
) -> ApiResult<(StatusCode, responses::Member)> {
    current_user.require(Permission::PartnerMembersWrite)?;
    let Valid(Json(input)) = input?;
    Ok((
        StatusCode::CREATED,
        service::create_member(&state, &current_user, input).await?,
    ))
}

// PUT /partners/{partner_id}/members/{user_id}
#[debug_handler]
pub async fn update_member(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::MemberId>,
    input: ValidatedJson<requests::UpdateMember>,
) -> ApiResult<responses::Member> {
    current_user.require(Permission::PartnerMembersWrite)?;
    let Valid(Path(id)) = id?;
    let Valid(Json(input)) = input?;
    service::update_member(&state, &current_user, id.user_id, input).await
}

// DELETE /partners/{partner_id}/members/{user_id}
#[debug_handler]
pub async fn disable_member(
    current_user: PartnerContext,
    State(state): State<ApiState>,
    id: ValidatedPath<requests::MemberId>,
) -> ApiResult<StatusCode> {
    current_user.require(Permission::PartnerMembersDisable)?;
    let Valid(Path(id)) = id?;
    service::disable_member(&state, &current_user, id.user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
