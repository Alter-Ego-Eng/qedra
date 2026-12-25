//! What the model marks as secret: taken in, hashed, and never given back.
//! Each secret has a table of its own, which nothing outside this file reads.

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{Error, PasswordHasher, PasswordVerifier};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tokio_postgres::GenericClient;
use uuid::Uuid;

use crate::error::ApiError;
use crate::model::Violation;

/// Hashing takes memory and time on purpose: a few at once, so that many
/// requests cannot take all of either.
static TURNS: Semaphore = Semaphore::const_new(4);

/// A secret, or a guess at one, as a client gives it. It has no printed form
/// and is no value of the database: a mistake does not compile.
#[derive(Clone, Deserialize)]
pub struct Secret(String);

impl Secret {
    /// Whether it has as many characters as the model asks.
    pub fn check(&self, fewest: usize, most: usize, violation: Violation) -> Result<(), ApiError> {
        let characters = self.0.chars().count();
        if (fewest..=most).contains(&characters) {
            Ok(())
        } else {
            Err(ApiError::Rules(vec![violation]))
        }
    }

    /// Its hash: Argon2id, with a salt of its own.
    pub async fn hash(self) -> Result<Hash, ApiError> {
        let hashed = work(move || Argon2::default().hash_password(self.0.as_bytes()));
        let hashed = hashed
            .await?
            .map_err(|_| fault("a secret was not hashed"))?;
        Ok(Hash(hashed.to_string()))
    }

    async fn is(self, hash: String) -> Result<bool, ApiError> {
        let verified = work(move || {
            let hash = PasswordHash::new(&hash).map_err(|_| Error::Internal)?;
            Argon2::default().verify_password(self.0.as_bytes(), &hash)
        });
        match verified.await? {
            Ok(()) => Ok(true),
            Err(Error::PasswordInvalid) => Ok(false),
            Err(_) => Err(fault("a stored hash was not read")),
        }
    }
}

/// What is stored of a secret.
pub struct Hash(String);

/// A guess, in the body of a request.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guess {
    pub guess: Secret,
}

/// The answer to a guess.
#[derive(Serialize)]
pub struct Checked {
    pub matches: bool,
}

fn fault(what: &str) -> ApiError {
    ApiError::Internal(what.to_string())
}

/// Work that takes a while, off the threads that serve requests.
async fn work<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiError> {
    let turn = TURNS.acquire().await;
    let _turn = turn.map_err(|_| fault("no turn to hash"))?;
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| fault("hashing stopped"))
}
