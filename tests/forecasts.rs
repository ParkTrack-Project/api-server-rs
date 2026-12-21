mod support;

use api_server_rust::{
    create_routes,
    features::{cameras::models::Cameras, zones::models::ParkingZones},
    http::{permissions::GlobalRole, token::create_access_token},
    state::{ApiConfig, ApiState},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use jsonwebtoken::DecodingKey;
use sea_query::{Expr, PostgresQueryBuilder, Query};
use sea_query_sqlx::SqlxBinder;
use serde_json::{Value, json};
use sqlx::{ConnectOptions, PgPool};
use tower::ServiceExt;

const SECRET: &str = "forecasts-test-key";
const DETECTOR: &str = "test-car-detector-token";
const PREDICTION: &str = "test-ml-prediction-token";

async fn app(pool: PgPool) -> Router {
    let config = ApiConfig {
        car_detector_token: DETECTOR.into(),
        ml_prediction_token: PREDICTION.into(),
        database_url: pool.connect_options().to_url_lossy().to_string(),
        jwt_secret: SECRET.into(),
        jwt_expire_seconds: 3600,
        smtp_host: String::new(),
        smtp_port: 25,
        smtp_username: String::new(),
        smtp_password: String::new(),
        smtp_from_email: "sender@example.com".into(),
        smtp_from_name: "Auth".into(),
        smtp_use_tls: false,
        smtp_use_ssl: false,
        password_reset_return_token: false,
        password_reset_ttl_minutes: 15,
        password_reset_login_url: "https://example.com/login".into(),
    };
    let state = ApiState::new(config, DecodingKey::from_secret(SECRET.as_bytes()), pool).await;
    create_routes().with_state(state)
}

const START: &str = "2026-04-06T10:00:00Z";
const MIDDLE: &str = "2026-04-06T11:00:00Z";
const END: &str = "2026-04-06T12:00:00Z";

async fn request(
    app: &Router,
    method: &str,
    path: &str,
    payload: Value,
    bearer: Option<&str>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(format!("/api/v3/forecasts{path}"))
        .header("content-type", "application/json");
    if let Some(token) = bearer {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(payload.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn forecast(zone_id: i32, generated: &str, predicted: &str, occupied: i32) -> Value {
    json!({
        "zone_id": zone_id,
        "model_type": "ml_model",
        "model_version": "v1",
        "generated_at": generated,
        "predicted_for": predicted,
        "predicted_occupied": occupied,
        "probability_free_space": 0.8,
        "confidence": 0.76,
    })
}

async fn activate_cameras(pool: &PgPool) {
    use sea_query::ExprTrait;
    let (sql, values) = Query::update()
        .table(Cameras::Table)
        .value(Cameras::IsActive, true)
        .and_where(Expr::col(Cameras::CameraId).is_in([1, 7]))
        .build_sqlx(PostgresQueryBuilder);
    sqlx::query_with(sqlx::AssertSqlSafe(sql), values)
        .execute(pool)
        .await
        .unwrap();
}

fn admin() -> String {
    create_access_token(102, 3600, GlobalRole::Admin, SECRET)
}

async fn create(app: &Router, payload: Value, token: &str) -> String {
    let (status, created) = request(app, "POST", "/new", payload, Some(token)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    format!("/{}", created["forecast_id"])
}

const LATER: &str = "2026-04-06T13:00:00Z";
const LAST: &str = "2026-04-06T14:00:00Z";

#[sqlx::test(
    migrator = "crate::support::MIGRATOR",
    fixtures(path = "../fixtures", scripts("zones", "occupancy"))
)]
async fn list_preserves_revisions_and_includes_both_interval_endpoints(pool: PgPool) {
    //Arrange
    let app = app(pool).await;
    let admin = admin();
    create(&app, forecast(1, START, END, 3), PREDICTION).await;
    create(&app, forecast(1, START, LAST, 4), PREDICTION).await;
    create(&app, forecast(1, MIDDLE, END, 5), PREDICTION).await;
    create(&app, forecast(1, MIDDLE, LATER, 6), PREDICTION).await;
    create(&app, forecast(2, START, END, 2), PREDICTION).await;

    //Act
    let (points_status, points) = request(
        &app,
        "GET",
        &format!("?zone_id=1&camera_id=1&model_type=ml_model&from={END}&to={LAST}"),
        Value::Null,
        Some(&admin),
    )
    .await;
    let (series_status, series) = request(
        &app,
        "GET",
        "?zone_id=1&view=series&latest_model_only=true",
        Value::Null,
        Some(&admin),
    )
    .await;
    let (historical_status, historical) = request(
        &app,
        "GET",
        &format!("?zone_id=1&at={END}&generated_from={START}&generated_to={MIDDLE}"),
        Value::Null,
        Some(&admin),
    )
    .await;
    let (page_status, page) = request(
        &app,
        "GET",
        "?latest_model_only=true&top=1&offset=1",
        Value::Null,
        Some(&admin),
    )
    .await;
    let (partner_status, partner) =
        request(&app, "GET", "?partner_id=1", Value::Null, Some(&admin)).await;

    //Assert
    assert_eq!(points_status, StatusCode::OK, "{points}");
    assert_eq!(points.as_array().unwrap().len(), 4);
    assert_eq!(points[0]["predicted_for"], END);
    assert_eq!(points[0]["predicted_occupied"], 5);
    assert_eq!(points[1]["predicted_for"], END);
    assert_eq!(points[1]["predicted_occupied"], 3);
    assert_eq!(points[2]["predicted_for"], LATER);
    assert_eq!(points[3]["predicted_for"], LAST);
    assert_eq!(series_status, StatusCode::OK, "{series}");
    assert_eq!(series.as_array().unwrap().len(), 2);
    assert_eq!(
        series[0],
        json!({
            "predicted_for": END, "predicted_occupied": 5, "predicted_free_count": 5, "capacity": 10,
            "probability_free_space": 0.8, "confidence": 0.76, "confidence_level": "medium",
            "model_type": "ml_model", "generated_at": MIDDLE
        })
    );
    assert_eq!(series[1]["generated_at"], MIDDLE);
    assert_eq!(historical_status, StatusCode::OK, "{historical}");
    assert_eq!(historical.as_array().unwrap().len(), 1);
    assert_eq!(historical[0]["predicted_occupied"], 5);
    assert_eq!(page_status, StatusCode::OK, "{page}");
    assert_eq!(page.as_array().unwrap().len(), 1);
    assert_eq!(page[0]["zone_id"], 2);
    assert_eq!(partner_status, StatusCode::OK, "{partner}");
    assert_eq!(partner.as_array().unwrap().len(), 1);
    assert_eq!(partner[0]["zone_id"], 2);
}

#[sqlx::test(
    migrator = "crate::support::MIGRATOR",
    fixtures(path = "../fixtures", scripts("zones", "occupancy"))
)]
async fn map_selects_closest_target_and_breaks_ties_by_generation(pool: PgPool) {
    //Arrange
    activate_cameras(&pool).await;
    let app = app(pool).await;
    let admin = admin();
    create(&app, forecast(1, START, END, 3), PREDICTION).await;
    create(&app, forecast(1, MIDDLE, LATER, 6), PREDICTION).await;
    create(&app, forecast(2, START, END, 2), PREDICTION).await;

    //Act
    let (closest_status, closest) = request(
        &app,
        "GET",
        "?view=map&at=2026-04-06T12:30:00Z&bbox=29,59,31,61",
        Value::Null,
        Some(&admin),
    )
    .await;
    let (exact_status, exact) = request(
        &app,
        "GET",
        &format!("?view=map&at={END}"),
        Value::Null,
        Some(&admin),
    )
    .await;
    let (latest_status, latest) = request(
        &app,
        "GET",
        &format!("?view=map&at={END}&zone_id=1&latest_model_only=true"),
        Value::Null,
        Some(&admin),
    )
    .await;
    let (missing_at, _) = request(&app, "GET", "?view=map", Value::Null, Some(&admin)).await;
    let (invalid_bbox, _) =
        request(&app, "GET", "?bbox=31,61,29,59", Value::Null, Some(&admin)).await;

    //Assert
    assert_eq!(closest_status, StatusCode::OK, "{closest}");
    assert_eq!(closest.as_array().unwrap().len(), 1);
    assert_eq!(closest[0]["predicted_for"], LATER);
    assert_eq!(closest[0]["generated_at"], MIDDLE);
    assert_eq!(closest[0]["geometry"]["type"], "Polygon");
    assert_eq!(closest[0]["pay"], 20);
    assert_eq!(closest[0]["location_type"], "street");
    assert_eq!(closest[0]["zone_type"], "parallel");
    assert_eq!(closest[0]["is_accessible"], true);
    assert_eq!(closest[0]["is_active"], true);
    assert!(closest[0].get("forecast_id").is_none());
    assert_eq!(exact_status, StatusCode::OK, "{exact}");
    assert_eq!(exact.as_array().unwrap().len(), 2);
    assert_eq!(exact[0]["predicted_for"], END);
    assert_eq!(latest_status, StatusCode::OK, "{latest}");
    assert_eq!(latest[0]["predicted_for"], LATER);
    assert_eq!(missing_at, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid_bbox, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(
    migrator = "crate::support::MIGRATOR",
    fixtures(path = "../fixtures", scripts("zones", "occupancy"))
)]
async fn admin_crud_validates_invariants_and_preserves_immutable_fields(pool: PgPool) {
    //Arrange
    let app = app(pool).await;
    let admin = admin();
    let mut body = forecast(1, START, END, 11);
    body["capacity"] = json!(12);
    body["model_type"] = json!("manual");
    body["metadata"] = json!({"feature_set": "v1"});
    body["created_by_user_id"] = json!(101);
    let path = create(&app, body.clone(), &admin).await;
    let other = create(&app, forecast(1, START, LATER, 6), PREDICTION).await;

    //Act
    let (initial_status, initial) = request(&app, "GET", &path, Value::Null, Some(&admin)).await;
    let (conflict, _) = request(&app, "POST", "/new", body, Some(&admin)).await;
    let (time_conflict, _) = request(
        &app,
        "PUT",
        &other,
        json!({"predicted_for": END}),
        Some(&admin),
    )
    .await;
    let (invalid_time, _) = request(
        &app,
        "PUT",
        &path,
        json!({"generated_at": LAST}),
        Some(&admin),
    )
    .await;
    let (invalid_capacity, _) =
        request(&app, "PUT", &path, json!({"capacity": 10}), Some(&admin)).await;
    let (updated_status, updated) = request(
        &app,
        "PUT",
        &path,
        json!({
            "capacity": 8, "predicted_occupied": 4, "probability_free_space": 0.9,
            "model_version": "v2", "metadata": null, "zone_id": 2, "model_type": "other",
            "predicted_free_count": 99, "created_by_user_id": 101
        }),
        Some(&admin),
    )
    .await;
    let deleted = request(&app, "DELETE", &path, Value::Null, Some(&admin)).await;
    let (missing, _) = request(&app, "GET", &path, Value::Null, Some(&admin)).await;
    let (missing_update, _) =
        request(&app, "PUT", &path, json!({"capacity": 12}), Some(&admin)).await;
    let (missing_delete, _) = request(&app, "DELETE", &path, Value::Null, Some(&admin)).await;

    //Assert
    assert_eq!(initial_status, StatusCode::OK, "{initial}");
    assert_eq!(initial["capacity"], 12);
    assert_eq!(initial["predicted_free_count"], 1);
    assert_eq!(initial["created_by_user_id"], 102);
    assert_eq!(conflict, StatusCode::CONFLICT);
    assert_eq!(time_conflict, StatusCode::CONFLICT);
    assert_eq!(invalid_time, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid_capacity, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(updated_status, StatusCode::OK, "{updated}");
    assert_eq!(updated["zone_id"], 1);
    assert_eq!(updated["model_type"], "manual");
    assert_eq!(updated["model_version"], "v2");
    assert_eq!(updated["predicted_free_count"], 4);
    assert_eq!(updated["created_by_user_id"], 102);
    assert_eq!(updated["probability_free_space"], 0.9);
    assert!(updated["metadata"].is_null());
    assert_eq!(deleted, (StatusCode::NO_CONTENT, Value::Null));
    assert_eq!(missing, StatusCode::NOT_FOUND);
    assert_eq!(missing_update, StatusCode::NOT_FOUND);
    assert_eq!(missing_delete, StatusCode::NOT_FOUND);
}

#[sqlx::test(
    migrator = "crate::support::MIGRATOR",
    fixtures(path = "../fixtures", scripts("zones", "occupancy"))
)]
async fn read_and_write_access_remain_scoped(pool: PgPool) {
    //Arrange
    let app = app(pool).await;
    let user = create_access_token(101, 3600, GlobalRole::User, SECRET);
    let public = create(&app, forecast(1, START, END, 2), PREDICTION).await;
    let partner = create(&app, forecast(2, START, END, 2), PREDICTION).await;
    let manual = create(&app, forecast(1, START, LATER, 2), &admin()).await;

    //Act
    let (status, rows) = request(&app, "GET", "", Value::Null, Some(&user)).await;
    let cases = [
        ("GET", "", Value::Null, None, StatusCode::UNAUTHORIZED),
        (
            "GET",
            "",
            Value::Null,
            Some(PREDICTION),
            StatusCode::UNAUTHORIZED,
        ),
        (
            "GET",
            &public,
            Value::Null,
            Some(user.as_str()),
            StatusCode::OK,
        ),
        (
            "GET",
            &partner,
            Value::Null,
            Some(user.as_str()),
            StatusCode::NOT_FOUND,
        ),
        (
            "POST",
            "/new",
            forecast(1, START, LAST, 2),
            Some(DETECTOR),
            StatusCode::FORBIDDEN,
        ),
        (
            "POST",
            "/new",
            forecast(1, START, LAST, 2),
            Some(user.as_str()),
            StatusCode::FORBIDDEN,
        ),
        (
            "POST",
            "/new",
            forecast(1, START, LAST, 11),
            Some(PREDICTION),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "POST",
            "/new",
            forecast(1, LAST, START, 2),
            Some(PREDICTION),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "POST",
            "/new",
            forecast(999, START, LAST, 2),
            Some(PREDICTION),
            StatusCode::NOT_FOUND,
        ),
        (
            "PUT",
            &public,
            json!({"predicted_occupied": 4}),
            Some(PREDICTION),
            StatusCode::OK,
        ),
        (
            "PUT",
            &public,
            json!({"predicted_occupied": 4}),
            Some(user.as_str()),
            StatusCode::FORBIDDEN,
        ),
        (
            "PUT",
            &manual,
            json!({"predicted_occupied": 4}),
            Some(PREDICTION),
            StatusCode::NOT_FOUND,
        ),
        (
            "DELETE",
            &public,
            Value::Null,
            Some(PREDICTION),
            StatusCode::FORBIDDEN,
        ),
    ];
    let mut actual = Vec::new();
    for (method, path, payload, token, _) in &cases {
        actual.push(request(&app, method, path, payload.clone(), *token).await);
    }

    //Assert
    assert_eq!(status, StatusCode::OK, "{rows}");
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .all(|row| row["zone_id"] == 1)
    );
    assert_eq!(rows[0]["capacity"], 10);
    assert!(rows[0]["created_by_user_id"].is_null());
    for ((method, path, _, _, expected), (status, body)) in cases.into_iter().zip(actual) {
        assert_eq!(status, expected, "{method} {path}: {body}");
    }
}

