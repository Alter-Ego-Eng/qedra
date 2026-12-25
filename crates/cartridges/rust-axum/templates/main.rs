//! The `{{SERVICE}}` service, generated from the model {{MODEL}} version {{VERSION}}.

#![forbid(unsafe_code)]

mod api;
mod auth;
{{DATE}}mod db;
mod error;
mod limits;
mod model;
mod page;
{{SECRET}}mod store;
mod telemetry;

use std::error::Error;

/// A setting from the environment, or from the file that `NAME_FILE` names
/// (how secrets are mounted).
pub fn setting(name: &str) -> Result<String, String> {
    if let Ok(value) = std::env::var(name) {
        return Ok(value);
    }
    let file = std::env::var(format!("{name}_FILE"))
        .map_err(|_| format!("the setting {name} (or {name}_FILE) is missing"))?;
    std::fs::read_to_string(&file)
        .map(|value| value.trim_end().to_string())
        .map_err(|e| format!("cannot read {name}_FILE ({file}): {e}"))
}

fn main() -> Result<(), Box<dyn Error>> {
    // Telemetry starts before the async runtime and is flushed after it.
    let telemetry = telemetry::init()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(serve());
    if let Err(e) = &result {
        tracing::error!(error = %e, "the service stopped");
    }
    drop(runtime);
    telemetry.shutdown();
    result
}

async fn serve() -> Result<(), Box<dyn Error>> {
    let port: u16 = setting("PORT")?.parse()?;
    let pool = db::connect(&setting("DATABASE_URL")?)?;
    db::migrate(&pool).await?;
    let auth = auth::Auth::from_settings().await?;
    let app = api::router(api::App::new(pool, auth));
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!(port, "listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

/// Ctrl-C, or SIGTERM from the container runtime.
async fn shutdown() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                terminate.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
    tracing::info!("shutting down");
}
