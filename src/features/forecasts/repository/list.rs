use anyhow::Context;
use chrono::{DateTime, Utc};
use sea_query::{
    Alias, Expr, ExprTrait, JoinType, Order, PostgresQueryBuilder, Query, SelectStatement,
    UnionType,
};
use sea_query_sqlx::SqlxBinder;
use sqlx::PgExecutor;

use super::{ForecastAccess, forecast_condition};
use crate::{
    error::{ApiError, ApiResult},
    features::{
        cameras::models::Cameras as C,
        forecasts::{
            models::{FORECAST_COLUMNS, Forecasts as F},
            requests::{ForecastView, ListForecasts},
            responses,
        },
        zones::models::ParkingZones as Z,
    },
};

fn matching_zones(query: &ListForecasts, access: ForecastAccess) -> SelectStatement {
    let mut zones = Query::select();
    zones
        .from(Z::Table)
        .apply_if(query.zone_id, |q, id| {
            q.and_where(Expr::col((Z::Table, Z::ParkingZoneId)).eq(id));
        })
        .apply_if(query.bbox.as_ref(), |q, bbox| {
            q.and_where(
                Expr::col((Z::Table, Z::CentroidLongitude))
                    .between(bbox.min_longitude, bbox.max_longitude),
            )
            .and_where(
                Expr::col((Z::Table, Z::CentroidLatitude))
                    .between(bbox.min_latitude, bbox.max_latitude),
            );
        });
    if matches!(access, ForecastAccess::Public) {
        zones.and_where(Expr::col((Z::Table, Z::PartnerId)).is_null());
    }
    if query.view == ForecastView::Map {
        zones
            .inner_join(
                C::Table,
                Expr::col((C::Table, C::CameraId)).equals((Z::Table, Z::CameraId)),
            )
            .and_where(Expr::col((C::Table, C::IsActive)).eq(true))
            .and_where(Expr::col((Z::Table, Z::IsActive)).eq(true));
    } else {
        zones.apply_if(query.is_active, |q, active| {
            q.and_where(Expr::col((Z::Table, Z::IsActive)).eq(active));
        });
    }
    zones
}

// The generation lookup and the points it returns must use identical filters.
fn filter_forecasts(q: &mut SelectStatement, query: &ListForecasts, access: ForecastAccess) {
    q.cond_where(forecast_condition(access))
        .apply_if(query.camera_id, |q, id| {
            q.and_where(Expr::col((F::Table, F::CameraId)).eq(id));
        })
        .apply_if(query.partner_id, |q, id| {
            q.and_where(Expr::col((F::Table, F::PartnerId)).eq(id));
        })
        .apply_if(query.model_type.as_deref(), |q, model_type| {
            q.and_where(Expr::col((F::Table, F::ModelType)).eq(model_type));
        })
        .apply_if(query.generated_from, |q, from| {
            q.and_where(Expr::col((F::Table, F::GeneratedAt)).gte(from));
        })
        .apply_if(query.generated_to, |q, to| {
            q.and_where(Expr::col((F::Table, F::GeneratedAt)).lte(to));
        })
        .apply_if(query.from, |q, from| {
            q.and_where(Expr::col((F::Table, F::PredictedFor)).gte(from));
        })
        .apply_if(query.to, |q, to| {
            q.and_where(Expr::col((F::Table, F::PredictedFor)).lte(to));
        });
}

fn zone_match() -> Expr {
    Expr::col((F::Table, F::ZoneId)).equals((Z::Table, Z::ParkingZoneId))
}

fn latest_generation(query: &ListForecasts, access: ForecastAccess) -> SelectStatement {
    Query::select()
        .column(F::GeneratedAt)
        .from(F::Table)
        .and_where(zone_match())
        .apply(|q| filter_forecasts(q, query, access))
        .order_by(F::GeneratedAt, Order::Desc)
        .limit(1)
        .take()
}

fn nearest_forecast(mut candidates: SelectStatement, at: DateTime<Utc>) -> SelectStatement {
    // Break ties consistently within each direction and between the two neighbors.
    let newest = |q: &mut SelectStatement| {
        q.order_by(F::GeneratedAt, Order::Desc)
            .order_by(F::ForecastId, Order::Desc)
            .limit(1);
    };
    candidates.columns([F::ForecastId, F::PredictedFor, F::GeneratedAt]);
    let predicted = Expr::col(F::PredictedFor);
    let after = candidates
        .clone()
        .and_where(predicted.clone().gte(at))
        .order_by(F::PredictedFor, Order::Asc)
        .apply(newest)
        .take();
    let before = candidates
        .and_where(predicted.clone().lt(at))
        .order_by(F::PredictedFor, Order::Desc)
        .apply(newest)
        .take();
    let neighbors = Query::select()
        .columns([F::ForecastId, F::PredictedFor, F::GeneratedAt])
        .from_subquery(after, "upcoming")
        .union(UnionType::All, before)
        .take();
    let distance = Expr::case(predicted.clone().gte(at), predicted.clone().sub(at))
        .finally(Expr::val(at).sub(predicted));

    Query::select()
        .column(F::ForecastId)
        .from_subquery(neighbors, "neighbors")
        .order_by_expr(distance.into(), Order::Asc)
        .apply(newest)
        .take()
}

