use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use validator::{Validate, ValidationError};

use crate::types::{Bbox, MAX_OBSERVATION_OFFSET, default_observation_top};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForecastView {
    #[default]
    Points,
    Series,
    Map,
}

#[derive(Debug, Deserialize, Validate)]
#[validate(schema(function = "validate_filters"))]
pub struct ListForecasts {
    #[validate(range(min = 1))]
    pub zone_id: Option<i32>,
    #[validate(range(min = 1))]
    pub camera_id: Option<i32>,
    #[validate(range(min = 1))]
    pub partner_id: Option<i32>,
    #[validate(length(min = 1, max = 50))]
    pub model_type: Option<String>,
    pub generated_from: Option<DateTime<Utc>>,
    pub generated_to: Option<DateTime<Utc>>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub latest_model_only: bool,
    #[validate(nested)]
    pub bbox: Option<Bbox>,
    pub is_active: Option<bool>,
    #[serde(default)]
    pub view: ForecastView,
    #[serde(default = "default_observation_top")]
    #[validate(range(min = 1, max = 1000))]
    pub top: u64,
    #[serde(default)]
    #[validate(range(max = "MAX_OBSERVATION_OFFSET"))]
    pub offset: u64,
}

#[derive(Debug, Deserialize, Validate)]
pub struct ForecastId {
    #[validate(range(min = 1))]
    pub forecast_id: i32,
}

#[derive(Debug, Deserialize, Validate)]
pub struct CreateForecast {
    #[validate(range(min = 1))]
    pub zone_id: i32,
    #[validate(length(min = 1, max = 50))]
    pub model_type: String,
    #[validate(length(max = 100))]
    pub model_version: Option<String>,
    pub generated_at: DateTime<Utc>,
    pub predicted_for: DateTime<Utc>,
    #[validate(range(min = 0))]
    pub capacity: Option<i32>,
    #[validate(range(min = 0))]
    pub predicted_occupied: i32,
    #[validate(range(min = 0., max = 1.))]
    pub probability_free_space: f64,
    #[validate(range(min = 0., max = 1.))]
    pub confidence: f64,
    pub metadata: Option<Value>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct UpdateForecast {
    #[validate(length(max = 100))]
    pub model_version: Option<String>,
    pub generated_at: Option<DateTime<Utc>>,
    pub predicted_for: Option<DateTime<Utc>>,
    #[validate(range(min = 0))]
    pub capacity: Option<i32>,
    #[validate(range(min = 0))]
    pub predicted_occupied: Option<i32>,
    #[validate(range(min = 0., max = 1.))]
    pub probability_free_space: Option<f64>,
    #[validate(range(min = 0., max = 1.))]
    pub confidence: Option<f64>,
    #[serde(default, deserialize_with = "nullable_metadata")]
    pub metadata: Option<Option<Value>>,
}

impl UpdateForecast {
    pub fn is_empty(&self) -> bool {
        self.model_version.is_none()
            && self.generated_at.is_none()
            && self.predicted_for.is_none()
            && self.capacity.is_none()
            && self.predicted_occupied.is_none()
            && self.probability_free_space.is_none()
            && self.confidence.is_none()
            && self.metadata.is_none()
    }
}

fn nullable_metadata<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<Value>>, D::Error> {
    Option::<Value>::deserialize(deserializer).map(Some)
}

fn validate_filters(query: &ListForecasts) -> Result<(), ValidationError> {
    if query.view == ForecastView::Map && query.at.is_none() {
        return Err(ValidationError::new("at").with_message("at is required for view=map".into()));
    }
    if let Some(bbox) = &query.bbox
        && (bbox.min_longitude > bbox.max_longitude || bbox.min_latitude > bbox.max_latitude)
    {
        return Err(ValidationError::new("bbox").with_message("invalid bbox bounds".into()));
    }
    for (from, to, message) in [
        (query.from, query.to, "from must not exceed to"),
        (
            query.generated_from,
            query.generated_to,
            "generated_from must not exceed generated_to",
        ),
    ] {
        if let (Some(from), Some(to)) = (from, to)
            && from > to
        {
            return Err(ValidationError::new("interval").with_message(message.into()));
        }
    }
    Ok(())
}
