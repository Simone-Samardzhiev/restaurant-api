use auth::config::ValkeyConfig;
use auth::domain::{repositories::TokenRepository, token::RefreshToken, user::Role};
use auth::repositories::valkey::{ValkeyTokenRepository, connect};
use time::OffsetDateTime;
use uuid::Uuid;

#[tokio::test]
#[ignore]
async fn test_save() {
    let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
    let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();
    let token_repo = ValkeyTokenRepository::new(valkey_connection_manager);

    let token = RefreshToken::new(
        Uuid::new_v4(),
        Role::Admin,
        OffsetDateTime::now_utc() + time::Duration::hours(1),
    );
    token_repo.save(&token).await.unwrap();
}
