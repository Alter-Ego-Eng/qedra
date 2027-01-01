# Generated services

`qed gen` turns a model into a running system. The model gate checks the
model first, lowering turns it into a [platform model](lowering.md), and the
platform gate checks that. Then the profile's **cartridges** write the
artifacts:

```sh
qed gen local --model shop.tuml   # into generated/local/shop/
qed gen cloud --model shop.tuml   # into generated/cloud/shop/
```

| Cartridge | Output | Profiles |
| --- | --- | --- |
| `sql-postgres` | `schema.sql`: tables, keys, allowed values, comments from descriptions | `local`, `cloud` |
| `rust-axum` | A Rust service (axum, PostgreSQL, OpenTelemetry), its `Dockerfile` and its schema | `local`, `cloud` |
| `deploy-compose` | `compose.yaml` for one machine, the collector's configuration, `secrets.sh` | `local` |
| `deploy-k8s` | `kubernetes.yaml`: Deployment, Service, autoscaler, disruption budget, network policy, Ingress | `cloud` |

Cartridges decide nothing. Every decision is already in the platform model
(the routes, tables, secrets, replicas and images), so two cartridges
cannot disagree. The output is deterministic: CI regenerates the committed
shop with `qed gen ... --check` and fails if one byte differs. Never edit
`generated/`: change the model or the profile, and generate again.

## Run it on your machine

You need Docker with the compose plugin.

```sh
qed gen local --model shop.tuml
cd generated/local/shop/deploy-compose
sh secrets.sh                  # once: creates the secrets on this machine
docker compose up --build
```

The service answers on `http://127.0.0.1:8080`. Every call except `/health`
needs the token in `secrets/api-token`:

```sh
TOKEN=$(cat secrets/api-token)
curl -H "Authorization: Bearer $TOKEN" http://127.0.0.1:8080/api/orders
```

## The API

Each class has these routes:
- `GET /api/<plural>` lists its objects, at most 100 at a time by id, as
  `{"items": […], "next": "…"}`; the next page is `GET /api/<plural>?after=…` with
  the `next` of the one before, `null` on the last. `POST` creates one.
- `GET`, `PATCH` and `DELETE /api/<plural>/{id}` read, change and delete one.
  There is no `DELETE` for objects with a life cycle: they reach a final state
  instead.
- Each event has `POST /api/<plural>/{id}/<event>`, with the event's
  parameters as JSON.
