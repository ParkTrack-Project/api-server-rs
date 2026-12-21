use axum::{
    Json,
    extract::{
        Path, Query,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
};
use axum_valid::{Valid, ValidRejection, ValidationRejection};
use validator::{ValidationError, ValidationErrors, ValidationErrorsKind};

use crate::error::ApiError;

// Capturing the rejection lets protected handlers require permission before returning it.
pub type ValidatedJson<T> = Result<Valid<Json<T>>, ValidRejection<JsonRejection>>;
pub type ValidatedPath<T> = Result<Valid<Path<T>>, ValidRejection<PathRejection>>;
pub type ValidatedQuery<T> = Result<Valid<Query<T>>, ValidRejection<QueryRejection>>;

impl<E: Into<ApiError>> From<ValidRejection<E>> for ApiError {
    fn from(error: ValidRejection<E>) -> Self {
        match error {
            ValidationRejection::Valid(errors) => errors.into(),
            ValidationRejection::Inner(rejection) => rejection.into(),
        }
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        match rejection.status() {
            StatusCode::UNSUPPORTED_MEDIA_TYPE => Self::UnsupportedMediaType,
            StatusCode::PAYLOAD_TOO_LARGE => Self::PayloadTooLarge,
            status if status.is_server_error() => anyhow::Error::from(rejection).into(),
            _ => Self::BadRequest(rejection.body_text()),
        }
    }
}

impl From<PathRejection> for ApiError {
    fn from(rejection: PathRejection) -> Self {
        if rejection.status().is_server_error() {
            return anyhow::Error::from(rejection).into();
        }
        Self::UnprocessableEntity(rejection.body_text())
    }
}

impl From<QueryRejection> for ApiError {
    fn from(rejection: QueryRejection) -> Self {
        Self::UnprocessableEntity(rejection.body_text())
    }
}

impl From<ValidationErrors> for ApiError {
    fn from(mut errors: ValidationErrors) -> Self {
        remove_rejected_values(&mut errors);
        Self::ValidationError(errors)
    }
}

fn remove_rejected_values(errors: &mut ValidationErrors) {
    for error in errors.errors_mut().values_mut() {
        match error {
            ValidationErrorsKind::Field(errors) => {
                for error in errors {
                    // Validator includes submitted values, which can contain passwords or tokens.
                    error.params.remove("value");
                }
            }
            ValidationErrorsKind::Struct(errors) => remove_rejected_values(errors),
            ValidationErrorsKind::List(errors) => {
                for errors in errors.values_mut() {
                    remove_rejected_values(errors);
                }
            }
        }
    }
}

pub fn validate_phone(phone: &str) -> Result<(), ValidationError> {
    phonenumber::parse(None, phone)
        .map_err(|_| ValidationError::new("invalid_phone"))?
        .is_valid()
        .then_some(())
        .ok_or_else(|| ValidationError::new("invalid_phone"))
}

pub fn validate_source(source: &str) -> Result<(), ValidationError> {
    if source.ends_with(".m3u8") {
        return Ok(());
    }

    if source.starts_with("rtsp://") {
        return Ok(());
    }

    Err(ValidationError::new("unsupported_format"))
}
