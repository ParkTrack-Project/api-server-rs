use api_server_rust::{create_routes, http::middleware::apply_middleware, state::ApiState};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=debug,sqlx=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let state = ApiState::default().await;
    let app = apply_middleware(create_routes().with_state(state));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8000").await?;
    tracing::info!(address = %listener.local_addr()?, "API server listening");
    axum::serve(listener, app).await
}
