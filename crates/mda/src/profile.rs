//! Target profiles (`profiles/*.toml`). Unknown keys and values are errors, so
//! a typo can never silently change a platform decision.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    /// The metamodels a self-hosting profile generates from.
    #[serde(default)]
    pub models: Vec<String>,
    /// Where a self-hosting profile writes its output.
    pub output: Option<String>,
    pub cartridges: Vec<String>,
    pub deployment: Option<Deployment>,
    pub database: Option<Database>,
    pub security: Option<Security>,
    pub observability: Option<Observability>,
    pub scaling: Option<Scaling>,
    /// Command cartridges (`[commands.plates]`), by the name `cartridges`
    /// gives them (step 49).
    #[serde(default)]
    pub commands: std::collections::BTreeMap<String, Command>,
    /// Cartridges written in qed and kept outside it (`[outside.plates]`),
    /// by the name `cartridges` gives them (step 50).
    #[serde(default)]
    pub outside: std::collections::BTreeMap<String, crate::outside::Outside>,
    /// The name of the profile's file as it was given, by whoever read it:
    /// the paths of `outside` are relative to its directory.
    #[serde(skip)]
    pub file: Option<String>,
    /// The directory of the profile's file, set by whoever reads it: what
    /// `{profile_dir}` in a command's program stands for (step 50).
    #[serde(skip)]
    pub dir: Option<std::path::PathBuf>,
    /// The settings of the `python-mcp` cartridge (`[mcp]`): how the
    /// model's operations are bound to Python and served as tools. Not yet
    /// in the profile metamodel (`model/self/profile.tuml`).
    pub mcp: Option<Mcp>,
    /// The settings of the `python-firestore` cartridge (`[firestore]`):
    /// keys, immutability, concurrency, tenancy and roles of a Firestore
    /// store. Not yet in the profile metamodel either.
    pub firestore: Option<crate::firestore::Firestore>,
    /// The settings of the `web-app` cartridge (`[web]`). Not yet in the
    /// profile metamodel either.
    pub web: Option<Web>,
    /// The settings of the cartridges that write a model's types
    /// (`[types]`), such as `python-types`; the defaults when absent.
    #[serde(default)]
    pub types: Option<Types>,
}

/// How a web application is written (`[web]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Web {
    /// The TypeScript file of the team that exports `outside`: its view
    /// components, its other languages. As the generated `src/main.ts`
    /// names it: relative to that file, or a package.
    pub components: String,
    /// The path under which the files of the page are served (`/plans/`);
    /// none: beside the page, whatever its path, which must then end with `/`.
    #[serde(default)]
    pub served_at: Option<String>,
}

/// How the types of a model's data are written (`[types]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Types {
    /// For a profile that generates from its own models: those whose types
    /// are written, each with the models it uses. None: every model.
    pub models: Vec<String>,
    /// The JSON of the objects.
    pub json: Json,
    /// Whether an object that no other holds has an `id`, and the ids of
    /// the objects it is linked to, as a service answers it.
    pub identity: bool,
    /// Whether an object is checked against the model when it is made.
    pub checks: bool,
}

impl Default for Types {
    fn default() -> Self {
        Types {
            models: Vec::new(),
            json: Json::Tagged,
            identity: true,
            checks: true,
        }
    }
}

/// The shape of the JSON of generated types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Json {
    /// As qed's services write it: names in snake case, the kind of an
    /// object of one of several kinds under `kind`.
    Tagged,
    /// As qed writes its own data: names as the model has them, keys
    /// sorted, such an object under the name of its kind.
    Canonical,
}

