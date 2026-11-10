use crate::config::ValkeyConfig;
use crate::domain::{error::Error, repositories::TokenRepository, token::RefreshToken};
use anyhow::Context;
use redis::aio::ConnectionManager;
use redis::{AsyncCommands, Client};
use rmp_serde::to_vec;
use time::OffsetDateTime;

/// Connects to the Valkey server returning a [ConnectionManager].
pub async fn connect(c: &ValkeyConfig) -> Result<ConnectionManager, anyhow::Error> {
    let client = Client::open(c.url.as_str()).context("Error opening redis client")?;
    let manager = ConnectionManager::new(client)
        .await
        .context("Error creating connection manager")?;
    Ok(manager)
}

/// Valkey implementation of the [TokenRepository].
pub struct ValkeyTokenRepository {
    connection_manager: ConnectionManager,
}

impl ValkeyTokenRepository {
    pub fn new(connection_manager: ConnectionManager) -> Self {
        Self { connection_manager }
    }
}

#[async_trait::async_trait]
impl TokenRepository for ValkeyTokenRepository {
    #[tracing::instrument(
        name = "valkey_token_repository.save",
        level = "error",
        skip(self, token),
        err
    )]
    async fn save(&self, token: &RefreshToken) -> Result<(), Error> {
        let data = to_vec(token).context("Failed to encode refresh token as message pack")?;
        let _: () = self
            .connection_manager
            .clone()
            .set_ex(
                format!("auth:{}", token.key),
                data,
                (token.expires_at - OffsetDateTime::now_utc()).whole_seconds() as u64,
            )
            .await
            .context("Error saving refresh token")?;
        Ok(())
    }

    #[tracing::instrument(name = "valkey_token_repository.get", level = "error", skip(self), err)]
    async fn get(&self, key: &str) -> Result<Option<RefreshToken>, Error> {
        let data: Option<Vec<u8>> = self
            .connection_manager
            .clone()
            .get(format!("auth:{}", key))
            .await
            .context("Error fetching refresh token")?;

        Ok(data
            .map(|vec| rmp_serde::from_slice(&vec).context("Error decoding refresh token"))
            .transpose()?)
    }

    #[tracing::instrument(name = "valkey_token_repository.delete", level = "error", skip(self), err)]
    async fn delete(&self, key: &str) -> Result<(), Error> {
        let _: () = self
            .connection_manager
            .clone()
            .del(format!("auth:{}", key))
            .await
            .context("Error deleting refresh token")?;

        Ok(())
    }
}
