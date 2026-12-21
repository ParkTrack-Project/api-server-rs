use axum::{
    Router,
    routing::{get, post},
};

use crate::state::ApiState;

pub mod handlers;
pub mod models;
pub mod repository;
pub mod requests;
pub mod responses;
pub mod service;

pub fn forecast_routes() -> Router<ApiState> {
    Router::new()
        .route("/", get(handlers::list_forecasts))
        .route("/new", post(handlers::create_forecast))
        .route(
            "/{forecast_id}",
            get(handlers::get_forecast)
                .put(handlers::update_forecast)
                .delete(handlers::delete_forecast),
        )
}