/// How an MCP server serves the model's operations (`[mcp]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mcp {
    /// The Python module that implements the operations: one function per
    /// operation, named as the tool unless `function` says otherwise.
    pub library: String,
    /// A Python module with `around(tool, arguments, options, call)`, called
    /// around every tool; none: the library is called directly.
    pub wrapper: Option<String>,
    /// The server's name, as clients see it; none: the model's name.
    pub server: Option<String>,
    /// Parameters added to every tool, given to the wrapper only.
    #[serde(default)]
    pub options: Vec<McpOption>,
    /// A factory `module:function` called once per tool call, before the
    /// wrapper and the library, with the tool: what it gives (the caller's
    /// workspace, say) goes to the library as the keyword `context_keyword`
    /// and to the wrapper as `call.context`. None: no context.
    pub context: Option<String>,
    /// The library's keyword for the context; `context` by default.
    pub context_keyword: Option<String>,
    /// Named tool sets (`[mcp.sets] core = ["…"]`): which tools a server
    /// built for the set serves.
    #[serde(default)]
    pub sets: std::collections::BTreeMap<String, Vec<String>>,
    /// The tools a gateway forwards to a worker process; the others run in
    /// the gateway.
    #[serde(default)]
    pub worker_tools: Vec<String>,
    /// Per tool, by its name (`rectangle_area`).
    #[serde(default)]
    pub tools: std::collections::BTreeMap<String, McpTool>,
    /// The widest line of the generated package, for a project whose
    /// formatter keeps longer lines; 88 (ruff's default) when absent.
    pub line_length: Option<usize>,
}

impl Mcp {
    /// The module and the function of the context's factory, when they are
    /// written `module:function`.
    pub fn factory(&self) -> Option<(&str, &str)> {
        self.context.as_deref()?.split_once(':')
    }

    /// The section as the metamodel of profiles has it.
    fn to_model(&self) -> qed_model::profile::ToolServerSettings {
        use qed_model::profile as m;
        m::ToolServerSettings {
            library: self.library.clone(),
            wrapper: self.wrapper.clone(),
            server: self.server.clone(),
            options: self
                .options
                .iter()
                .map(|o| m::ToolOptionSettings {
                    name: o.name.clone(),
                    description: o.description.clone(),
                    values: o.values.clone(),
                    default: o.default.clone(),
                })
                .collect(),
            context: self.factory().map(|(module, function)| m::ContextSettings {
                module: module.into(),
                function: function.into(),
            }),
            context_keyword: self.context_keyword.clone(),
            sets: self
                .sets
                .iter()
                .map(|(name, tools)| m::ToolSetSettings {
                    name: name.clone(),
                    tools: tools.clone(),
                })
                .collect(),
            worker_tools: self.worker_tools.clone(),
            tools: self
                .tools
                .iter()
                .map(|(name, t)| m::ToolSettings {
                    name: name.clone(),
                    effect: match t.effect {
                        McpEffect::ReadOnly => m::ToolEffect::ReadOnly,
                        McpEffect::Writer => m::ToolEffect::Writer,
                        McpEffect::Destructive => m::ToolEffect::Destructive,
                    },
                    open_world: t.open_world,
                    function: t.function.clone(),
                    arguments: t
                        .arguments
                        .iter()
                        .map(|(parameter, keyword)| m::ArgumentSettings {
                            parameter: parameter.clone(),
                            keyword: keyword.clone(),
                        })
                        .collect(),
                    optional_result: t.optional_result,
                })
                .collect(),
            line_length: self.line_length.map(|w| w as i64),
        }
    }
}

/// A parameter every tool takes, for the wrapper (`[[mcp.options]]`): one
/// of a few words, with a default.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpOption {
    pub name: String,
    pub description: String,
    pub values: Vec<String>,
    pub default: String,
}

/// The binding of one tool (`[mcp.tools.NAME]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpTool {
    /// What the tool does to the world; read-only by default.
    #[serde(default)]
    pub effect: McpEffect,
    /// Whether it reaches outside the server (another service).
    #[serde(default)]
    pub open_world: bool,
    /// The library's function, when its name differs from the tool's.
    pub function: Option<String>,
    /// The library's keyword for a parameter, by the parameter's public
    /// name, when they differ.
    #[serde(default)]
    pub arguments: std::collections::BTreeMap<String, String>,
    /// Whether the result may be absent ("not found"): the library's `None`
    /// is then a normal result, not a refusal. The language cannot say it
    /// of an operation yet.
    #[serde(default)]
    pub optional_result: bool,
}

