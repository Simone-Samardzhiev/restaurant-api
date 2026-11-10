use auth::config::ValkeyConfig;
use auth::domain::services::DefaultUserService;
use auth::domain::{KeyGenerator, repositories::UserRepository};
use auth::hashers::ArgonPasswordHasher;
use auth::keys_generators::RSAKeyGenerator;
use auth::repositories::postgres::PostgresUserRepository;
use auth::repositories::valkey::{ValkeyTokenRepository, connect};
use auth::rest::Server;
use auth::token_coders::JWTCoder;
use axum::http::{Request, StatusCode};
use std::sync::Arc;
use tower::ServiceExt;
use tracing::field::debug;

#[sqlx::test]
#[ignore]
async fn test_register(pool: sqlx::PgPool) {
    let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
    let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();

    let user_repo = Arc::new(PostgresUserRepository::new(pool));
    let token_repo = Arc::new(ValkeyTokenRepository::new(valkey_connection_manager));
    let hasher = Arc::new(ArgonPasswordHasher::new(argon2::Argon2::default()));
    let pair = RSAKeyGenerator::new(2048).generate().unwrap();
    let coder = Arc::new(JWTCoder::new(&[pair], "test-aud".into(), "test-iss".into()).unwrap());
    let service = DefaultUserService::new(user_repo, token_repo, coder, hasher);
    let router = Server::new(Arc::new(service), "0.0.0.0:8000".into()).as_router();

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/register")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "email":"example@email.com",
                        "username":"Username123",
                        "password":"Password_123"}
                    )
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[sqlx::test]
#[ignore]
async fn test_register_conflict(pool: sqlx::PgPool) {
    let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
    let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();

    let user_repo = Arc::new(PostgresUserRepository::new(pool));
    let token_repo = Arc::new(ValkeyTokenRepository::new(valkey_connection_manager));
    let pair = RSAKeyGenerator::new(2048).generate().unwrap();
    let coder = Arc::new(JWTCoder::new(&[pair], "test-aud".into(), "test-iss".into()).unwrap());
    let hasher = Arc::new(ArgonPasswordHasher::new(argon2::Argon2::default()));

    user_repo
        .save(&auth::domain::user::User::create(
            "User1234".into(),
            "example@email.com".into(),
            "Password_123".into(),
            auth::domain::user::Role::Client,
        ))
        .await
        .unwrap();

    let service = DefaultUserService::new(user_repo, token_repo, coder, hasher);
    let router = Server::new(Arc::new(service), "0.0.0.0:8000".into()).as_router();
    let response = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/register")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "email":"example@email.com",
                        "username":"Username123",
                        "password":"Password_123"}
                    )
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
}

#[sqlx::test]
#[ignore]
async fn test_login(pool: sqlx::PgPool) {
    let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
    let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();

    let user_repo = Arc::new(PostgresUserRepository::new(pool));
    let token_repo = Arc::new(ValkeyTokenRepository::new(valkey_connection_manager));
    let hasher = Arc::new(ArgonPasswordHasher::new(argon2::Argon2::default()));
    let pair = RSAKeyGenerator::new(2048).generate().unwrap();
    let coder = Arc::new(JWTCoder::new(&[pair], "test-aud".into(), "test-iss".into()).unwrap());

    let service = DefaultUserService::new(user_repo, token_repo, coder, hasher);
    let server = Server::new(Arc::new(service), "0.0.0.0:8000".into());
    let response = server
        .as_router()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/register")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "email":"example@email.com",
                        "username":"Username123",
                        "password":"Password_123"
                    }
                    )
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = server
        .as_router()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "email":"example@email.com",
                        "password":"Password_123"
                    }
                    )
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK)
}

#[sqlx::test]
#[ignore]
async fn test_refresh_session(pool: sqlx::PgPool) {
    let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
    let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();

    let user_repo = Arc::new(PostgresUserRepository::new(pool));
    let token_repo = Arc::new(ValkeyTokenRepository::new(valkey_connection_manager));
    let hasher = Arc::new(ArgonPasswordHasher::new(argon2::Argon2::default()));
    let pair = RSAKeyGenerator::new(2048).generate().unwrap();
    let coder = Arc::new(JWTCoder::new(&[pair], "test-aud".into(), "test-iss".into()).unwrap());

    let service = DefaultUserService::new(user_repo, token_repo, coder, hasher);
    let router = Server::new(Arc::new(service), "0.0.0.0:8000".into()).as_router();
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/register")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "email":"example@email.com",
                        "username":"Username123",
                        "password":"Password_123"
                    }
                    )
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "email":"example@email.com",
                        "password":"Password_123"
                    }
                    )
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();

    let json_map: std::collections::HashMap<String, serde_json::Value> =
        serde_json::from_slice(&bytes).unwrap();

    let token = json_map
        .get("refreshToken")
        .and_then(serde_json::Value::as_str)
        .unwrap();

    debug(token);

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/refresh-session")
                .header("authorization", format!("Bearer {token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}
