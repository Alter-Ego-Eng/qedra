// Added to the generated `src/auth.rs` of a service with OpenID Connect by
// `scripts/check-generated-services.sh`: what its tokens must say. Signed
// with a shared secret here, which the service itself refuses (`ALGORITHMS`):
// the claims are what is checked.

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::{Value, json};

    fn accepted(claims: &Value) -> bool {
        let header = Header::new(Algorithm::HS256);
        let token = encode(&header, claims, &EncodingKey::from_secret(b"a test")).expect("signed");
        let validation = required(Algorithm::HS256, "https://issuer.test", "shop");
        decode::<Value>(&token, &DecodingKey::from_secret(b"a test"), &validation).is_ok()
    }

    fn claims() -> Value {
        json!({"iss": "https://issuer.test", "aud": "shop", "exp": 4_000_000_000_u64})
    }

    #[test]
    fn a_token_names_its_issuer_and_audience_and_ends() {
        assert!(accepted(&claims()));
        for name in ["iss", "aud", "exp"] {
            let mut without = claims();
            without.as_object_mut().expect("an object").remove(name);
            assert!(!accepted(&without), "accepted without `{name}`");
        }
    }

    #[test]
    fn a_token_of_another_or_of_another_time_is_refused() {
        for (name, value) in [
            ("iss", json!("https://other.test")),
            ("aud", json!("another service")),
            ("exp", json!(1_000_000_000)),
            ("nbf", json!(3_900_000_000_u64)),
        ] {
            let mut wrong = claims();
            wrong[name] = value;
            assert!(!accepted(&wrong), "accepted with a wrong `{name}`");
        }
    }
}
