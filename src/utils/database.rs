use anyhow::Context;
use sea_query::{Expr, PostgresQueryBuilder, Query, SelectStatement};
use sea_query_sqlx::SqlxBinder;
use sqlx::PgExecutor;

use crate::error::ApiResult;

pub(crate) async fn exists(pool: impl PgExecutor<'_>, query: SelectStatement) -> ApiResult<bool> {
    let (sql, values) = Query::select()
        .expr(Expr::exists(query))
        .build_sqlx(PostgresQueryBuilder);
    Ok(sqlx::query_scalar_with(sqlx::AssertSqlSafe(sql), values)
        .fetch_one(pool)
        .await
        .context("checking row existence")?)
}
