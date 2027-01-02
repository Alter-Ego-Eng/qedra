//! The `rust-axum` cartridge: a complete Rust service for a platform-specific
//! model. axum for HTTP, PostgreSQL through tokio-postgres, JSON logs, and
//! OpenTelemetry traces and metrics over OTLP.
//!
//! The domain module (types, rules, life cycles) comes from the domain model;
//! everything else (tables, routes, authentication, telemetry, settings) from
//! the platform model, where every platform decision was already made.

mod api;
mod domain;
mod formats;
mod layout;
mod nested;
mod query;
mod secrets;
mod store;

use qed_cartridge_api::rust_layout::{self, Doc};
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_model::ir::Sensitivity;
use qed_model::psm::{AuthKind, Exporter, Platform};

use domain::View;

pub struct RustAxum;

/// The Rust release that builds the service (also the Docker build image).
pub const RUST_IMAGE: &str = "rust:1.100-slim-trixie";
/// The image the service runs in: no shell, no package manager, not root.
pub const RUNTIME_IMAGE: &str = "gcr.io/distroless/cc-debian13:nonroot";

impl Cartridge for RustAxum {
    fn id(&self) -> &'static str {
        "rust-axum"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["local", "cloud"]
    }
    // Secrets are hashed (`src/secrets.rs`). Marked values print as `[redacted]`, requests cannot be printed, and an
    // error of the database is logged without its detail.
    fn protects(&self) -> &'static [Sensitivity] {
        &[Sensitivity::Personal, Sensitivity::Secret]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        qed_cartridge_api::procedure::refuse_made_texts(input.model)?;
        qed_cartridge_api::procedure::refuse_navigation(input.model)?;
        qed_cartridge_api::procedure::refuse_pairs(
            input.model,
            "ask a second query, or navigate from each answer",
        )?;
        qed_cartridge_api::procedure::refuse_rights(
            input.model,
            "the handlers authenticate the caller but do not read their memberships (docs/research/roles.md)",
        )?;
        // Timed transitions are lowered to a counter and a `time passes` event,
        // which a fixed-size target's application sends from its clock; a
        // service needs a scheduler instead (roadmap, time in state machines).
        if let Some(c) = input
            .model
            .classes
            .iter()
            .find(|c| c.attrs.iter().any(|a| a.name == qed_model::time::COUNTER))
        {
            return Err(domain::unsupported(
                &c.id,
                "timed transitions (\"after 30 seconds, …\") are generated for embedded, hardware and WebAssembly targets; services have no clock yet",
            ));
        }
        let platform = input.platform()?;
        let view = View::new(input.model, platform)?;
        let o = &platform.observability;
        let traces = o.traces == Exporter::Otlp;
        let metrics = o.metrics == Exporter::Otlp;
        let header = domain::header_for(&view);
        let fill = |template: &str| {
            template
                .replace("{{SERVICE}}", &platform.name)
                .replace("{{MODEL}}", &input.model.name)
                .replace("{{VERSION}}", &input.model.version.to_string())
        };
        out.emit(
            "Cargo.toml",
            cargo_toml(
                platform,
                input.model.version,
                traces,
                metrics,
                view.any_type(&qed_cartridge_api::rust::value_type(
                    qed_model::target::ValueKind::Decimals,
                )),
                !formats::used(input.model).is_empty(),
                domain::holds_times(&view),
            ),
        )?;
        out.emit("Dockerfile", dockerfile(platform))?;
        out.emit(".dockerignore", "target\n")?;
        // `Cargo.lock` is cargo's copy, without what this service does not use.
        out.emit(".gitignore", "/target\nCargo.lock\n")?;
        out.emit("versions.lock", include_str!("../templates/versions.lock"))?;
        out.emit(
            "schema.sql",
            qed_cartridge_sql_postgres::schema_of(platform, input.model)?,
        )?;
        let dates = domain::holds_dates(&view);
        let secret = secrets::secret_rs(&view, &header);
        out.emit(
            "src/main.rs",
            format!(
                "{header}{}",
                fill(include_str!("../templates/main.rs"))
                    .replace("{{DATE}}", if dates { "mod date;\n" } else { "" })
                    .replace(
                        "{{SECRET}}",
                        if secret.is_some() {
                            "mod secret;\n"
                        } else {
                            ""
                        }
                    )
            ),
        )?;
        out.emit(
            "src/limits.rs",
            format!("{header}{}", include_str!("../templates/limits.rs")),
        )?;
        out.emit(
            "src/page.rs",
            format!(
                "{header}{}{}",
                include_str!("../templates/page.rs"),
                if input.model.queries.iter().any(|q| q.page.is_some()) {
                    include_str!("../templates/place.rs")
                } else {
                    ""
                }
            ),
        )?;
        if let Some(secret) = &secret {
            out.emit("src/secret.rs", secret.clone())?;
        }
        if dates {
            out.emit(
                "src/date.rs",
                format!("{header}{}", include_str!("../templates/date.rs")),
            )?;
        }
        out.emit(
            "src/error.rs",
            format!("{header}{}", secrets::errors(secret.is_some())),
        )?;
        let (connector, tls, mutable, required) = if platform.security.tls {
            ("tls()?", DB_TLS, "mut ", DB_TLS_REQUIRED)
        } else {
            ("tokio_postgres::NoTls", "", "", "")
        };
        out.emit(
            "src/db.rs",
            format!(
                "{header}{}",
                fill(include_str!("../templates/db.rs"))
                    .replace("{{CONNECTOR}}", connector)
                    .replace("{{TLS}}", tls)
                    .replace("{{MUTABLE}}", mutable)
                    .replace("{{REQUIRED}}", required)
            ),
        )?;
        let auth = match platform.security.auth {
            AuthKind::StaticToken => include_str!("../templates/auth-static.rs"),
            AuthKind::Oidc => include_str!("../templates/auth-oidc.rs"),
        };
        out.emit(
            "src/auth.rs",
            format!(
                "{header}{auth}{}",
                include_str!("../templates/auth-middleware.rs")
            ),
        )?;
        out.emit(
            "src/telemetry.rs",
            format!("{header}{}", telemetry(&platform.name, traces, metrics)),
        )?;
        out.emit("src/model.rs", domain::model_rs(&view)?)?;
        out.emit("src/store.rs", store::store_rs(&view)?)?;
        out.emit("src/api.rs", api::api_rs(&view, metrics)?)?;
        Ok(())
    }
}

