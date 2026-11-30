use std::{
  collections::BTreeMap,
  env,
  path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::credential::Credential;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
  #[default]
  Ask,
  Auto,
  ReadOnly,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
  Http,
  Process,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WireApi {
  #[default]
  Chat,
  Responses,
  Messages,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProcessOutput {
  #[default]
  Text,
  JsonResult,
  /// One JSON object per line, read as the command writes it, so a long run is visible while
  /// it happens instead of arriving all at once at the end.
  StreamJson,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryBackend {
  Off,
  #[default]
  Local,
  Synapse,
}

impl MemoryBackend {
  pub fn label(self) -> &'static str {
    match self {
      Self::Off => "off",
      Self::Local => "local",
      Self::Synapse => "synapse",
    }
  }

  pub fn parse(value: &str) -> Result<Self> {
    match value.trim() {
      "off" | "none" => Ok(Self::Off),
      "local" => Ok(Self::Local),
      "synapse" => Ok(Self::Synapse),
      other => bail!("unknown memory backend {other}; use off, local, or synapse"),
    }
  }
}

// Synapse is optional: nothing here starts unless the user turns it on and the binary exists
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct SynapseConfig {
  pub enabled: bool,
  pub mesh: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub command: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct MemoryConfig {
  pub backend: MemoryBackend,
  pub recall_on_start: bool,
  pub recall_limit: usize,
  pub remember_on_compact: bool,
  pub teach: bool,
}

impl Default for MemoryConfig {
  fn default() -> Self {
    Self {
      backend: MemoryBackend::Local,
      recall_on_start: true,
      recall_limit: 5,
      remember_on_compact: true,
      teach: false,
    }
  }
}

/// What may run without asking. A pattern is either a tool name (`read`) or a tool name with a
/// prefix of its subject in parentheses (`shell(git status)`), matched against the same subject
/// the transcript labels a call with.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct PermissionRules {
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub allow: Vec<String>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub deny: Vec<String>,
}

impl PermissionRules {
  /// Whether a call is already decided: denied outright, allowed without asking, or neither.
  pub fn decide(&self, name: &str, subject: Option<&str>) -> Option<bool> {
    // deny wins, so a rule can be added to take an allowance back without editing the other list
    if self.matches(&self.deny, name, subject) {
      return Some(false);
    }
    // a shell prefix only grants a simple command. compound syntax needs its own approval;
    // a bare shell rule remains an explicit grant of unrestricted shell execution.
    if name == "shell"
      && subject.is_some_and(|value| {
        value.contains([
          ';', '&', '|', '$', '`', '<', '>', '(', ')', '\n', '\r', '\\',
        ])
      })
    {
      return self
        .allow
        .iter()
        .any(|rule| rule.trim() == "shell")
        .then_some(true);
    }
    self.matches(&self.allow, name, subject).then_some(true)
  }

  fn matches(&self, rules: &[String], name: &str, subject: Option<&str>) -> bool {
    rules.iter().any(|rule| match rule.split_once('(') {
      Some((tool, rest)) => {
        let prefix = rest.trim_end_matches(')');
        tool.trim() == name
          && subject.is_some_and(|subject| match prefix.strip_suffix('*') {
            Some(prefix) => subject.starts_with(prefix),
            None => subject == prefix,
          })
      }
      None => rule.trim() == name,
    })
  }

  /// The rule the transcript offers to remember for a call: the tool and, for one that takes a
  /// command, its first word, since `shell(git *)` is a decision a person can actually mean.
  pub fn rule_for(name: &str, subject: Option<&str>) -> String {
    match subject.map(str::trim).filter(|subject| !subject.is_empty()) {
      Some(subject) if name == "shell" => {
        let head = subject.split_whitespace().next().unwrap_or(subject);
        format!("{name}({head} *)")
      }
      _ => name.to_string(),
    }
  }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum StatusItem {
  Provider,
  Model,
  Mode,
  Memory,
  Tokens,
  InputTokens,
  OutputTokens,
  Context,
  Todos,
  Agents,
  Workspace,
  Session,
  Activity,
  Attention,
  Branch,
}

impl StatusItem {
  pub const ALL: [Self; 15] = [
    Self::Provider,
    Self::Model,
    Self::Mode,
    Self::Memory,
    Self::Tokens,
    Self::InputTokens,
    Self::OutputTokens,
    Self::Context,
    Self::Todos,
    Self::Agents,
    Self::Workspace,
    Self::Session,
    Self::Activity,
    Self::Attention,
    Self::Branch,
  ];

  pub fn label(self) -> &'static str {
    match self {
      Self::Provider => "provider",
      Self::Model => "model",
      Self::Mode => "mode",
      Self::Memory => "memory",
      Self::Tokens => "tokens",
      Self::InputTokens => "inputtokens",
      Self::OutputTokens => "outputtokens",
      Self::Context => "context",
      Self::Todos => "todos",
      Self::Agents => "agents",
      Self::Workspace => "workspace",
      Self::Session => "session",
      Self::Activity => "activity",
      Self::Attention => "attention",
      Self::Branch => "branch",
    }
  }

  pub fn parse(value: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|item| item.label() == value)
  }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Notifications {
  #[default]
  Off,
  NeedsInput,
  All,
}
impl Notifications {
  pub fn label(self) -> &'static str {
    match self {
      Self::Off => "off",
      Self::NeedsInput => "needs input",
      Self::All => "needs input + finished",
    }
  }
  pub fn accepts(self, state: &str) -> bool {
    match self {
      Self::Off => false,
      Self::NeedsInput => state == "needs approval",
      Self::All => matches!(state, "needs approval" | "finished run" | "failed run"),
    }
  }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NotificationDelivery {
  #[default]
  Terminal,
  System,
}
impl NotificationDelivery {
  pub fn label(self) -> &'static str {
    match self {
      Self::Terminal => "terminal",
      Self::System => "system",
    }
  }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct UiConfig {
  pub background: bool,
  pub notifications: Notifications,
  pub notification_delivery: NotificationDelivery,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  pub keybindings: crate::keybind::Overrides,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub status_line: Option<Vec<StatusItem>>,
  pub roster_visible: bool,
  pub header: String,
  pub theme: String,
  pub vim: bool,
  /// Ring the terminal when a long run ends, so a session left working can say it is done.
  pub bell: bool,
  /// Draw in the terminal's own scroll instead of taking the whole screen, so finished
  /// transcript stays in the scrollback the terminal already keeps.
  pub inline: bool,
  /// Take mouse clicks in the full-screen chat so the copy chips under a reply can be clicked.
  /// A plain drag then belongs to Ainz, not the terminal; most terminals select with shift or
  /// option held instead.
  pub mouse: bool,
}

impl Default for UiConfig {
  fn default() -> Self {
    Self {
      background: false,
      notifications: Notifications::Off,
      notification_delivery: NotificationDelivery::Terminal,
      keybindings: BTreeMap::new(),
      status_line: None,
      roster_visible: true,
      header: "random".into(),
      theme: "default".into(),
      vim: false,
      bell: true,
      inline: false,
      mouse: false,
    }
  }
}

// one entry under [hooks.EVENT]: an argv run without a shell, optionally gated to tool calls
// whose name matches. #[serde(default)] so a hook block missing a field (an old config, or one
// written by hand) still loads instead of failing the whole file.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct HookDef {
  pub command: Vec<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub matcher: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ProviderConfig {
  #[serde(default)]
  pub wire_api: WireApi,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reasoning_effort: Option<String>,
  #[serde(default)]
  pub thinking_tokens: usize,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  pub headers: BTreeMap<String, String>,
  pub kind: ProviderKind,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub endpoint: Option<String>,
  #[serde(default, skip_serializing_if = "String::is_empty")]
  pub api_key_env: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub credential: Option<Credential>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub command: Option<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub args: Vec<String>,
  #[serde(default, skip_serializing_if = "is_text_output")]
  pub output: ProcessOutput,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub models: Vec<String>,
  /// What each saved model is good for and what it costs, in a few words, read by the agent
  /// when it picks a model for a subagent.
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  pub model_hints: BTreeMap<String, String>,
  /// The most a chat-completions reply may run to, in tokens. A request that leaves it out
  /// gets whatever the server picks, and a LiteLLM proxy in front of Claude picks 4,096; zero
  /// sends none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub max_output_tokens: Option<usize>,
}

fn default_api_key_env() -> String {
  "AINZ_API_KEY".into()
}

fn is_text_output(output: &ProcessOutput) -> bool {
  *output == ProcessOutput::Text
}

fn strings(values: &[&str]) -> Vec<String> {
  values.iter().map(|value| (*value).to_string()).collect()
}

impl ProviderConfig {
  pub fn http(endpoint: impl Into<String>, api_key_env: impl Into<String>) -> Self {
    Self {
      kind: ProviderKind::Http,
      wire_api: WireApi::Chat,
      model: None,
      reasoning_effort: None,
      thinking_tokens: 0,
      headers: BTreeMap::new(),
      endpoint: Some(endpoint.into()),
      api_key_env: api_key_env.into(),
      credential: None,
      command: None,
      args: Vec::new(),
      output: ProcessOutput::Text,
      models: Vec::new(),
      model_hints: BTreeMap::new(),
      max_output_tokens: None,
    }
  }

  pub fn process(command: impl Into<String>, args: Vec<String>, output: ProcessOutput) -> Self {
    Self {
      kind: ProviderKind::Process,
      wire_api: WireApi::Chat,
      model: None,
      reasoning_effort: None,
      thinking_tokens: 0,
      headers: BTreeMap::new(),
      endpoint: None,
      api_key_env: String::new(),
      credential: None,
      command: Some(command.into()),
      args,
      output,
      models: Vec::new(),
      model_hints: BTreeMap::new(),
      max_output_tokens: None,
    }
  }

  pub fn openai() -> Self {
    Self {
      wire_api: WireApi::Responses,
      ..Self::http("https://api.openai.com/v1", "OPENAI_API_KEY")
    }
  }

  pub fn anthropic() -> Self {
    Self {
      wire_api: WireApi::Messages,
      ..Self::http("https://api.anthropic.com/v1", "ANTHROPIC_API_KEY")
    }
  }

  pub fn openrouter() -> Self {
    Self::http("https://openrouter.ai/api/v1", "OPENROUTER_API_KEY")
  }

  pub fn ollama() -> Self {
    Self::http("http://127.0.0.1:11434/v1", "")
  }

  pub fn ollama_cloud() -> Self {
    Self::http("https://api.ollama.com/v1", "OLLAMA_API_KEY")
  }

  /// A LiteLLM proxy speaks the same chat-completions API for every model behind it.
  pub fn lite_llm() -> Self {
    Self::http("http://127.0.0.1:4000/v1", "LITELLM_API_KEY")
  }

  pub fn codex() -> Self {
    Self::process(
      "codex",
      strings(&[
        "exec",
        // Ainz has already chosen the workspace; codex refusing one that is not a git checkout
        // would fail every turn in it
        "--skip-git-repo-check",
        "--ephemeral",
        "--json",
        "--color",
        "never",
        "--sandbox",
        "{sandbox}",
        "-C",
        "{workspace}",
        "--model",
        "{model}",
        "-",
      ]),
      ProcessOutput::StreamJson,
    )
  }

  pub fn claude_code() -> Self {
    Self::process(
      "claude",
      strings(&[
        "-p",
        "--output-format",
        "stream-json",
        "--input-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--no-session-persistence",
        "--model",
        "{model}",
        "--permission-mode",
        "{permission}",
        "--permission-prompt-tool",
        "stdio",
      ]),
      ProcessOutput::StreamJson,
    )
  }

  pub fn validate(&self, name: &str) -> Result<()> {
    if self.reasoning_effort.as_deref().is_some_and(|value| {
      !matches!(
        value,
        "none" | "minimal" | "low" | "medium" | "high" | "xhigh"
      )
    }) {
      bail!("provider {name} has an invalid reasoning effort");
    }
    if self.reasoning_effort.is_some() && self.wire_api != WireApi::Responses {
      bail!("provider {name}: reasoning_effort requires wire_api = responses");
    }
    if self.thinking_tokens > 0
      && (self.wire_api != WireApi::Messages
        || self.thinking_tokens < 1024
        || self.thinking_tokens > 128_000)
    {
      bail!("provider {name}: thinking_tokens requires Messages and a budget from 1024 to 128000");
    }
    if self.max_output_tokens.is_some() && self.wire_api != WireApi::Chat {
      bail!("provider {name}: max_output_tokens applies to wire_api = chat");
    }
    if self.kind == ProviderKind::Process && self.wire_api != WireApi::Chat {
      bail!("provider {name}: wire_api is only supported for HTTP providers");
    }
    match self.kind {
      ProviderKind::Http if self.endpoint.as_deref().is_none_or(str::is_empty) => {
        bail!("HTTP provider {name} requires an endpoint")
      }
      ProviderKind::Process if self.command.as_deref().is_none_or(str::is_empty) => {
        bail!("process provider {name} requires a command")
      }
      _ => Ok(()),
    }
  }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct UpdateConfig {
  /// Check for a new release when the interface starts, and install it when nothing else
  /// manages this copy. `ainz update` works either way.
  pub auto: bool,
}

impl Default for UpdateConfig {
  fn default() -> Self {
    Self { auto: true }
  }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
  pub provider: Option<String>,
  pub fallback_providers: Vec<String>,
  pub endpoint: String,
  pub model: String,
  pub api_key_env: String,
  /// retries for a failed HTTP provider request (connection errors, 408, 429, 5xx) before the
  /// turn gives up; other 4xx are never retried
  pub provider_retries: usize,
  pub providers: BTreeMap<String, ProviderConfig>,
  #[serde(skip_serializing_if = "crate::routing::BossConfig::is_default")]
  pub boss: crate::routing::BossConfig,
  /// Let the agent pick from saved provider and model pairs for each subagent.
  pub subagent_models: bool,
  pub max_steps: usize,
  pub budget_usd: Option<f64>,
  pub max_output_bytes: usize,
  pub context_tokens: usize,
  pub compact_at_tokens: usize,
  pub preserve_messages: usize,
  pub permissions: PermissionMode,
  #[serde(default)]
  pub rules: PermissionRules,
  pub ui: UiConfig,
  pub memory: MemoryConfig,
  pub improve: crate::improve::ImproveConfig,
  pub synapse: SynapseConfig,
  pub update: UpdateConfig,
  // keyed by event name (session_start, pre_tool, post_tool, session_end); see src/hook.rs
  pub hooks: BTreeMap<String, Vec<HookDef>>,
  #[serde(skip)]
  pub mcp_config: Option<PathBuf>,
  // set for one session by --yeet or /yeet; never written to the file, because running wide
  // open is a decision about this run rather than a preference
  #[serde(skip)]
  pub yeet: bool,
  #[serde(skip)]
  pub pin_model: bool,
  /// The configuration as this session started using it, once init.lua and flags had their
  /// say. A save writes only what changed since, so neither ends up in config.toml.
  #[serde(skip)]
  pub baseline: Option<serde_json::Value>,
}

impl Default for Config {
  fn default() -> Self {
    Self {
      provider: None,
      fallback_providers: Vec::new(),
      endpoint: "http://127.0.0.1:11434/v1".into(),
      model: "".into(),
      api_key_env: default_api_key_env(),
      provider_retries: 3,
      providers: BTreeMap::new(),
      boss: crate::routing::BossConfig::default(),
      subagent_models: false,
      max_steps: 32,
      budget_usd: None,
      max_output_bytes: 64 * 1024,
      context_tokens: 128_000,
      compact_at_tokens: 96_000,
      preserve_messages: 8,
      permissions: PermissionMode::Ask,
      rules: PermissionRules::default(),
      ui: UiConfig::default(),
      memory: MemoryConfig::default(),
      improve: crate::improve::ImproveConfig::default(),
      synapse: SynapseConfig::default(),
      update: UpdateConfig::default(),
      hooks: BTreeMap::new(),
      mcp_config: None,
      yeet: false,
      pin_model: false,
      baseline: None,
    }
  }
}

impl Config {
  pub fn path() -> Result<PathBuf> {
    if let Some(path) = env::var_os("AINZ_CONFIG") {
      return Ok(PathBuf::from(path));
    }
    let base = dirs::config_dir().context("could not locate the config directory")?;
    Ok(base.join("ainz/config.toml"))
  }

  pub async fn load() -> Result<Self> {
    let path = Self::path()?;
    if path.exists() || env::var_os("AINZ_CONFIG").is_some() {
      return Self::load_from(&path).await;
    }
    let legacy = dirs::config_dir()
      .context("could not locate the config directory")?
      .join("agentx/config.toml");
    if !legacy.exists() {
      return Self::load_from(&path).await;
    }
    let config = Self::load_from(&legacy).await?;
    config.save_to(&path).await?;
    Ok(config)
  }

  pub async fn load_from(path: &Path) -> Result<Self> {
    let mut config = match tokio::fs::read_to_string(path).await {
      Ok(text) => toml::from_str(&text)
        .with_context(|| format!("invalid configuration at {}", path.display()))?,
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
      Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
    };

    if let Ok(endpoint) = env::var("AINZ_ENDPOINT") {
      config.endpoint = endpoint;
      config.pin_model = true;
    }
    if let Ok(model) = env::var("AINZ_MODEL") {
      config.model = model;
      config.pin_model = true;
    }
    if let Ok(provider) = env::var("AINZ_PROVIDER") {
      config.provider = Some(provider);
      config.pin_model = true;
    }
    if let Ok(endpoint) = env::var("AINZ_ENDPOINT")
      && let Some(profile) = config
        .provider
        .as_ref()
        .and_then(|name| config.providers.get_mut(name))
    {
      profile.endpoint = Some(endpoint);
    }
    if let Ok(names) = env::var("AINZ_FALLBACK_PROVIDERS") {
      config.fallback_providers = names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    }
    if let Ok(backend) = env::var("AINZ_MEMORY") {
      config.memory.backend = MemoryBackend::parse(&backend)?;
    }
    if let Ok(value) = env::var("AINZ_SYNAPSE") {
      config.synapse.enabled = matches!(value.trim(), "1" | "on" | "true" | "yes");
    }

    config.refresh_presets();
    Ok(config)
  }

  /// The first Claude Code preset asked for one buffered JSON result, so nothing reached the
  /// screen until the whole run was over. A profile still carrying exactly those arguments was
  /// written by setup, not by hand, so it is moved to the streaming ones.
  fn refresh_presets(&mut self) {
    const BUFFERED_CLAUDE: [&str; 8] = [
      "-p",
      "--output-format",
      "json",
      "--no-session-persistence",
      "--model",
      "{model}",
      "--permission-mode",
      "{permission}",
    ];
    const TEXT_INPUT_CLAUDE: [&str; 10] = [
      "-p",
      "--output-format",
      "stream-json",
      "--verbose",
      "--include-partial-messages",
      "--no-session-persistence",
      "--model",
      "{model}",
      "--permission-mode",
      "{permission}",
    ];
    // the saved preset from before permission requests came back: a headless run in ask mode
    // had nobody to ask, so it planned instead of working
    const UNBRIDGED_CLAUDE: [&str; 12] = [
      "-p",
      "--output-format",
      "stream-json",
      "--input-format",
      "stream-json",
      "--verbose",
      "--include-partial-messages",
      "--no-session-persistence",
      "--model",
      "{model}",
      "--permission-mode",
      "{permission}",
    ];
    // the saved codex preset from before it skipped the git check, which failed every turn in
    // a workspace that is not a checkout
    const GIT_ONLY_CODEX: [&str; 11] = [
      "exec",
      "--ephemeral",
      "--color",
      "never",
      "--sandbox",
      "{sandbox}",
      "-C",
      "{workspace}",
      "--model",
      "{model}",
      "-",
    ];
    let exec = ProviderConfig::codex();
    let mut buffered_exec = exec.args.clone();
    buffered_exec.retain(|arg| arg != "--json");
    for provider in self.providers.values_mut() {
      if provider.kind == ProviderKind::Process
        && provider.command.as_deref() == Some("codex")
        && provider.output == ProcessOutput::Text
        && (provider.args == GIT_ONLY_CODEX || provider.args == buffered_exec)
      {
        provider.args.clone_from(&exec.args);
        provider.output = exec.output;
      }
      if provider.kind == ProviderKind::Process
        && provider.command.as_deref() == Some("claude")
        && provider.output == ProcessOutput::JsonResult
        && provider.args == BUFFERED_CLAUDE
      {
        let preset = ProviderConfig::claude_code();
        provider.args = preset.args;
        provider.output = preset.output;
      }
      // the saved preset from before images could be handed over: without the input flag the
      // command only ever reads text
      if provider.kind == ProviderKind::Process
        && provider.command.as_deref() == Some("claude")
        && provider.output == ProcessOutput::StreamJson
        && provider.args == TEXT_INPUT_CLAUDE
      {
        provider.args = ProviderConfig::claude_code().args;
      }
      if provider.kind == ProviderKind::Process
        && provider.command.as_deref() == Some("claude")
        && provider.output == ProcessOutput::StreamJson
        && provider.args == UNBRIDGED_CLAUDE
      {
        provider.args = ProviderConfig::claude_code().args;
      }
    }
  }

  /// From here on, a save writes only what changes after this point.
  pub fn settle(&mut self) {
    self.baseline = serde_json::to_value(&*self).ok();
  }

  /// Takes `next` as the session's configuration without making its differences something to
  /// save: a script's options belong to the session, like the ones init.lua set at startup.
  pub fn adopt(&mut self, next: Config) {
    let baseline = self.baseline.take().map(|mut baseline| {
      if let (Ok(before), Ok(after)) = (serde_json::to_value(&*self), serde_json::to_value(&next)) {
        crate::overlay::carry(&mut baseline, &before, &after);
      }
      baseline
    });
    *self = next;
    self.baseline = baseline;
  }

  pub async fn save(&self) -> Result<()> {
    self.save_to(&Self::path()?).await
  }

  pub async fn save_to(&self, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
      tokio::fs::create_dir_all(parent)
        .await
        .with_context(|| format!("create {}", parent.display()))?;
    }
    let text = match &self.baseline {
      None => toml::to_string_pretty(self)?,
      Some(baseline) => {
        let on_disk = match tokio::fs::read_to_string(path).await {
          Ok(text) => toml::from_str::<Config>(&text)
            .with_context(|| format!("invalid configuration at {}", path.display()))?,
          Err(error) if error.kind() == std::io::ErrorKind::NotFound => Config::default(),
          Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
        };
        let mut tree = serde_json::to_value(&on_disk)?;
        crate::overlay::carry(&mut tree, baseline, &serde_json::to_value(self)?);
        toml::to_string_pretty(&serde_json::from_value::<Config>(tree)?)?
      }
    };
    tokio::fs::write(path, text)
      .await
      .with_context(|| format!("write {}", path.display()))
  }

  pub fn active_provider(&self) -> Result<ProviderConfig> {
    match &self.provider {
      Some(name) => self
        .providers
        .get(name)
        .cloned()
        .with_context(|| format!("provider {name} is not configured")),
      None => Ok(ProviderConfig::http(
        self.endpoint.clone(),
        self.api_key_env.clone(),
      )),
    }
  }

  // `credential` is the current source of truth; `api_key_env` is what every config written
  // before it existed still has, so a bare variable name is treated as an implicit `Env`
  // credential rather than requiring every old file to be rewritten.
  pub async fn api_key_for(&self, provider: &ProviderConfig) -> Result<Option<String>> {
    let credential = match &provider.credential {
      Some(credential) => credential.clone(),
      None if !provider.api_key_env.is_empty() => Credential::Env {
        var: provider.api_key_env.clone(),
      },
      None => return Ok(None),
    };
    credential.resolve().await
  }

  // the memory backend implies the integration, so `backend = "synapse"` cannot be a dead setting
  pub fn synapse_active(&self) -> bool {
    self.synapse.enabled || self.memory.backend == MemoryBackend::Synapse
  }

  pub fn mesh_active(&self) -> bool {
    self.synapse.mesh && self.synapse_active()
  }

  pub fn validate(&self) -> Result<()> {
    if self.model.trim().is_empty() {
      bail!(
        "no model configured; use `ainz providers use NAME MODEL`, set AINZ_MODEL, or set model in {}",
        Self::path()?.display()
      );
    }
    let provider = self.active_provider()?;
    provider.validate(self.provider.as_deref().unwrap_or("default"))?;
    for name in &self.fallback_providers {
      let profile = self
        .providers
        .get(name)
        .with_context(|| format!("fallback provider {name} is not configured"))?;
      profile.validate(name)?;
    }
    self.validate_options()
  }

  /// The checks that hold for any configuration, whatever provider it names: limits that make
  /// sense on their own.
  pub fn validate_options(&self) -> Result<()> {
    if !self.pin_model {
      self.boss.validate(self)?;
    }
    if self.improve.enabled {
      self.improve.validate()?;
    }
    #[cfg(feature = "cli")]
    crate::keybind::validate(&self.ui.keybindings)?;
    if self
      .budget_usd
      .is_some_and(|budget| !budget.is_finite() || budget <= 0.0)
    {
      bail!("budget_usd must be positive and finite");
    }
    if self.max_steps == 0 {
      bail!("max_steps must be greater than zero");
    }
    if self.compact_at_tokens == 0 || self.compact_at_tokens >= self.context_tokens {
      bail!("compact_at_tokens must be greater than zero and below context_tokens");
    }
    if self.preserve_messages < 2 {
      bail!("preserve_messages must be at least two");
    }
    if self.memory.backend != MemoryBackend::Off && self.memory.recall_limit == 0 {
      bail!("memory.recall_limit must be greater than zero");
    }
    Ok(())
  }
}
