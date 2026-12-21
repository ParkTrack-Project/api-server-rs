use anyhow::Context;
use sea_query::{Cond, Expr, ExprTrait, PostgresQueryBuilder, Query};
use sea_query_sqlx::SqlxBinder;
use sqlx::PgExecutor;

use crate::{
    error::{ApiError, ApiResult},
    features::zones::{
        models::ParkingZones as Z,
        repository::{self as zones, ZoneAccess},
    },
};

use super::{
    models::{FORECAST_COLUMNS, Forecasts as F, confidence_level},
    requests, responses,
};

mod list;
pub use list::list_forecasts;

pub async fn create_forecast(
    pool: impl PgExecutor<'_>,
    input: requests::CreateForecast,
    scope: ZoneAccess,
    created_by: Option<i32>,
) -> ApiResult<Option<i32>> {
    let capacity = input
        .capacity
        .map_or_else(|| Expr::col(Z::Capacity), Expr::val);
    let sample = zones::select_zone_for_observation(
        input.zone_id,
        if input.capacity.is_some() {
            0
        } else {
            input.predicted_occupied
        },
        scope,
    )
    .clear_selects()
    .columns([Z::ParkingZoneId, Z::CameraId, Z::PartnerId])
    .exprs([
        capacity,
        Expr::val(input.model_type),
        Expr::val(input.model_version),
        Expr::val(input.generated_at),
        Expr::val(input.predicted_for),
        Expr::val(input.predicted_occupied),
        Expr::val(input.probability_free_space),
        Expr::val(input.confidence),
        Expr::val(confidence_level(input.confidence).as_ref()),
        Expr::val(input.metadata),
        Expr::val(created_by),
    ])
    .take();

    let (sql, values) = Query::insert()
        .into_table(F::Table)
        .columns([
            F::ZoneId,
            F::CameraId,
            F::PartnerId,
            F::Capacity,
            F::ModelType,
            F::ModelVersion,
            F::GeneratedAt,
            F::PredictedFor,
            F::PredictedOccupied,
            F::ProbabilityFreeSpace,
            F::Confidence,
            F::ConfidenceLevel,
            F::Metadata,
            F::CreatedByUserId,
        ])
        .select_from(sample)
        .context("building forecast insert")?
        .returning_col(F::ForecastId)
        .build_sqlx(PostgresQueryBuilder);

    sqlx::query_scalar_with(sqlx::AssertSqlSafe(sql), values)
        .fetch_optional(pool)
        .await
        .map_err(write_error)
}

#[derive(Clone, Copy, Debug)]
pub enum ForecastAccess {
    All,
    Public,
    ServiceGenerated,
}

fn forecast_condition(access: ForecastAccess) -> Cond {
    let condition = Cond::all();
    match access {
        ForecastAccess::All => condition,
        ForecastAccess::Public => condition.add(Expr::col((F::Table, F::PartnerId)).is_null()),
        ForecastAccess::ServiceGenerated => {
            condition.add(Expr::col((F::Table, F::CreatedByUserId)).is_null())
        }
    }
}

fn condition(access: ForecastAccess) -> Cond {
    let condition = forecast_condition(access);
    if !matches!(access, ForecastAccess::Public) {
        return condition;
    }

    condition.add(
        Expr::col((F::Table, F::ZoneId)).in_subquery(
            Query::select()
                .column(Z::ParkingZoneId)
                .from(Z::Table)
                .and_where(Expr::col(Z::PartnerId).is_null())
                .take(),
        ),
    )
}

pub async fn get_forecast(
    pool: impl PgExecutor<'_>,
    id: i32,
    access: ForecastAccess,
) -> ApiResult<Option<responses::ForecastPoint>> {
    let (sql, values) = Query::select()
        .from(F::Table)
        .columns(FORECAST_COLUMNS)
        .cond_where(condition(access))
        .and_where(Expr::col(F::ForecastId).eq(id))
        .build_sqlx(PostgresQueryBuilder);
    sqlx::query_as_with(sqlx::AssertSqlSafe(sql), values)
        .fetch_optional(pool)
        .await
        .context("loading forecast")
        .map_err(ApiError::from)
}

pub(super) async fn forecast_exists(
    pool: impl PgExecutor<'_>,
    id: i32,
    access: ForecastAccess,
) -> ApiResult<bool> {
    let query = Query::select()
        .column(F::ForecastId)
        .from(F::Table)
        .cond_where(condition(access))
        .and_where(Expr::col(F::ForecastId).eq(id))
        .take();
    crate::utils::database::exists(pool, query).await
}

pub async fn update_forecast(
    pool: impl PgExecutor<'_>,
    id: i32,
    input: requests::UpdateForecast,
    access: ForecastAccess,
) -> ApiResult<Option<responses::ForecastPoint>> {
    let capacity = input
        .capacity
        .map_or_else(|| Expr::col(F::Capacity), Expr::val);
    let occupied = input
        .predicted_occupied
        .map_or_else(|| Expr::col(F::PredictedOccupied), Expr::val);
    let generated_at = input
        .generated_at
        .map_or_else(|| Expr::col(F::GeneratedAt), Expr::val);
    let predicted_for = input
        .predicted_for
        .map_or_else(|| Expr::col(F::PredictedFor), Expr::val);
    let (sql, values) = Query::update()
        .table(F::Table)
        .values(
            [
                input
                    .model_version
                    .map(|value| (F::ModelVersion, value.into())),
                input
                    .generated_at
                    .map(|value| (F::GeneratedAt, value.into())),
                input
                    .predicted_for
                    .map(|value| (F::PredictedFor, value.into())),
                input.capacity.map(|value| (F::Capacity, value.into())),
                input
                    .predicted_occupied
                    .map(|value| (F::PredictedOccupied, value.into())),
                input
                    .probability_free_space
                    .map(|value| (F::ProbabilityFreeSpace, value.into())),
                input.confidence.map(|value| (F::Confidence, value.into())),
                input
                    .confidence
                    .map(|value| (F::ConfidenceLevel, confidence_level(value).as_ref().into())),
                input.metadata.map(|value| (F::Metadata, value.into())),
            ]
            .into_iter()
            .flatten(),
        )
        .cond_where(condition(access))
        .and_where(Expr::col(F::ForecastId).eq(id))
        .and_where(occupied.lte(capacity))
        .and_where(predicted_for.gte(generated_at))
        .returning(Query::returning().columns(FORECAST_COLUMNS))
        .build_sqlx(PostgresQueryBuilder);

    sqlx::query_as_with(sqlx::AssertSqlSafe(sql), values)
        .fetch_optional(pool)
        .await
        .map_err(write_error)
}

pub async fn delete_forecast(
    pool: impl PgExecutor<'_>,
    id: i32,
    access: ForecastAccess,
) -> ApiResult<bool> {
    let (sql, values) = Query::delete()
        .from_table(F::Table)
        .cond_where(condition(access))
        .and_where(Expr::col(F::ForecastId).eq(id))
        .build_sqlx(PostgresQueryBuilder);
    let result = sqlx::query_with(sqlx::AssertSqlSafe(sql), values)
        .execute(pool)
        .await
        .context("deleting forecast")?;
    Ok(result.rows_affected() != 0)
}

fn write_error(error: sqlx::Error) -> ApiError {
    if let sqlx::Error::Database(cause) = &error
        && cause.is_unique_violation()
    {
        return ApiError::Conflict("forecast".into());
    }
    anyhow::Error::from(error)
        .context("writing forecast")
        .into()
}