fn select_forecasts(query: &ListForecasts, access: ForecastAccess) -> SelectStatement {
    // Unrestricted history without zone filters needs only the forecasts table.
    if matches!(access, ForecastAccess::All)
        && query.at.is_none()
        && !query.latest_model_only
        && query.bbox.is_none()
        && query.is_active.is_none()
    {
        return Query::select()
            .from(F::Table)
            .apply_if(query.zone_id, |q, id| {
                q.and_where(Expr::col(F::ZoneId).eq(id));
            })
            .apply(|q| filter_forecasts(q, query, access))
            .take();
    }

    let mut output = matching_zones(query, access);
    if query.latest_model_only {
        output.join_lateral(
            JoinType::InnerJoin,
            latest_generation(query, access),
            "latest",
            Expr::val(true),
        );
    }
    let filters = |q: &mut SelectStatement| {
        filter_forecasts(q, query, access);
        if query.latest_model_only {
            q.and_where(Expr::col((F::Table, F::GeneratedAt)).equals(("latest", F::GeneratedAt)));
        }
    };
    if let Some(at) = query.at {
        let candidates = Query::select()
            .from(F::Table)
            .and_where(zone_match())
            .apply(filters)
            .take();
        output
            .join_lateral(
                JoinType::InnerJoin,
                nearest_forecast(candidates, at),
                "nearest",
                Expr::val(true),
            )
            .inner_join(
                F::Table,
                Expr::col((F::Table, F::ForecastId)).equals(("nearest", F::ForecastId)),
            );
    } else {
        output.inner_join(F::Table, zone_match()).apply(filters);
    }
    output
}

pub async fn list_forecasts(
    pool: impl PgExecutor<'_>,
    query: ListForecasts,
    access: ForecastAccess,
) -> ApiResult<responses::ListForecasts> {
    let mut output = select_forecasts(&query, access);
    output
        .order_by((F::Table, F::PredictedFor), Order::Asc)
        .order_by((F::Table, F::ZoneId), Order::Asc)
        .order_by((F::Table, F::GeneratedAt), Order::Desc)
        .limit(query.top)
        .offset(query.offset);
    match query.view {
        ForecastView::Points => {
            output.columns(FORECAST_COLUMNS.map(|column| (F::Table, column)));
        }
        ForecastView::Series => {
            output.columns(
                [
                    F::PredictedFor,
                    F::PredictedOccupied,
                    F::PredictedFreeCount,
                    F::Capacity,
                    F::ProbabilityFreeSpace,
                    F::Confidence,
                    F::ConfidenceLevel,
                    F::ModelType,
                    F::GeneratedAt,
                ]
                .map(|column| (F::Table, column)),
            );
        }
        ForecastView::Map => {
            output
                .columns(
                    [
                        F::ZoneId,
                        F::CameraId,
                        F::Capacity,
                        F::PredictedOccupied,
                        F::PredictedFreeCount,
                        F::ProbabilityFreeSpace,
                        F::Confidence,
                        F::ConfidenceLevel,
                        F::PredictedFor,
                        F::GeneratedAt,
                    ]
                    .map(|column| (F::Table, column)),
                )
                .columns(
                    [Z::Geometry, Z::Pay, Z::IsAccessible, Z::IsActive]
                        .map(|column| (Z::Table, column)),
                )
                .expr_as(
                    Expr::col((Z::Table, Z::ZoneType)).cast_as(Alias::new("text")),
                    Z::ZoneType,
                )
                .expr_as(
                    Expr::col((Z::Table, Z::LocationType)).cast_as(Alias::new("text")),
                    Z::LocationType,
                );
        }
    }
    let (sql, values) = output.build_sqlx(PostgresQueryBuilder);
    let sql = sqlx::AssertSqlSafe(sql);
    match query.view {
        ForecastView::Points => sqlx::query_as_with(sql, values)
            .fetch_all(pool)
            .await
            .map(responses::ListForecasts::Points),
        ForecastView::Series => sqlx::query_as_with(sql, values)
            .fetch_all(pool)
            .await
            .map(responses::ListForecasts::Series),
        ForecastView::Map => sqlx::query_as_with(sql, values)
            .fetch_all(pool)
            .await
            .map(responses::ListForecasts::Map),
    }
    .context("listing forecasts")
    .map_err(ApiError::from)
}