- Each query of the model ([queries](language.md#queries)) has a `GET`
  route, with its parameters in the query string: a finder at
  `/api/<plural>/queries/<query>` (`/api/orders/queries/large-orders?minimum=100`),
  answered by one SQL statement whose `WHERE` clause is the query's
  condition; a query of a list at `/api/<plural>/{id}/queries/<query>`,
  answered by the class's method over the list. A parameter outside its
  range is refused (`409`, as for an event), a missing one too (`400`). A
  finder's parameter that is an object (`wanted (Floor)`) is its id
  (`/api/loads/queries/floor-loads?wanted=6f1c…`), compared with the foreign
  key of the end (`("load"."floor_id" IS NOT NULL AND "load"."floor_id" =
  $1)`, served by the key's index); a load without a floor is equal to no
  floor and differs from every one, as in OCL.

Objects are JSON, with the column names of the platform model:

```json
{
  "id": "6f1c…",
  "total": "10.00",
  "item_count": 2,
  "paid_amount": "0",
  "currency": "EUR",
  "lifecycle": "Draft",
  "customer_id": "0b7e…"
}
```

Decimals are strings, so they stay exact. A `PATCH` changes only the fields it
names; `null` clears an optional field. The state never changes through
`PATCH`, only through events, and unknown fields are refused.

What the model says is enforced on every change, inside one transaction:

| The model | The service |
| --- | --- |
| `Rule "non negative total" …` | A change that breaks a rule is refused: `422`, with each broken rule's id and condition, the rules of other objects that read the changed one included, all at once |
| `… if the amount is equal to the total` | An event whose condition does not hold is refused: `409`, naming the transition |
| `on deliver, Paid becomes Delivered` | An event that cannot happen in the current state is refused: `409` |
| `then set the paid amount to the amount` | The effect runs, then the rules are checked on the result |
| `Association Places` | A reference to a missing object, or deleting an object still referred to: `409` |
| `Rule "different ends" …` reading two countries | The objects a rule reads are locked for the change; two of one class (`the origin`, `the destination`) are locked in the order of their ids. A change that still meets a concurrent one in the opposite order is undone by the database: `409` with `"error": "busy"`, and can be sent again |

```json
{
  "error": "rules",
  "message": "the change breaks rules of the model",
  "violations": [
    {
      "element": "Order.nonNegativeTotal",
      "message": "rule \"non negative total\": the total is at least 0"
    }
  ]
}
```

The domain logic is in `src/model.rs`: one type per class, with its rules and
one method per event. It is plain Rust with no database or HTTP code, so you
can read it next to the model.

## Settings and secrets

The service reads its settings from the environment. For a secret, it can
also read the file named by `NAME_FILE`, which is how Compose and Kubernetes
mount secrets.

| Setting | Purpose |
| --- | --- |
| `PORT` | The HTTP port |
| `DATABASE_URL` | The PostgreSQL connection string (a secret) |
| `API_TOKEN` | `local`: the bearer token (a secret, at least 16 characters) |
| `OIDC_ISSUER`, `OIDC_AUDIENCE` | `cloud`: tokens must be JWTs from this issuer, for this audience |
| `OTEL_EXPORTER_OTLP_ENDPOINT`, `OTEL_SERVICE_NAME` | Where traces and metrics go (OTLP over HTTP) |
| `RUST_LOG` | Log filter (default `info`) |

With `tls = true`, as in `cloud`, the database connection uses TLS, and is
refused without it, whatever the URL says or the server answers. With OIDC,
only asymmetric signatures are accepted, and a token must name the issuer and
the audience and say when it ends. The issuer's address must be `https`, and
its discovery document must give the issuer as `OIDC_ISSUER` does, to the
letter. Its keys are fetched again, at most once a minute, when a token names
an unknown key.

## Limits

What one request may take of a service (`src/limits.rs`):

- its body has at most 1 MiB (`413` beyond);
- it is answered within 30 seconds, the reading of its body included, or given
  up with `503` and nothing changed. A statement of the database stops after 25,
  waiting for a lock included, so none goes on for a request that is gone.

They do not limit how many requests a caller sends, nor the time a client takes
to send its headers: the proxy or the ingress in front of the service does.

A query that says `in pages of at most 50` gives `{"items": […], "next": "…"}`,
and goes on with `after`, the `next` of the page before: `GET
/api/patients/queries/frequent-patients?least=1&after=…` (in the body, when the
query is asked with personal data). The place holds what the last object is
ordered by and its id, so objects equal in order are neither skipped nor
repeated, and a page goes on even when that object is gone. Pages are ordered by
a value every object has, and not by personal data, which the place would hold.
Other queries give every answer.

## Personal data

Values the model marks as `personal data`
([language](language.md#personal-data-and-secrets)) do not reach the log: an
object that holds one prints it as `[redacted]`, a request cannot be printed at
all, and an error of the database is logged with its code and the names of
the table and constraint, never its detail, which may quote a row. Clients that
may read the object still get the value.

A query asked with personal data (`with wanted (email address)`) is a `POST`
with its parameters in the body, not a `GET`: the address of a request is kept
by servers, proxies and browsers.

## Secrets

A value marked `secret` is taken when an object is created or changed, and is in
no answer, not even as a hash. Each secret has a table of its own
(`patient_access_code_secret`), which only `src/secret.rs` reads: its Argon2id
hash, with a random salt, and the wrong guesses since the last right one.

One operation for each secret says whether a guess is right, and nothing else.
The guess is in the body, never in the address:

```text
POST /api/patients/{id}/access-code/check    {"guess": "…"}
200  {"matches": true}
```

After five wrong guesses at one object, every guess at it is refused (`429`),
the right one too, until fifteen minutes after the last wrong one. Guesses sent
together take turns, so none is free. Mind what follows:

- whoever may call the operation can also keep an owner waiting, by guessing
  wrong on purpose;
- the limit is per object: someone who tries one common secret on every object
  is not stopped by it. Ask for long secrets (`text of at least 12 …`), and limit
  requests in front of the service;
- a secret is a value the service checks, not a way to sign in: for the
  passwords of people, use an identity provider (OpenID Connect, above).

A secret written in a format, or inside an object contained once, is refused
yet.

## Library versions

`versions.lock` names the exact version of every library a generated service
may use. It is the same for all services, checked with each release of qed
against the known vulnerabilities (RustSec) and against every example model.
The container's build uses it. To build outside the container with the same
versions, copy it first; cargo leaves out what the service does not use:

```sh
cp versions.lock Cargo.lock && cargo build --release
```

A newer version comes with a newer qed: generate again.

## Observability

- **Logs.** One JSON object per line on standard output, with one line per
  request (method, route, status, duration).
- **Traces.** One span per operation, named `METHOD route`, as the platform
  model lists them.
- **Metrics.** `http.server.request.duration`.

Traces and metrics go to OTLP over HTTP. On `local`, the generated collector
prints them.

## Kubernetes

`generated/cloud/shop/deploy-k8s/kubernetes.yaml` begins with what the
operator must provide:
- the Secrets (key `value`);
- the ConfigMap for settings the profile leaves to the operator (the OIDC
  issuer and audience, the telemetry endpoint);
- the TLS certificate of the Ingress.

The pods run as non-root with a read-only file system and no capabilities. A
network policy allows only HTTP in, and only DNS, the database, OTLP and the
identity provider out.

## Limits today

- The schema is created when the database is empty. A service for a newer
  model version refuses to start on an older database. The statements that change it
  are in the [plan](plan.md#migration-of-the-database) of the change; you run them.
- Rules and conditions cannot use optional attributes yet. Generation refuses
  them and names the element.
- Lists of values need a maximum (`list of at most N`): they are stored as
  arrays, returned as JSON arrays, empty unless given, and checked (size,
  element ranges, text lengths) with the other rules.
- An object that belongs to one of two owners (`A Load belongs to a Floor
  or a Wall.`) has one optional key per owner (`floor_id`, `wall_id`):
  `violations()` refuses a create or an update that sets both or neither
  (422), and the table checks `num_nonnulls("floor_id", "wall_id") = 1`.
- An object contained once (`- settings: Settings`) is a `jsonb` column of
  its owner's row: a nested struct in Rust, and an object of one of several
  kinds an enum tagged with `kind` (`{"kind": "ListedElevation", …}`). Its
  shape is checked when a request is decoded; the ranges inside it, rules
  that read it and kind tests are not generated for services yet.
- `local` and `cloud` services are Rust. Python, TypeScript and Java
  cartridges are planned.
