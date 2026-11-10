use super::{AppState, errors::APIError};
use crate::domain::user::{
    AuthenticatedResponse as DomainLoginResponse, LoginRequest as DomainLoginRequest,
    RegisterRequest as DomainRegisterRequest,
};
use axum::{
    extract::{Json, State},
    http::StatusCode,
    http::header::HeaderMap,
};
use serde::{Deserialize, Serialize};
use validator::{Validate, ValidationError};

/// Trims leading and trailing whitespaces in place.
fn trim(s: &mut String) {
    s.truncate(s.trim_end().len());
    let leading_whitespace = s.len() - s.trim_start().len();
    if leading_whitespace > 0 {
        s.drain(..leading_whitespace);
    }
}

/// JSON request for registration.
#[derive(Debug, Deserialize, Validate)]
pub struct RegisterRequest {
    #[validate(email(message = "Invalid email address."))]
    email: String,
    #[validate(length(
        min = 4,
        max = 128,
        message = "Username length must be between 4 and 128 characters."
    ))]
    username: String,

    #[validate(
        length(
            min = 8,
            max = 32,
            message = "Password length must be between 8 and 32 characters."
        ),
        custom(
            function = "Self::validate_password_complexity",
            message = "Password is not strong enough."
        )
    )]
    password: String,
}

impl RegisterRequest {
    fn sanitize(&mut self) {
        trim(&mut self.email);
        trim(&mut self.username);
    }

    fn validate_password_complexity(password: &str) -> Result<(), ValidationError> {
        let mut has_upper = false;
        let mut has_lower = false;
        let mut has_digit = false;
        let mut has_special = false;

        for c in password.chars() {
            if c.is_uppercase() {
                has_upper = true;
            }
            if c.is_lowercase() {
                has_lower = true;
            }
            if c.is_digit(10) {
                has_digit = true;
            }
            if c.is_ascii_punctuation() {
                has_special = true;
            }
        }

        if !has_upper || !has_lower || !has_digit || !has_special {
            return Err(ValidationError::new("password_complexity_error"));
        }

        Ok(())
    }
}

#[tracing::instrument(name = "register_handler", level = "error", skip(state, req), fields(user_id=%req.email
))]
pub async fn register(
    State(state): State<AppState>,
    Json(mut req): Json<RegisterRequest>,
) -> Result<StatusCode, APIError> {
    req.sanitize();
    req.validate()?;
    state
        .user_service
        .register(DomainRegisterRequest::new(
            req.username,
            req.email,
            req.password,
        ))
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    email: String,
    password: String,
}

#[derive(Debug, Serialize)]
pub struct AuthenticatedResponse {
    #[serde(rename = "accessToken")]
    access_token: String,
    #[serde(rename = "refreshToken")]
    refresh_token: String,
}

impl From<DomainLoginResponse> for AuthenticatedResponse {
    fn from(value: DomainLoginResponse) -> Self {
        Self {
            access_token: value.access_token,
            refresh_token: value.refresh_token,
        }
    }
}

#[tracing::instrument(name = "login_handler", level = "error", skip(state, req), fields(user_id=%req.email
))]
pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Result<(StatusCode, Json<AuthenticatedResponse>), APIError> {
    let response = state
        .user_service
        .login(DomainLoginRequest::new(req.email, req.password))
        .await?;

    Ok((StatusCode::OK, Json(response.into())))
}

#[tracing::instrument(
    name = "refresh_session_handler",
    level = "error",
    skip(state, header_map)
)]
pub async fn refresh_session(
    State(state): State<AppState>,
    header_map: HeaderMap,
) -> Result<(StatusCode, Json<AuthenticatedResponse>), APIError> {
    let token = header_map
        .get("authorization")
        .ok_or(APIError::MissingAuthorizationHeader)?
        .to_str()
        .map_err(|_| APIError::InvalidRefreshTokenFormat)?
        .strip_prefix("Bearer ")
        .ok_or(APIError::InvalidRefreshTokenFormat)?;

    let response = state.user_service.refresh_session(token).await?;
    Ok((StatusCode::OK, Json(response.into())))
}