/// The library's default is to prefer TLS: a server, or someone between, that
/// answers without it would be given the connection in clear.
const DB_TLS_REQUIRED: &str = "    // Never in clear, whatever the URL says or the server answers.
    config.ssl_mode(tokio_postgres::config::SslMode::Require);
";

const DB_TLS: &str = r#"
/// TLS to the database, trusting the system's certificate authorities, with
/// post-quantum key exchange where the server supports it.
fn tls() -> Result<tokio_postgres_rustls::MakeRustlsConnect, Box<dyn Error>> {
    let mut roots = rustls::RootCertStore::empty();
    for certificate in rustls_native_certs::load_native_certs().certs {
        roots.add(certificate)?;
    }
    let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(tokio_postgres_rustls::MakeRustlsConnect::new(config))
}
"#;

fn cargo_toml(
    p: &Platform,
    version: i64,
    traces: bool,
    metrics: bool,
    decimal: bool,
    formats: bool,
    times: bool,
) -> String {
    let mut s = format!(
        "# @generated by qed cartridge `rust-axum`. Do not edit.\n\
         [package]\n\
         name = \"{}\"\n\
         version = \"{version}.0.0\"\n\
         edition = \"2024\"\n\
         publish = false\n\
         \n\
         # A project of its own, outside any enclosing workspace.\n\
         [workspace]\n\
         \n\
         [dependencies]\n",
        p.name
    );
    let mut deps: Vec<String> = [
        r#"axum = "0.8""#,
        r#"bytes = "1""#,
        r#"deadpool-postgres = "0.14""#,
        r#"serde = { version = "1", features = ["derive"] }"#,
        r#"serde_json = "1""#,
        r#"tokio = { version = "1", features = ["macros", "net", "rt-multi-thread", "signal", "sync", "time"] }"#,
        r#"tokio-postgres = { version = "0.7", features = ["with-uuid-1"] }"#,
        r#"tracing = "0.1""#,
        r#"tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }"#,
        r#"uuid = { version = "1", features = ["serde", "v4"] }"#,
    ]
    .map(String::from)
    .to_vec();
    if decimal {
        deps.push(r#"rust_decimal = { version = "1", features = ["db-tokio-postgres"] }"#.into());
    }
    if times {
        // Moments (`jiff::Timestamp`, ISO 8601 with a `Z` in JSON, `timestamptz`
        // in PostgreSQL) and dates (`src/date.rs`, `date`).
        deps.push(
            r#"jiff = { version = "1", default-features = false, features = ["serde", "std"] }"#
                .into(),
        );
        for d in &mut deps {
            if d.starts_with("tokio-postgres ") {
                *d = d.replace("\"with-uuid-1\"", "\"with-jiff-1\", \"with-uuid-1\"");
            }
        }
    }
    let json = p
        .database
        .tables
        .iter()
        .flat_map(|t| &t.columns)
        .any(|c| c.r#type == qed_model::psm::SqlType::Jsonb);
    if json {
        // Objects contained once: JSON documents (`jsonb`).
        for d in &mut deps {
            if d.starts_with("tokio-postgres ") {
                *d = d.replace("\"with-uuid-1\"", "\"with-serde_json-1\", \"with-uuid-1\"");
            }
        }
    }
    if !p.database.secrets.is_empty() {
        // Secrets, hashed (Argon2id).
        deps.push(r#"argon2 = "0.6""#.into());
    }
    if formats {
        // Text formats, matched in linear time (no back references).
        deps.push(r#"regex = "1""#.into());
    }
    if traces || metrics {
        deps.push(r#"opentelemetry = "0.30""#.into());
        deps.push(r#"opentelemetry_sdk = "0.30""#.into());
        let mut features = vec!["\"http-proto\"", "\"reqwest-blocking-client\""];
        if traces {
            features.push("\"trace\"");
        }
        if metrics {
            features.push("\"metrics\"");
        }
        deps.push(format!(
            "opentelemetry-otlp = {{ version = \"0.30\", default-features = false, features = [{}] }}",
            features.join(", ")
        ));
    }
    if traces {
        deps.push(r#"tracing-opentelemetry = "0.31""#.into());
    }
    if p.security.auth == AuthKind::Oidc {
        deps.push(r#"jsonwebtoken = "9""#.into());
        deps.push(r#"reqwest = { version = "0.12", default-features = false, features = ["json", "rustls-tls"] }"#.into());
    }
    if p.security.tls {
        deps.push(r#"rustls = "0.23""#.into());
        deps.push(r#"rustls-native-certs = "0.8""#.into());
        deps.push(r#"tokio-postgres-rustls = "0.13""#.into());
    }
    deps.sort_by_key(|d| d.split(' ').next().unwrap_or_default().to_string());
    for d in deps {
        s.push_str(&d);
        s.push('\n');
    }
    s.push_str(
        "\n[profile.release]\nlto = \"thin\"\n\
         # An integer without a range may overflow: the request fails and changes\n\
         # nothing, instead of storing a number that wrapped around.\n\
         overflow-checks = true\nstrip = true\n",
    );
    s
}

fn dockerfile(p: &Platform) -> String {
    let port = p
        .deployment
        .components
        .iter()
        .find(|c| c.name == p.name)
        .and_then(|c| c.port)
        .unwrap_or(8080);
    format!(
        "# @generated by qed cartridge `rust-axum`. Do not edit.\n\
         FROM {RUST_IMAGE} AS build\n\
         WORKDIR /src\n\
         COPY . .\n\
         # The versions qed was checked with, not the newest of the day.\n\
         RUN cp versions.lock Cargo.lock && cargo build --release\n\
         \n\
         FROM {RUNTIME_IMAGE}\n\
         COPY --from=build /src/target/release/{name} /usr/local/bin/{name}\n\
         USER nonroot\n\
         EXPOSE {port}\n\
         ENTRYPOINT [\"/usr/local/bin/{name}\"]\n",
        name = p.name
    )
}

fn telemetry(service: &str, traces: bool, metrics: bool) -> String {
    let mut s = String::from("//! Observability: JSON logs on standard output");
    match (traces, metrics) {
        (true, true) => s.push_str(", traces and metrics over OTLP\n//! (endpoint and protocol from the standard `OTEL_*` settings).\n"),
        (true, false) => s.push_str(", traces over OTLP (endpoint\n//! and protocol from the standard `OTEL_*` settings).\n"),
        (false, true) => s.push_str(", metrics over OTLP (endpoint\n//! and protocol from the standard `OTEL_*` settings).\n"),
        (false, false) => s.push_str(".\n"),
    }
    s.push('\n');
    if metrics {
        s.push_str("use std::sync::LazyLock;\n");
    }
    s.push_str("use std::time::Instant;\n\n");
    s.push_str("use axum::extract::{MatchedPath, Request};\nuse axum::middleware::Next;\nuse axum::response::Response;\n");
    if metrics {
        s.push_str("use opentelemetry::KeyValue;\nuse opentelemetry::metrics::Histogram;\n");
    }
    if traces {
        s.push_str("use opentelemetry::trace::TracerProvider as _;\n");
    }
    match (traces, metrics) {
        (true, true) => s.push_str("use opentelemetry_otlp::{MetricExporter, SpanExporter};\n"),
        (true, false) => s.push_str("use opentelemetry_otlp::SpanExporter;\n"),
        (false, true) => s.push_str("use opentelemetry_otlp::MetricExporter;\n"),
        (false, false) => {}
    }
    if traces || metrics {
        s.push_str("use opentelemetry_sdk::Resource;\n");
    }
    if metrics {
        s.push_str("use opentelemetry_sdk::metrics::SdkMeterProvider;\n");
    }
    if traces {
        s.push_str("use opentelemetry_sdk::trace::SdkTracerProvider;\n");
    }
    s.push_str("use tracing_subscriber::EnvFilter;\nuse tracing_subscriber::layer::SubscriberExt;\nuse tracing_subscriber::util::SubscriberInitExt;\n\n");
    s.push_str("pub struct Telemetry {\n");
    if traces {
        s.push_str("    traces: SdkTracerProvider,\n");
    }
    if metrics {
        s.push_str("    metrics: SdkMeterProvider,\n");
    }
    s.push_str("}\n\npub fn init() -> Result<Telemetry, Box<dyn std::error::Error>> {\n");
    if traces || metrics {
        let named = Doc::atom(format!("\"{service}\".to_string()"));
        let value = Doc::call("std::env::var", vec![Doc::atom("\"OTEL_SERVICE_NAME\"")])
            .method("unwrap_or_else", vec![Doc::closure("|_|", named)]);
        s.push_str(&rust_layout::statement(4, "let service =", &value, ";"));
        s.push_str(
            "    let resource = Resource::builder()\n        .with_service_name(service.clone())\n        .build();\n",
        );
    }
    if traces {
        s.push_str(&format!(
            "    let traces = SdkTracerProvider::builder()\n        .with_resource(resource{})\n        .with_batch_exporter(SpanExporter::builder().with_http().build()?)\n        .build();\n",
            if metrics { ".clone()" } else { "" }
        ));
    }
    if metrics {
        s.push_str("    let metrics = SdkMeterProvider::builder()\n        .with_resource(resource)\n        .with_periodic_exporter(MetricExporter::builder().with_http().build()?)\n        .build();\n    opentelemetry::global::set_meter_provider(metrics.clone());\n");
    }
    s.push_str("    let filter = EnvFilter::try_from_default_env()\n        .unwrap_or_else(|_| EnvFilter::new(\"info,tokio_postgres=warn\"));\n");
    s.push_str("    tracing_subscriber::registry()\n        .with(filter)\n        .with(tracing_subscriber::fmt::layer().json())\n");
    if traces {
        s.push_str(
            "        .with(tracing_opentelemetry::layer().with_tracer(traces.tracer(service)))\n",
        );
    }
    s.push_str("        .init();\n");
    let fields: Vec<&str> = [traces.then_some("traces"), metrics.then_some("metrics")]
        .into_iter()
        .flatten()
        .collect();
    if fields.is_empty() {
        s.push_str("    Ok(Telemetry {})\n}\n");
    } else {
        s.push_str(&format!(
            "    Ok(Telemetry {{ {} }})\n}}\n",
            fields.join(", ")
        ));
    }
    s.push_str(
        "\nimpl Telemetry {\n    /// Export what is still buffered.\n    pub fn shutdown(self) {\n",
    );
    if traces {
        s.push_str("        let _ = self.traces.shutdown();\n");
    }
    if metrics {
        s.push_str("        let _ = self.metrics.shutdown();\n");
    }
    s.push_str("    }\n}\n");
    if metrics {
        s.push_str(&format!(
            "\n/// Duration of HTTP requests, as in OpenTelemetry's HTTP conventions.\nstatic DURATION: LazyLock<Histogram<f64>> = LazyLock::new(|| {{\n    opentelemetry::global::meter(\"{service}\")\n        .f64_histogram(\"http.server.request.duration\")\n        .with_unit(\"s\")\n        .build()\n}});\n"
        ));
    }
    s.push_str(&format!(
        "\n/// Middleware: one log line per request{}.\n",
        if metrics {
            ", and its duration as a metric"
        } else {
            ""
        }
    ));
    s.push_str("pub async fn observe(request: Request, next: Next) -> Response {\n    let start = Instant::now();\n    let method = request.method().to_string();\n    let route = request\n        .extensions()\n        .get::<MatchedPath>()\n        .map(|path| path.as_str().to_string())\n        .unwrap_or_default();\n    let response = next.run(request).await;\n    let seconds = start.elapsed().as_secs_f64();\n    let status = response.status().as_u16();\n    tracing::info!(%method, %route, status, seconds, \"request\");\n");
    if metrics {
        s.push_str("    let attributes = [\n        KeyValue::new(\"http.request.method\", method),\n        KeyValue::new(\"http.route\", route),\n        KeyValue::new(\"http.response.status_code\", i64::from(status)),\n    ];\n    DURATION.record(seconds, &attributes);\n");
    }
    s.push_str("    response\n}\n");
    s
}
