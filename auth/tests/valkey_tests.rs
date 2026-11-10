use auth::config::ValkeyConfig;
use auth::domain::{
    EvenNotifier, events::KeysRotatedEvent, repositories::TokenRepository, token::RefreshToken,
    user::Role,
};
use auth::even_notifiers::ValkeyEventNotifier;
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

#[tokio::test]
#[ignore]
async fn test_get() {
    let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
    let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();
    let token_repo = ValkeyTokenRepository::new(valkey_connection_manager);

    let token = RefreshToken::new(
        Uuid::new_v4(),
        Role::Admin,
        OffsetDateTime::now_utc() + time::Duration::hours(1),
    );
    token_repo.save(&token).await.unwrap();
    let fetched_token = token_repo.get(&token.key).await.unwrap().unwrap();
    assert_eq!(fetched_token, token);
}

#[tokio::test]
#[ignore]
async fn test_delete() {
    let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
    let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();
    let token_repo = ValkeyTokenRepository::new(valkey_connection_manager);

    let token = RefreshToken::new(
        Uuid::new_v4(),
        Role::Admin,
        OffsetDateTime::now_utc() + time::Duration::hours(1),
    );
    token_repo.save(&token).await.unwrap();
    token_repo.delete(&token.key).await.unwrap();
    assert!(token_repo.get(&token.key).await.unwrap().is_none());
}

#[tokio::test]
#[ignore]
async fn test_send_keys_rotated_event() {
    let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
    let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();
    let event_notifier = ValkeyEventNotifier::new(valkey_connection_manager);
    event_notifier
        .send_keys_rotated_event(KeysRotatedEvent::new(
            None,
            Uuid::now_v7(),
            "key".to_string(),
        ))
        .await
        .unwrap();
}
