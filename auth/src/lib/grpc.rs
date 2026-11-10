mod v1 {
    tonic::include_proto!("v1");
}

use crate::domain::repositories::KeyRepository;
use crate::domain::{EvenNotifier, KeyGenerator, TokenCoder};
use crate::domain::{events::KeysRotatedEvent, keys::KeyPair};
use anyhow::Context;
use std::net::SocketAddr;
use std::sync::Arc;
use tonic::transport::Server as TonicServer;
use tonic::{Request, Response, Status};
use v1::{
    GetKeysResponse, Key,
    auth_service_server::{AuthService as TonicAuthService, AuthServiceServer},
};

pub struct Server {
    key_repository: Arc<dyn KeyRepository>,
    key_generator: Arc<dyn KeyGenerator>,
    token_coder: Arc<dyn TokenCoder>,
    event_notifier: Arc<dyn EvenNotifier>,
    auth_key: String,
    addr: SocketAddr,
}

impl Server {
    pub fn new(
        key_repository: Arc<dyn KeyRepository>,
        key_generator: Arc<dyn KeyGenerator>,
        token_coder: Arc<dyn TokenCoder>,
        event_notifier: Arc<dyn EvenNotifier>,
        auth_key: String,
        addr: SocketAddr,
    ) -> Self {
        Self {
            key_repository,
            key_generator,
            token_coder,
            event_notifier,
            auth_key,
            addr,
        }
    }

    pub async fn listen<S>(&self, shutdown_signal: S) -> Result<(), anyhow::Error>
    where
        S: Future<Output = ()> + Send + 'static,
    {
        TonicServer::builder()
            .add_service(AuthServiceServer::new(AuthService::new(
                self.key_repository.clone(),
                self.key_generator.clone(),
                self.token_coder.clone(),
                self.event_notifier.clone(),
                self.auth_key.clone(),
            )))
            .serve_with_shutdown(self.addr.clone(), shutdown_signal)
            .await
            .context("Error starting gRPC server")
    }
}

impl From<KeyPair> for Key {
    fn from(key: KeyPair) -> Self {
        Self {
            id: key.id.to_string(),
            pem: key.public_key,
        }
    }
}

/// Implementation of gRPC auth service.
struct AuthService {
    key_repository: Arc<dyn KeyRepository>,
    key_generator: Arc<dyn KeyGenerator>,
    token_coder: Arc<dyn TokenCoder>,
    event_notifier: Arc<dyn EvenNotifier>,
    auth_key: String,
}

impl AuthService {
    pub fn new(
        key_repository: Arc<dyn KeyRepository>,
        key_generator: Arc<dyn KeyGenerator>,
        token_coder: Arc<dyn TokenCoder>,
        event_notifier: Arc<dyn EvenNotifier>,
        auth_key: String,
    ) -> Self {
        Self {
            key_repository,
            key_generator,
            token_coder,
            event_notifier,
            auth_key,
        }
    }
}

#[tonic::async_trait]
impl TonicAuthService for AuthService {
    #[tracing::instrument(name = "auth_service.get_keys", level = "error", skip(self, _request))]
    async fn get_keys(&self, _request: Request<()>) -> Result<Response<GetKeysResponse>, Status> {
        let keys: Vec<Key> = self
            .key_repository
            .get()
            .await
            .map_err(|e| Status::internal(e.to_string()))?
            .into_iter()
            .map(Key::from)
            .collect();

        Ok(Response::new(GetKeysResponse { keys }))
    }

    #[tracing::instrument(
        name = "auth_service.rotate_keys",
        level = "error",
        skip(self, request)
    )]
    async fn rotate_keys(&self, request: Request<()>) -> Result<Response<()>, Status> {
        let auth_key = request
            .metadata()
            .get("x-api-key")
            .ok_or(Status::unauthenticated("Missing x-api-key."))?
            .to_str()
            .map_err(|_| Status::unauthenticated("Invalid x-api-key."))?;

        if auth_key != self.auth_key {
            return Err(Status::unauthenticated("Invalid x-api-key."));
        }

        let new_key = self
            .key_generator
            .generate()
            .map_err(|e| Status::internal(e.to_string()))?;

        let revoked_key = self
            .key_repository
            .save_and_revoke_oldest(&new_key)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        self.token_coder
            .store_keys(&new_key)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        self.event_notifier
            .send_keys_rotated_event(KeysRotatedEvent::new(
                revoked_key.map(|k| k.id),
                new_key.id,
                new_key.public_key,
            ))
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        Ok(Response::new(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ValkeyConfig;
    use crate::even_notifiers::ValkeyEventNotifier;
    use crate::grpc::v1::Event;
    use crate::keys_generators::RSAKeyGenerator;
    use crate::repositories::postgres::PostgresKeyRepository;
    use crate::repositories::valkey::connect;
    use crate::token_coders::JWTCoder;

    #[sqlx::test]
    #[ignore]
    async fn test_get_keys(pool: sqlx::PgPool) {
        let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
        let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();

        let repository = Arc::new(PostgresKeyRepository::new(pool.clone()));
        let generator = Arc::new(RSAKeyGenerator::new(2048));
        let pair = generator.generate().unwrap();
        let coder =
            Arc::new(JWTCoder::new(&[pair.clone()], "test-aud".into(), "test-iss".into()).unwrap());
        let event_notifier = Arc::new(ValkeyEventNotifier::new(valkey_connection_manager));

        repository.save_and_revoke_oldest(&pair).await.unwrap();

        let service = AuthService::new(
            repository,
            generator,
            coder,
            event_notifier,
            "test_ket".into(),
        );
        let response = service
            .get_keys(Request::new(()))
            .await
            .unwrap()
            .into_inner();

        assert_eq!(response.keys.len(), 1);
        assert_eq!(response.keys[0].id, pair.id.to_string());
    }

    #[sqlx::test]
    #[ignore]
    async fn test_rotate_keys(pool: sqlx::PgPool) {
        let valkey_url = std::env::var("VALKEY_URL").expect("Missing valkey url");
        let valkey_connection_manager = connect(&ValkeyConfig { url: valkey_url }).await.unwrap();

        let repository = Arc::new(PostgresKeyRepository::new(pool.clone()));
        let generator = Arc::new(RSAKeyGenerator::new(2048));
        let pair = generator.generate().unwrap();
        let coder =
            Arc::new(JWTCoder::new(&[pair.clone()], "test-aud".into(), "test-iss".into()).unwrap());
        let event_notifer = Arc::new(ValkeyEventNotifier::new(valkey_connection_manager));

        repository.save_and_revoke_oldest(&pair).await.unwrap();

        let service = AuthService::new(
            repository,
            generator,
            coder,
            event_notifer,
            "test_key".into(),
        );

        let mut request = Request::new(());
        request
            .metadata_mut()
            .insert("x-api-key", "test_key".parse().unwrap());

        service.rotate_keys(request).await.unwrap();
    }
}
