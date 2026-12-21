use sea_query::Iden;

use crate::types::ConfidenceLevel;

pub(super) fn confidence_level(confidence: f64) -> ConfidenceLevel {
    match confidence {
        0.85.. => ConfidenceLevel::High,
        0.65.. => ConfidenceLevel::Medium,
        0.40.. => ConfidenceLevel::Low,
        _ => ConfidenceLevel::VeryLow,
    }
}

#[derive(Iden)]
pub enum Forecasts {
    Table,
    ForecastId,
    ZoneId,
    CameraId,
    PartnerId,
    ModelType,
    ModelVersion,
    GeneratedAt,
    PredictedFor,
    Capacity,
    PredictedOccupied,
    PredictedFreeCount,
    ProbabilityFreeSpace,
    Confidence,
    ConfidenceLevel,
    Metadata,
    CreatedByUserId,
}

pub const FORECAST_COLUMNS: [Forecasts; 16] = [
    Forecasts::ForecastId,
    Forecasts::ZoneId,
    Forecasts::CameraId,
    Forecasts::PartnerId,
    Forecasts::ModelType,
    Forecasts::ModelVersion,
    Forecasts::GeneratedAt,
    Forecasts::PredictedFor,
    Forecasts::Capacity,
    Forecasts::PredictedOccupied,
    Forecasts::PredictedFreeCount,
    Forecasts::ProbabilityFreeSpace,
    Forecasts::Confidence,
    Forecasts::ConfidenceLevel,
    Forecasts::Metadata,
    Forecasts::CreatedByUserId,
];
