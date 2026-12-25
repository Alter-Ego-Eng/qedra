//! Authentication with OpenID Connect: bearer tokens are JWTs signed by the
//! issuer, for the audience of this service.

use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::Response;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::de::DeserializeOwned;
use tokio::sync::{Mutex, RwLock};

use crate::api::App;
use crate::error::ApiError;

/// Asymmetric signatures only: a token cannot be signed with a public key
/// used as a shared secret.
const ALGORITHMS: [Algorithm; 8] = [
    Algorithm::RS256,
    Algorithm::RS384,
    Algorithm::RS512,
    Algorithm::PS256,
    Algorithm::PS384,
    Algorithm::PS512,
    Algorithm::ES256,
    Algorithm::ES384,
];

/// How often unknown keys may trigger a new download of the issuer's keys.
const REFRESH: Duration = Duration::from_secs(60);

/// How long the issuer may take to answer.
const TIMEOUT: Duration = Duration::from_secs(10);

/// What a token must say: this issuer, this audience, and a time that has
/// not passed. The library checks a claim only when the token has it, so
/// each is required; a token without an audience was made for no one.
fn required(algorithm: Algorithm, issuer: &str, audience: &str) -> Validation {
    let mut validation = Validation::new(algorithm);
    validation.set_issuer(&[issuer]);
    validation.set_audience(&[audience]);
    validation.set_required_spec_claims(&["exp", "iss", "aud"]);
    validation.validate_nbf = true;
    validation
}

pub struct Auth {
    issuer: String,
    audience: String,
    jwks_uri: String,
    http: reqwest::Client,
    keys: RwLock<JwkSet>,
    refreshed: Mutex<Instant>,
}

#[derive(serde::Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
}

async fn fetch<T: DeserializeOwned>(http: &reqwest::Client, url: &str) -> Result<T, String> {
    let response = http
        .get(url)
        .send()
        .await
        .map_err(|e| format!("{url}: {e}"))?;
    let response = response
        .error_for_status()
        .map_err(|e| format!("{url}: {e}"))?;
    response.json().await.map_err(|e| format!("{url}: {e}"))
}

impl Auth {
    pub async fn from_settings() -> Result<Auth, String> {
        let issuer = crate::setting("OIDC_ISSUER")?;
        let audience = crate::setting("OIDC_AUDIENCE")?;
        // The keys decide who is let in: never read in clear.
        let http = reqwest::Client::builder()
            .https_only(true)
            .timeout(TIMEOUT)
            .build()
            .map_err(|e| e.to_string())?;
        let base = issuer.trim_end_matches('/');
        let discovery: Discovery =
            fetch(&http, &format!("{base}/.well-known/openid-configuration")).await?;
        if discovery.issuer != issuer {
            return Err(format!(
                "OIDC_ISSUER is {issuer}, but it calls itself {}",
                discovery.issuer
            ));
        }
        let keys = fetch(&http, &discovery.jwks_uri).await?;
        Ok(Auth {
            issuer,
            audience,
            jwks_uri: discovery.jwks_uri,
            http,
            keys: RwLock::new(keys),
            refreshed: Mutex::new(Instant::now()),
        })
    }

    async fn key(&self, kid: &str) -> Option<DecodingKey> {
        if let Some(jwk) = self.keys.read().await.find(kid) {
            return DecodingKey::from_jwk(jwk).ok();
        }
        // An unknown key: the issuer may have rotated its keys.
        let mut refreshed = self.refreshed.lock().await;
        if refreshed.elapsed() < REFRESH {
            return None;
        }
        *refreshed = Instant::now();
        let fresh: JwkSet = fetch(&self.http, &self.jwks_uri).await.ok()?;
        let key = fresh
            .find(kid)
            .and_then(|jwk| DecodingKey::from_jwk(jwk).ok());
        *self.keys.write().await = fresh;
        key
    }

    async fn accepts(&self, token: &str) -> bool {
        let Ok(header) = decode_header(token) else {
            return false;
        };
        if !ALGORITHMS.contains(&header.alg) {
            return false;
        }
        let Some(kid) = header.kid else {
            return false;
        };
        let Some(key) = self.key(&kid).await else {
            return false;
        };
        let validation = required(header.alg, &self.issuer, &self.audience);
        decode::<serde_json::Value>(token, &key, &validation).is_ok()
    }
}
