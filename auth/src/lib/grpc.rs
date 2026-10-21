mod v1 {
    tonic::include_proto!("v1");
}

use crate::domain::keys::KeyPair;
use crate::domain::repositories::KeyRepository;
use crate::domain::{KeyGenerator, TokenCoder};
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
    auth_key: String,
    addr: SocketAddr,
}

impl Server {
    pub fn new(
        key_repository: Arc<dyn KeyRepository>,
        key_generator: Arc<dyn KeyGenerator>,
        token_coder: Arc<dyn TokenCoder>,
        auth_key: String,
        addr: SocketAddr,
    ) -> Self {
        Self {
            key_repository,
            key_generator,
            token_coder,
            auth_key,
            addr,
        }
    }

    pub async fn listen<S>(&self, shutdown_signal: S) -> Result<(), anyhow::Error>
    where
        S: Future<Output=()> + Send + 'static,
    {
        TonicServer::builder()
            .add_service(AuthServiceServer::new(AuthService::new(
                self.key_repository.clone(),
                self.key_generator.clone(),
                self.token_coder.clone(),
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
    auth_key: String,
}

impl AuthService {
    pub fn new(
        key_repository: Arc<dyn KeyRepository>,
        key_generator: Arc<dyn KeyGenerator>,
        token_coder: Arc<dyn TokenCoder>,
        auth_key: String,
    ) -> Self {
        Self {
            key_repository,
            key_generator,
            token_coder,
            auth_key,
        }
    }
}

#[tonic::async_trait]
impl TonicAuthService for AuthService {
    #[tracing::instrument(
        name = "tonic_auth_service.get_keys",
        level = "error",
        skip(self, _request)
    )]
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
        name = "tonic_auth_service.rotate_keys",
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

        let key = self
            .key_generator
            .generate()
            .map_err(|e| Status::internal(e.to_string()))?;

        self.key_repository
            .save_and_revoke_oldest(&key)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        self.token_coder
            .store_keys(key)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        Ok(Response::new(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys_generators;
    use crate::repositories::postgres::PostgresKeyRepository;
    use crate::token_coders;
    use uuid::Uuid;

    #[sqlx::test]
    #[ignore]
    async fn test_get_keys(pool: sqlx::PgPool) {
        let repository = PostgresKeyRepository::new(pool.clone());

        let generator = keys_generators::RSAKeyGenerator::new(2048);
        let pair = generator.generate().unwrap();
        let coder =
            token_coders::JWTCoder::new(&[pair], "test-aud".into(), "test-iss".into()).unwrap();
        let pair = KeyPair::new(Uuid::now_v7(), "Private key".into(), "Public ket".into());

        repository.save_and_revoke_oldest(&pair).await.unwrap();

        let service = AuthService::new(
            Arc::new(repository),
            Arc::new(generator),
            Arc::new(coder),
            "test_ket".to_string(),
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
        let repository = PostgresKeyRepository::new(pool.clone());

        let generator = keys_generators::RSAKeyGenerator::new(2048);
        let pair = generator.generate().unwrap();
        let coder =
            token_coders::JWTCoder::new(&[pair], "test-aud".into(), "test-iss".into()).unwrap();
        let pair = KeyPair::new(Uuid::now_v7(), "Private key".into(), "Public ket".into());

        repository.save_and_revoke_oldest(&pair).await.unwrap();

        let service = AuthService::new(
            Arc::new(repository),
            Arc::new(generator),
            Arc::new(coder),
            "test_key".to_string(),
        );

        let mut request = Request::new(());
        request
            .metadata_mut()
            .insert("x-api-key", "test_key".parse().unwrap());

        service.rotate_keys(request).await.unwrap();
    }
}