/// The effect of a tool, as MCP annotations state it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum McpEffect {
    /// Changes nothing.
    #[default]
    ReadOnly,
    /// Adds or changes things, never removing what it did not write.
    Writer,
    /// May overwrite or remove what exists.
    Destructive,
}

/// A program outside qed that generates files from the model.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    /// The program and its arguments.
    pub program: Vec<String>,
    /// How long a run may take, in seconds; none: no limit.
    pub timeout_seconds: Option<i64>,
    /// When the second run that checks determinism happens.
    #[serde(default)]
    pub rerun: Rerun,
    /// The SHA-256 of the pinned file (64 lower-case hexadecimal digits):
    /// qed refuses to run the program when the file has another (step 50).
    pub sha256: Option<String>,
    /// The file `sha256` pins; by default the program itself
    /// (`program[0]`), which must then be a path.
    pub pinned: Option<String>,
}

/// What `{profile_dir}` stands for in a command's program and `pinned`.
pub const PROFILE_DIR: &str = "{profile_dir}";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rerun {
    #[default]
    Always,
    OnCheck,
}

impl Profile {
    pub fn parse(text: &str) -> Result<Profile, String> {
        let p: Profile = toml::from_str(text).map_err(|e| e.to_string())?;
        for (name, c) in &p.commands {
            if !p.cartridges.contains(name) {
                return Err(format!(
                    "command `{name}` is not among the cartridges; add it to `cartridges`"
                ));
            }
            if c.program.is_empty() {
                return Err(format!("command `{name}` has no program"));
            }
            if c.timeout_seconds.is_some_and(|t| t < 1) {
                return Err(format!(
                    "command `{name}`: a timeout is at least one second"
                ));
            }
            if let Some(h) = &c.sha256
                && (h.len() != 64 || !h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
            {
                return Err(format!(
                    "command `{name}`: sha256 is 64 lower-case hexadecimal digits, as `sha256sum` prints them"
                ));
            }
            if c.pinned.is_some() && c.sha256.is_none() {
                return Err(format!(
                    "command `{name}`: `pinned` names the file `sha256` pins; add `sha256`"
                ));
            }
            if c.sha256.is_some() && c.pinned.is_none() && !c.program[0].contains('/') {
                return Err(format!(
                    "command `{name}`: sha256 pins the program file, but `{}` is not a path; name the file with `pinned` (for instance `pinned = \"{PROFILE_DIR}/tool.py\"`)",
                    c.program[0]
                ));
            }
        }
        for (name, o) in &p.outside {
            if !p.cartridges.contains(name) {
                return Err(format!(
                    "outside cartridge `{name}` is not among the cartridges; add it to `cartridges`"
                ));
            }
            if p.commands.contains_key(name) {
                return Err(format!(
                    "`{name}` is both a command and an outside cartridge; give one another name"
                ));
            }
            o.check(name)?;
        }
        Ok(p)
    }

    /// The profile as an instance of its metamodel (`model/self/profile.tuml`),
    /// defaults filled in: the second input of the lowering transformation.
    pub fn to_model(&self) -> qed_model::profile::Profile {
        use qed_model::profile as m;
        m::Profile {
            name: self.name.clone(),
            models: self.models.clone(),
            output: self.output.clone(),
            cartridges: self.cartridges.clone(),
            deployment: self.deployment.as_ref().map(|d| m::DeploymentSettings {
                target: match d.target {
                    Target::Compose => m::DeploymentTarget::Compose,
                    Target::Kubernetes => m::DeploymentTarget::Kubernetes,
                },
                service_port: d.service_port,
            }),
            database: self.database.as_ref().map(|d| m::DatabaseSettings {
                engine: match d.engine {
                    Engine::Postgres => m::Engine::Postgres,
                },
                image: d.image.clone(),
                managed: d.managed,
            }),
            security: self.security.as_ref().map(|s| m::SecuritySettings {
                authentication: match s.auth {
                    Auth::StaticToken => m::Authentication::StaticToken,
                    Auth::Oidc => m::Authentication::Oidc,
                },
                tls: s.tls,
                network_policy: match s.network_policy {
                    NetworkPolicy::Open => m::Policy::Open,
                    NetworkPolicy::DefaultDeny => m::Policy::DefaultDeny,
                },
                secrets: match s.secrets {
                    Secrets::Generated => m::SecretOrigin::Generated,
                    Secrets::External => m::SecretOrigin::External,
                },
            }),
            observability: self.observability.as_ref().map(|o| {
                let export = |e: Exporter| match e {
                    Exporter::Otlp => m::Export::Otlp,
                    Exporter::Off => m::Export::Off,
                };
                m::ObservabilitySettings {
                    logs: match o.logs {
                        Logs::JsonStdout => m::LogOutput::JsonStdout,
                    },
                    traces: export(o.traces),
                    metrics: export(o.metrics),
                    collector_image: o.collector_image.clone(),
                }
            }),
            commands: self
                .commands
                .iter()
                .map(|(name, c)| m::CommandSettings {
                    name: name.clone(),
                    program: c.program.clone(),
                    timeout_seconds: c.timeout_seconds,
                    rerun: match c.rerun {
                        Rerun::Always => m::Rerun::Always,
                        Rerun::OnCheck => m::Rerun::OnCheck,
                    },
                })
                .collect(),
            outside: self
                .outside
                .iter()
                .map(|(name, o)| o.to_model(name))
                .collect(),
            scaling: self.scaling.as_ref().map(|s| m::ScalingSettings {
                min_replicas: s.min_replicas,
                max_replicas: s.max_replicas,
                target_cpu_percent: s.target_cpu_percent,
                cpu_millicores: s.cpu_millicores,
                memory_mebibytes: s.memory_mebibytes,
            }),
            types: self.types.as_ref().map(|t| m::TypeSettings {
                models: t.models.clone(),
                json: match t.json {
                    Json::Tagged => m::JsonShape::Tagged,
                    Json::Canonical => m::JsonShape::Canonical,
                },
                identity: t.identity,
                checks: t.checks,
            }),
            tool_server: self.mcp.as_ref().map(Mcp::to_model),
            firestore: self
                .firestore
                .as_ref()
                .map(crate::firestore::Firestore::to_model),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    Compose,
    Kubernetes,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deployment {
    pub target: Target,
    #[serde(default = "default_port")]
    pub service_port: i64,
}

fn default_port() -> i64 {
    8080
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Engine {
    Postgres,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Database {
    pub engine: Engine,
    pub image: String,
    /// Provided by the platform (reached through a secret), not deployed.
    #[serde(default)]
    pub managed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Auth {
    StaticToken,
    Oidc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NetworkPolicy {
    Open,
    DefaultDeny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Secrets {
    Generated,
    External,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Security {
    pub auth: Auth,
    pub tls: bool,
    #[serde(default = "default_policy")]
    pub network_policy: NetworkPolicy,
    pub secrets: Secrets,
}

fn default_policy() -> NetworkPolicy {
    NetworkPolicy::Open
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Logs {
    JsonStdout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Exporter {
    Otlp,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observability {
    pub logs: Logs,
    pub traces: Exporter,
    pub metrics: Exporter,
    /// Deploy a collector next to the service, with this image.
    pub collector_image: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scaling {
    pub min_replicas: i64,
    pub max_replicas: i64,
    pub target_cpu_percent: Option<i64>,
    /// CPU reserved for each service replica, in thousandths of a core.
    pub cpu_millicores: Option<i64>,
    /// Memory reserved for each service replica (and its limit), in MiB.
    pub memory_mebibytes: Option<i64>,
}
