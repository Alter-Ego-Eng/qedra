# Lowering to a platform

A domain model says *what* the system is: classes, rules and life cycles. It
says nothing about tables, URLs, tokens or containers. A **profile** chooses a
platform, such as `local` for a developer machine or `cloud` for Kubernetes.
**Lowering** then turns the domain model (the platform-independent model, or
PIM) into a **platform-specific model** (PSM) that holds every platform
decision. This is Model-Driven Architecture.

```sh
qed lower shop.tuml --profile local                    # the PSM, as canonical JSON
qed lower shop.tuml --profile cloud --format markdown  # the PSM, for review
```

The lowering is written in qed, in sentences
(`model/transformations/lowering.tuml`, see
[transformations](transformations.md#the-lowering)), and that is what `qed
lower`, `qed gen` and `qed check --profile` run. A second lowering written in
Rust (`qed_mda::oracle`) is kept as its oracle: the two agree on every model
of the repository. When the platform cannot hold a model, every reason is
reported, each at its element.

`qed lower` runs the model gate first, then the lowering, then the
[platform gate](../reference/diagnostics.md#platform-gate) on the result, and
prints only if every step passes. Lowering is deterministic: the same model and
profile always give the same bytes. Cartridges (build step 8) only print the
PSM; they decide nothing.

Examples:
[shop on `local`](https://github.com/Alter-Ego-Eng/qedra/blob/main/model/review/shop.local.md),
[shop on `cloud`](https://github.com/Alter-Ego-Eng/qedra/blob/main/model/review/shop.cloud.md),
and the JSON in `model/fixtures/shop.*.psm.json`.

## Profiles

A profile is a TOML file in `profiles/`. Unknown keys and values are errors,
so a typo cannot silently change a platform decision.

| Section | Keys | `local` | `cloud` |
| --- | --- | --- | --- |
| `[deployment]` | `target`, `service_port` | `compose`, 8080 | `kubernetes`, 8080 |
| `[database]` | `engine`, `image`, `managed` | PostgreSQL started next to the service | PostgreSQL provided by the platform |
| `[security]` | `auth`, `tls`, `network_policy`, `secrets` | static token, no TLS, open, generated secrets | OIDC, TLS, deny by default, external secrets |
| `[observability]` | `logs`, `traces`, `metrics`, `collector_image` | JSON logs, OTLP to a local collector | JSON logs, OTLP to the cluster's collector |
| `[scaling]` | `min_replicas`, `max_replicas`, `target_cpu_percent` | 1 to 1 | 2 to 10, above 70% CPU |

## The rules

Names: classes become tables named in snake case (`OrderLine` becomes
`order_line`), attributes become columns (`item count` becomes `item_count`),
and resources are plural in kebab case (`/api/order-lines`). Generated SQL
always quotes identifiers, so a table may be called `order`. These
conventions are written in qed, in
[`model/self/naming.tuml`](../../model/self/naming.tuml), and generated.

**1. Storage.**
- Each concrete class gets a table, with a `uuid` key `id`. The columns are its
  attributes, inherited ones first. Abstract classes get no table.
- An optional attribute gets a nullable column.
- A list of values with a maximum (`list of at most 8 integer`) gets an array
  column, empty at first, checked to hold at most that many values
  (`bigint[] ... CHECK (cardinality(...) <= 8)`); a list of enumeration values
  is a `text[]` restricted to its values. A text with a length (`text of at
  most 80 characters`) is a `varchar(80)`.
- An enumeration is stored as `text`, restricted to its values. A state
  machine gets a `text` column named after it, restricted to its states and
  starting in the initial state.
- A reference to one object becomes a foreign key `<name>_id`. A part (an
  attribute of class type that is not a reference) is deleted with its whole.
- A list of parts points back at its whole with `<whole>_id`. A list of
  references gets a join table.
- In an association, the key goes into the table of the "many" side and is
  named after the other end, such as `order.customer_id`. Many-to-many and
  three-way associations get a join table named after the association.
- Descriptions become table and column comments.

Lowering refuses, with the element and a fix, what it cannot store:
- a reference to an abstract class;
- a list of values without a maximum, such as `list of text` (write `list of
  at most N text`);
- two things stored in one column, such as an attribute named `id`.

**2. API.**
- `GET /health` answers liveness.
- Each concrete class gets list, create, read and update operations, plus
  delete when it has no state machine. An object with a life cycle is never
  deleted: it reaches a final state.
- Each event of a state machine becomes `POST …/{id}/<event>`. The service
  then checks the guard, applies the effects and enforces the rules.

**3. Security.**
- A value the model marks `secret` is stored in a table of its own, as a hash,
  and gets an operation that checks a guess
  ([services](services.md#secrets)).
- Every operation except the health check requires authentication.
- The profile chooses TLS and the network policy.
- Secrets (`database-url`, `database-password`, `api-token`) appear only by
  name: their values never appear in a model or a generated file. A service
  reads them from files (`/run/secrets/NAME`), in Docker Compose and in
  Kubernetes: an environment variable shows in crash reports and to whoever
  may read the pod.

**4. Observability.** Logs are JSON on standard output. Traces and metrics go
to OTLP over HTTP (port 4318). Each operation has a span named `METHOD path`, as in OpenTelemetry's
HTTP convention.

**5. Scaling and deployment.** There are three components: the service, its
database (unless the platform manages it) and a telemetry collector (when the
profile names one). Each has an image, a port, a number of replicas and its
settings. A setting is a value, a reference to a secret, or left for the
operator to provide at deployment.

## Security is checked, not assumed

The rules above are implemented in Rust (`crates/mda`), but they are not
trusted on that basis. The Lean platform gate checks every PSM: the result of
every lowering, and any PSM a tool writes. For example, every operation except
the health check must be authenticated, credentials must be secret
references, and Kubernetes requires TLS. A profile that would weaken this is
stopped:

```text
$ qed lower shop.tuml --profile insecure      # cloud.toml with tls = false
qed: the platform model for profile `cloud` does not pass the platform gate
error[P.Tls] shop: the service is deployed on Kubernetes without TLS
  hint: set tls = true in the profile's [security] section
```

The PSM's own metamodel, [`model/self/psm.tuml`](../../model/self/psm.tuml),
is written in qed's language and generated into Rust and Lean by qed itself
(see [Self-hosting](self-hosting.md)).