#[sqlx::test(
    migrator = "crate::support::MIGRATOR",
    fixtures(path = "../fixtures", scripts("zones", "occupancy"))
)]
async fn anonymous_map_only_returns_public_zones_and_rejects_bad_tokens(pool: PgPool) {
    //Arrange
    activate_cameras(&pool).await;
    let app = app(pool).await;
    create(&app, forecast(1, START, END, 3), PREDICTION).await;
    create(&app, forecast(2, START, END, 2), PREDICTION).await;
    let map = format!("?view=map&at={END}&latest_model_only=true");

    //Act
    let (status, rows) = request(&app, "GET", &map, Value::Null, None).await;
    let partner = request(
        &app,
        "GET",
        &format!("{map}&partner_id=1"),
        Value::Null,
        None,
    )
    .await;
    let invalid = request(&app, "GET", &map, Value::Null, Some("invalid")).await;
    let missing_at = request(&app, "GET", "?view=map", Value::Null, None).await;
    let series = request(&app, "GET", "?view=series", Value::Null, None).await;

    //Assert
    assert_eq!(status, StatusCode::OK, "{rows}");
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["zone_id"], 1);
    assert!(rows[0].get("metadata").is_none());
    assert!(rows[0].get("created_by_user_id").is_none());
    assert_eq!(partner, (StatusCode::OK, json!([])));
    assert_eq!(invalid.0, StatusCode::UNAUTHORIZED);
    assert_eq!(missing_at.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(series.0, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(
    migrator = "crate::support::MIGRATOR",
    fixtures(path = "../fixtures", scripts("zones", "occupancy"))
)]
async fn map_requires_active_camera_and_zone_but_history_filters_only_zone_activity(pool: PgPool) {
    use sea_query::ExprTrait;
    //Arrange
    let app = app(pool.clone()).await;
    let admin = admin();
    create(&app, forecast(1, START, END, 3), PREDICTION).await;
    create(&app, forecast(2, START, END, 2), PREDICTION).await;
    let map = format!("?view=map&at={END}");
    let (sql, values) = Query::update()
        .table(ParkingZones::Table)
        .value(ParkingZones::IsActive, false)
        .and_where(Expr::col(ParkingZones::ParkingZoneId).eq(1))
        .build_sqlx(PostgresQueryBuilder);
    sqlx::query_with(sqlx::AssertSqlSafe(sql), values)
        .execute(&pool)
        .await
        .unwrap();

    //Act
    let disabled = request(&app, "GET", &map, Value::Null, Some(&admin)).await;
    activate_cameras(&pool).await;
    let (status, visible) = request(&app, "GET", &map, Value::Null, Some(&admin)).await;
    let hidden = request(
        &app,
        "GET",
        &format!("{map}&is_active=false"),
        Value::Null,
        Some(&admin),
    )
    .await;
    let (_, inactive) = request(
        &app,
        "GET",
        "?is_active=false&latest_model_only=true",
        Value::Null,
        Some(&admin),
    )
    .await;
    let (_, active) = request(
        &app,
        "GET",
        "?view=series&is_active=true",
        Value::Null,
        Some(&admin),
    )
    .await;

    //Assert
    assert_eq!(disabled, (StatusCode::OK, json!([])));
    assert_eq!(status, StatusCode::OK, "{visible}");
    assert_eq!(visible.as_array().unwrap().len(), 1);
    assert_eq!(visible[0]["zone_id"], 2);
    assert_eq!(hidden, (StatusCode::OK, json!([])));
    assert_eq!(inactive.as_array().unwrap().len(), 1);
    assert_eq!(inactive[0]["zone_id"], 1);
    assert_eq!(active.as_array().unwrap().len(), 1);
    assert_eq!(active[0]["predicted_occupied"], 2);
}

#[sqlx::test(
    migrator = "crate::support::MIGRATOR",
    fixtures(path = "../fixtures", scripts("zones", "occupancy"))
)]
async fn at_uses_nearest_per_zone_after_filtering_and_resolves_equal_generation_by_id(
    pool: PgPool,
) {
    //Arrange
    let app = app(pool).await;
    let admin = admin();
    create(&app, forecast(1, START, LAST, 3), PREDICTION).await;
    create(&app, forecast(1, START, END, 4), PREDICTION).await;
    // Exclude the exact match both when choosing a generation and within it.
    for generated in [START, MIDDLE] {
        let mut other = forecast(1, generated, LATER, 5);
        other["model_type"] = json!("other");
        create(&app, other, PREDICTION).await;
    }
    create(&app, forecast(2, MIDDLE, LAST, 2), PREDICTION).await;
    let filter = format!("?at={LATER}&model_type=ml_model&latest_model_only=true");

    //Act
    let (status, points) = request(&app, "GET", &filter, Value::Null, Some(&admin)).await;
    let (series_status, series) = request(
        &app,
        "GET",
        &format!("{filter}&view=series"),
        Value::Null,
        Some(&admin),
    )
    .await;
    let exact = format!("?from={END}&to={END}&generated_from={START}&generated_to={START}");
    let (exact_status, exact) = request(&app, "GET", &exact, Value::Null, Some(&admin)).await;
    let reversed = request(
        &app,
        "GET",
        &format!("?from={LAST}&to={END}"),
        Value::Null,
        Some(&admin),
    )
    .await;

    //Assert
    assert_eq!(status, StatusCode::OK, "{points}");
    assert_eq!(points.as_array().unwrap().len(), 2);
    assert_eq!(points[0]["zone_id"], 1);
    assert_eq!(points[0]["predicted_for"], END);
    assert_eq!(points[1]["zone_id"], 2);
    assert_eq!(points[1]["predicted_for"], LAST);
    assert_eq!(series_status, StatusCode::OK, "{series}");
    assert_eq!(series.as_array().unwrap().len(), 2);
    assert_eq!(series[0]["predicted_for"], END);
    assert_eq!(series[1]["predicted_for"], LAST);
    assert_eq!(exact_status, StatusCode::OK, "{exact}");
    assert_eq!(exact.as_array().unwrap().len(), 1);
    assert_eq!(exact[0]["predicted_occupied"], 4);
    assert_eq!(reversed.0, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(
    migrator = "crate::support::MIGRATOR",
    fixtures(path = "../fixtures", scripts("zones", "occupancy"))
)]
async fn confidence_level_is_derived_on_create_and_update(pool: PgPool) {
    //Arrange
    let app = app(pool).await;
    let admin = admin();
    let mut body = forecast(1, START, END, 2);
    body["confidence_level"] = json!("high");
    let path = create(&app, body, &admin).await;
    let cases = [
        (0.39, "very_low"),
        (0.4, "low"),
        (0.65, "medium"),
        (0.85, "high"),
    ];

    //Act
    let (_, initial) = request(&app, "GET", &path, Value::Null, Some(&admin)).await;
    let mut levels = Vec::new();
    for (confidence, _) in cases {
        let response = request(
            &app,
            "PUT",
            &path,
            json!({"confidence": confidence}),
            Some(&admin),
        )
        .await;
        levels.push(response);
    }
    let (_, unchanged) = request(
        &app,
        "PUT",
        &path,
        json!({"model_version":"v2"}),
        Some(&admin),
    )
    .await;

    //Assert
    assert_eq!(initial["confidence_level"], "medium");
    for ((confidence, level), (status, point)) in cases.into_iter().zip(levels) {
        assert_eq!(status, StatusCode::OK, "{point}");
        assert_eq!(point["confidence"], confidence);
        assert_eq!(point["confidence_level"], level);
    }
    assert_eq!(unchanged["confidence_level"], "high");
}
