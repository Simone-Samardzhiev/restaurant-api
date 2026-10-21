use crate::{
    config::DatabaseConfig,
    domain::{
        error::Error,
        keys::KeyPair,
        repositories::{KeyRepository, UserRepository},
        user::{Role, User},
    },
};
use anyhow::{Context, anyhow};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tracing::error;
use uuid::Uuid;

/// Connects to a postgres database returning a pool of connections.
pub async fn connect(c: &DatabaseConfig) -> Result<PgPool, anyhow::Error> {
    sqlx::postgres::PgPoolOptions::new()
        .max_connections(c.max_connections)
        .max_lifetime(Some(c.max_lifetime))
        .connect(&c.url)
        .await
        .context("Failed to connect to postgres")
}

/// Applies pending migrations to the database schema.
pub async fn apply_migrations(pool: PgPool) -> Result<(), anyhow::Error> {
    sqlx::migrate!()
        .run(&pool)
        .await
        .context("Failed to migrate the database")
}

/// Postgres implementation of [UserRepository].
pub struct PostgresUserRepository {
    pool: PgPool,
}

impl PostgresUserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl UserRepository for PostgresUserRepository {
    #[tracing::instrument(
        name = "postgres_user_repository.save",
        level = "error",
        skip(self, user),
        fields(user_id=%user.id)
    )]
    async fn save(&self, user: &User) -> Result<(), Error> {
        let result = sqlx::query(
            "INSERT INTO users (id, name, email, password, role, created_at, updated_at)
                    VALUES ($1, $2, $3, $4, $5::user_roles, $6, $7)",
        )
        .bind(&user.id)
        .bind(&user.name)
        .bind(&user.email)
        .bind(&user.password)
        .bind(user.role.as_ref())
        .bind(&user.created_at)
        .bind(&user.updated_at)
        .execute(&self.pool)
        .await;

        match result {
            Ok(_) => Ok(()),
            Err(sqlx::Error::Database(db_err)) => {
                if db_err.is_unique_violation() {
                    Err(Error::EmailAlreadyExists)
                } else {
                    let error = Error::from(anyhow!("Unexpected database error: {}", db_err));
                    error!("{}", error);
                    Err(error)
                }
            }

            Err(e) => {
                let error = Error::from(anyhow!("Error saving user: {}", e));
                error!("{}", error);
                Err(error)
            }
        }
    }

    #[tracing::instrument(
        name = "postgres_user_repository.save",
        level = "error",
        skip(self),
        err
    )]
    async fn get_by_email(&self, email: &str) -> Result<Option<User>, Error> {
        let result = sqlx::query(
            "SELECT id, name, email, password, role::TEXT, created_at, updated_at
            FROM users
            WHERE email = $1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await
        .context("Error fetching user")?;

        let row = match result {
            Some(row) => row,
            None => return Ok(None),
        };

        let id: Uuid = row.get(0);
        let name: String = row.get(1);
        let email: String = row.get(2);
        let password: String = row.get(3);
        let role: Role = row.get::<&str, _>(4).parse().context("")?;
        let created_at: OffsetDateTime = row.get(5);
        let updated_at: OffsetDateTime = row.get(6);

        Ok(Some(User::new(
            id, name, email, password, role, created_at, updated_at,
        )))
    }
}

/// Postgres implementation of [KeyRepository].
pub struct PostgresKeyRepository {
    pool: PgPool,
}

impl PostgresKeyRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl KeyRepository for PostgresKeyRepository {
    #[tracing::instrument(
        name = "postgres_key_repository.save",
        level = "error",
        skip(self, pair),
        fields(id=%pair.id)
        err
    )]
    async fn save_and_revoke_oldest(&self, pair: &KeyPair) -> Result<Option<KeyPair>, Error> {
        sqlx::query(
            "INSERT INTO keys (id, private_key, public_key, created_at)
            VALUES ($1, $2, $3, $4)",
        )
        .bind(pair.id)
        .bind(&pair.private_key)
        .bind(&pair.public_key)
        .bind(pair.created_at)
        .execute(&self.pool)
        .await
        .context("Error saving key pair")?;

        let deleted_key = sqlx::query(
            r#"DELETE FROM keys
            WHERE id NOT IN (
            SELECT id FROM keys
            ORDER BY created_at DESC LIMIT 10)
            RETURNING id, private_key, public_key, created_at
            "#,
        )
        .fetch_optional(&self.pool)
        .await
        .context("Error deleting oldest key")?
        .map(|row| KeyPair {
            id: row.get(0),
            private_key: row.get(1),
            public_key: row.get(2),
            created_at: row.get(3),
        });

        Ok(deleted_key)
    }

    #[tracing::instrument(name = "postgres_key_repository.get", level = "error", skip(self), err)]
    async fn get(&self) -> Result<Vec<KeyPair>, Error> {
        let rows = sqlx::query(
            "SELECT id, private_key, public_key, created_at
            FROM keys 
            ORDER BY created_at",
        )
        .fetch_all(&self.pool)
        .await
        .context("Error fetching keys")?;

        let mut pairs = Vec::new();
        for row in rows {
            let id: Uuid = row.get(0);
            let private_key: String = row.get(1);
            let public_key: String = row.get(2);
            let created_at: OffsetDateTime = row.get(3);
            pairs.push(KeyPair {
                id,
                private_key,
                public_key,
                created_at,
            });
        }

        Ok(pairs)
    }
}
