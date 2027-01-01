//! The database: a connection pool, and the schema, created once.

use std::error::Error;
use std::time::Duration;

use deadpool_postgres::{Hook, HookError, Manager, ManagerConfig, Pool, RecyclingMethod};

/// The schema, as the `sql-postgres` cartridge writes it.
const SCHEMA: &str = include_str!("../schema.sql");
/// The version of the model the schema belongs to.
const MODEL_VERSION: i64 = {{VERSION}};

/// The longest a statement may take, waiting for a lock included.
const STATEMENT: &str = "SET statement_timeout = '25s'";

pub fn connect(url: &str) -> Result<Pool, Box<dyn Error>> {
    let {{MUTABLE}}config: tokio_postgres::Config = url.parse()?;
{{REQUIRED}}    let recycling = ManagerConfig {
        recycling_method: RecyclingMethod::Fast,
    };
    let manager = Manager::from_config(config, {{CONNECTOR}}, recycling);
    let limited = Hook::async_fn(|client, _| {
        Box::pin(async move {
            let set = client.batch_execute(STATEMENT).await;
            set.map_err(HookError::Backend)
        })
    });
    Ok(Pool::builder(manager)
        .max_size(16)
        .post_create(limited)
        .build()?)
}
{{TLS}}
/// Create the schema if the database is empty, waiting up to a minute for
/// the database to accept connections. Replicas starting together take
/// turns: the first creates the schema.
pub async fn migrate(pool: &Pool) -> Result<(), Box<dyn Error>> {
    let mut attempts = 0_u32;
    let mut client = loop {
        match pool.get().await {
            Ok(client) => break client,
            Err(e) if attempts < 60 => {
                attempts = attempts.saturating_add(1);
                tracing::warn!(error = %e, "waiting for the database");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            Err(e) => return Err(e.into()),
        }
    };
    let tx = client.transaction().await?;
    tx.execute("SELECT pg_advisory_xact_lock(7150211)", &[])
        .await?;
    tx.batch_execute("CREATE TABLE IF NOT EXISTS qed_schema (version bigint NOT NULL)")
        .await?;
    match tx.query_opt("SELECT version FROM qed_schema", &[]).await? {
        None => {
            tx.batch_execute(SCHEMA).await?;
            let insert = "INSERT INTO qed_schema (version) VALUES ($1)";
            tx.execute(insert, &[&MODEL_VERSION]).await?;
            tracing::info!(version = MODEL_VERSION, "schema created");
        }
        Some(row) => {
            let version: i64 = row.try_get(0)?;
            if version != MODEL_VERSION {
                let message = format!(
                    "the database holds version {version} of the model, not {MODEL_VERSION}: \
                     run the migration of `qed plan` first"
                );
                return Err(message.into());
            }
        }
    }
    tx.commit().await?;
    Ok(())
}
