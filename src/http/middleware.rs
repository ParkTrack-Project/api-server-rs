use std::sync::LazyLock;

use axum::{
    Router,
    extract::{MatchedPath, Request},
    http::HeaderName,
};
use regex::{Regex, RegexBuilder};
use tower::ServiceBuilder;
use tower_http::{
    cors::{AllowHeaders, AllowMethods, AllowOrigin, CorsLayer},
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::{DefaultOnRequest, DefaultOnResponse, TraceLayer},
};
use tracing::{Level, info_span};

static CORS_ORIGINS: [&str; 7] = [
    "https://swagger.parktrack.app",
    "https://swagger.dev.parktrack.app",
    "https://labeler.parktrack.app",
    "https://admin.parktrack.app",
    "https://parktrack.app",
    "https://dev.parktrack.app",
    "https://admin.dev.parktrack.app",
];

static CORS_DEV_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new(r"^https?://(localhost|127\.0\.0\.1)(:\d+)?$")
        .build()
        .unwrap()
});

static REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

pub fn apply_middleware(router: Router) -> Router {
    router.layer(
        ServiceBuilder::new()
            // ID SETTER
            .layer(SetRequestIdLayer::new(
                REQUEST_ID_HEADER.clone(),
                MakeRequestUuid,
            ))
            // TRACING
            .layer(
                TraceLayer::new_for_http()
                    .make_span_with(|request: &Request| {
                        let request_id = request
                            .headers()
                            .get(&REQUEST_ID_HEADER)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("-");

                        let matched_path = request
                            .extensions()
                            .get::<MatchedPath>()
                            .map(MatchedPath::as_str);

                        info_span!(
                            "http_request",
                            method = %request.method(),
                            path = matched_path,
                            request_id = %request_id,
                        )
                    })
                    .on_request(DefaultOnRequest::new().level(Level::INFO))
                    .on_response(DefaultOnResponse::new().level(Level::INFO)),
            )
            // ID PROPAGATOR
            .layer(PropagateRequestIdLayer::new(REQUEST_ID_HEADER.clone()))
            // CORS
            .layer(
                CorsLayer::new()
                    .allow_origin(AllowOrigin::predicate(|origin, _| {
                        origin.to_str().is_ok_and(|value| {
                            CORS_ORIGINS.contains(&value) || CORS_DEV_REGEX.is_match(value)
                        })
                    }))
                    .allow_methods(AllowMethods::mirror_request())
                    .allow_headers(AllowHeaders::mirror_request())
                    .expose_headers([REQUEST_ID_HEADER.clone()])
                    .allow_credentials(true),
            ),
    )
}

#[cfg(test)]
mod tests {
    use axum::{
        Router,
        body::Body,
        http::{Request, header::*},
        routing::get,
    };
    use tower::ServiceExt;

    use super::apply_middleware;

    #[tokio::test]
    async fn cors_exposes_request_id_to_trusted_origins() {
        //Arrange
        let app = apply_middleware(Router::new().route("/probe", get(|| async {})));
        let origin = "https://admin.parktrack.app";
        for source in [origin, "https://example.org"] {
            let request = Request::builder()
                .uri("/probe")
                .header(ORIGIN, source)
                .body(Body::empty())
                .unwrap();

            //Act
            let response = app.clone().oneshot(request).await.unwrap();

            //Assert
            let headers = response.headers();
            assert!(response.status().is_success());
            assert!(headers.contains_key("x-request-id"));
            if source == origin {
                assert_eq!(headers[ACCESS_CONTROL_ALLOW_ORIGIN], origin);
                assert_eq!(headers[ACCESS_CONTROL_EXPOSE_HEADERS], "x-request-id");
            } else {
                assert!(!headers.contains_key(ACCESS_CONTROL_ALLOW_ORIGIN));
            }
        }
    }

    #[tokio::test]
    async fn cors_preflight_allows_only_trusted_origins() {
        //Arrange
        let app = apply_middleware(Router::new().route("/probe", get(|| async {})));
        for (origin, allowed) in [
            ("https://admin.parktrack.app", true),
            ("http://localhost:3000", true),
            ("https://admin.parktrack.app.example.org", false),
        ] {
            let request = Request::builder()
                .method("OPTIONS")
                .uri("/probe")
                .header(ORIGIN, origin)
                .header(ACCESS_CONTROL_REQUEST_METHOD, "GET")
                .header(ACCESS_CONTROL_REQUEST_HEADERS, "authorization")
                .body(Body::empty())
                .unwrap();

            //Act
            let response = app.clone().oneshot(request).await.unwrap();

            //Assert
            let headers = response.headers();
            assert!(response.status().is_success());
            assert!(headers.contains_key("x-request-id"));
            if allowed {
                assert_eq!(headers[ACCESS_CONTROL_ALLOW_ORIGIN], origin);
                assert_eq!(headers[ACCESS_CONTROL_ALLOW_CREDENTIALS], "true");
                assert_eq!(headers[ACCESS_CONTROL_ALLOW_METHODS], "GET");
                assert_eq!(headers[ACCESS_CONTROL_ALLOW_HEADERS], "authorization");
            } else {
                assert!(!headers.contains_key(ACCESS_CONTROL_ALLOW_ORIGIN));
            }
        }
    }
}
