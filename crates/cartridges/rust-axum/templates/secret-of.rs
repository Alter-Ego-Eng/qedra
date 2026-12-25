
/// {{TITLE}}.
pub mod {{FN}} {
    use super::*;

    const PUT: &str = r#"INSERT INTO "{{TABLE}}" ("{{KEY}}", "hash") VALUES ($1, $2) ON CONFLICT ("{{KEY}}") DO UPDATE SET "hash" = $2, "misses" = 0, "missed" = NULL"#;
    const REMOVE: &str = r#"DELETE FROM "{{TABLE}}" WHERE "{{KEY}}" = $1"#;
    const GET: &str = r#"SELECT "hash", ("misses" >= {{GUESSES}} AND "missed" > now() - interval '{{MINUTES}} minutes') IS TRUE AS "locked" FROM "{{TABLE}}" WHERE "{{KEY}}" = $1 FOR UPDATE"#;
    const HIT: &str = r#"UPDATE "{{TABLE}}" SET "misses" = 0, "missed" = NULL WHERE "{{KEY}}" = $1"#;
    const MISS: &str = r#"UPDATE "{{TABLE}}" SET "misses" = CASE WHEN "missed" > now() - interval '{{MINUTES}} minutes' THEN "misses" + 1 ELSE 1 END, "missed" = now() WHERE "{{KEY}}" = $1"#;

    /// Refuse {{WORDS}} the model does not allow.
    pub fn fits(given: &Secret) -> Result<(), ApiError> {
        let violation = Violation {
            element: {{ELEMENT}},
            message: {{MESSAGE}},
        };
        given.check({{FEWEST}}, {{MOST}}, violation)
    }

    /// Store the hash of {{WORDS}}, or remove it.
    pub async fn put(
        db: &(impl GenericClient + Sync),
        id: Uuid,
        hash: Option<&Hash>,
    ) -> Result<(), ApiError> {
        match hash {
            Some(hash) => db.execute(PUT, &[&id, &hash.0]).await?,
            None => db.execute(REMOVE, &[&id]).await?,
        };
        Ok(())
    }

    /// Whether a guess is {{WORDS}}; `None` when it has
    /// none. After {{GUESSES}} wrong guesses, every guess is refused until
    /// {{MINUTES}} minutes after the last. Its row is locked until the transaction
    /// ends, so guesses at one object take turns: call in one, and commit it
    /// whatever the answer, or a wrong guess is not counted.
    pub async fn is(
        db: &(impl GenericClient + Sync),
        id: Uuid,
        guess: Secret,
    ) -> Result<Option<bool>, ApiError> {
        let Some(row) = db.query_opt(GET, &[&id]).await? else {
            return Ok(None);
        };
        if row.try_get("locked")? {
            return Err(ApiError::Guesses);
        }
        let matches = guess.is(row.try_get("hash")?).await?;
        if matches {
            db.execute(HIT, &[&id]).await?;
        } else {
            db.execute(MISS, &[&id]).await?;
        }
        Ok(Some(matches))
    }
}
