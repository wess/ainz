#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlashCommand {
  pub name: String,
  pub usage: String,
  pub description: String,
  pub source: String,
}

impl SlashCommand {
  pub fn new(
    name: impl Into<String>,
    usage: impl Into<String>,
    description: impl Into<String>,
    source: impl Into<String>,
  ) -> Self {
    Self {
      name: name.into(),
      usage: usage.into(),
      description: description.into(),
      source: source.into(),
    }
  }

  pub fn completion(&self) -> String {
    if self.usage.contains('<') || self.usage.contains('[') {
      format!("/{} ", self.name)
    } else {
      format!("/{}", self.name)
    }
  }
}

pub fn builtins() -> Vec<SlashCommand> {
  [
    (
      "improve",
      "/improve [on|off|approve]",
      "Enable background improvement or review its latest result",
      "memory",
    ),
    (
      "detach",
      "/detach",
      "Leave this agent running and return to the shell",
      "session",
    ),
    (
      "sessions",
      "/sessions",
      "Search and switch live sessions",
      "session",
    ),
    (
      "attention",
      "/attention",
      "Visit approvals, unseen failures and completions",
      "session",
    ),
    (
      "rename",
      "/rename <NAME>",
      "Name this session for easy reconnection",
      "session",
    ),
    (
      "statusline",
      "/statusline [FIELDS|reset|off]",
      "Choose and order status bar fields",
      "view",
    ),
    (
      "statusbar",
      "/statusbar [FIELDS|reset|off]",
      "Choose and order status bar fields",
      "view",
    ),
    (
      "agent",
      "/agent <N>",
      "Switch to an agent transcript",
      "session",
    ),
    ("agents", "/agents", "Show the subagent roster", "view"),
    ("cancel", "/cancel", "Cancel the active run", "run"),
    (
      "checkout",
      "/checkout <NODE>",
      "Move to a session history node",
      "session",
    ),
    (
      "clear",
      "/clear",
      "Clear the transcript and start a new session",
      "session",
    ),
    (
      "config",
      "/config",
      "Open searchable settings and shortcuts",
      "config",
    ),
    ("exit", "/exit", "Save and exit Ainz", "session"),
    (
      "help",
      "/help",
      "Show commands and keyboard shortcuts",
      "help",
    ),
    (
      "goal",
      "/goal [TEXT|continue|clear]",
      "Keep working toward an objective across turns until it is met",
      "prompt",
    ),
    (
      "lua",
      "/lua [CODE]",
      "Run Lua in your scripts' runtime, or list what they loaded",
      "config",
    ),
    (
      "source",
      "/source",
      "Run init.lua and your plugins again",
      "config",
    ),
    (
      "trust",
      "/trust",
      "Let this workspace's .ainz/init.lua run",
      "config",
    ),
    (
      "header",
      "/header <mascot|NAME|random|builtin>",
      "Preview and remember the empty-screen header",
      "view",
    ),
    ("headers", "/headers", "List custom header artwork", "view"),
    (
      "theme",
      "/theme <NAME|default>",
      "Apply and remember a chat color theme",
      "view",
    ),
    (
      "themes",
      "/themes",
      "List color themes and validation errors",
      "view",
    ),
    (
      "history",
      "/history",
      "List nodes in the current session",
      "session",
    ),
    (
      "import",
      "/import",
      "Import tool servers, skills, and prompts from your other tools",
      "extension",
    ),
    (
      "image",
      "/image <PATH> <PROMPT>",
      "Attach an image to a prompt",
      "prompt",
    ),
    (
      "mcp",
      "/mcp [add|remove]",
      "List or configure MCP servers",
      "extension",
    ),
    (
      "memory",
      "/memory [QUERY]",
      "Recall what has been written down for this workspace",
      "memory",
    ),
    (
      "model",
      "/model",
      "Choose a saved model or automatic routing",
      "config",
    ),
    ("new", "/new", "Start a new session", "session"),
    (
      "permissions",
      "/permissions [MODE]",
      "Show or set ask, auto, or read-only mode",
      "config",
    ),
    (
      "plugins",
      "/plugins",
      "List discovered plugins and approval state",
      "extension",
    ),
    (
      "prompts",
      "/prompts",
      "List discovered prompt templates",
      "extension",
    ),
    (
      "provider",
      "/provider",
      "Configure or switch providers",
      "config",
    ),
    (
      "copy",
      "/copy [N]",
      "Copy the last reply, or the Nth link or code block from its copy row",
      "session",
    ),
    ("quit", "/quit", "Save and exit Ainz", "session"),
    (
      "remember",
      "/remember <TEXT>",
      "Store a durable fact, decision, or correction",
      "memory",
    ),
    (
      "sessions",
      "/sessions",
      "List saved sessions for this workspace",
      "session",
    ),
    (
      "settings",
      "/settings",
      "Open settings: memory, Synapse, permissions, and more",
      "config",
    ),
    (
      "rules",
      "/rules",
      "List the standing permission rules; /rules clear forgets them",
      "config",
    ),
    (
      "inline",
      "/inline",
      "Toggle drawing in the terminal's own scroll instead of full screen",
      "config",
    ),
    (
      "vim",
      "/vim",
      "Toggle vim keys in the prompt: esc for normal mode",
      "config",
    ),
    ("skills", "/skills", "List discovered skills", "extension"),
    (
      "status",
      "/status",
      "Show session, model, permissions, and agents",
      "info",
    ),
    (
      "synapse",
      "/synapse",
      "Show the Synapse integration state",
      "config",
    ),
    (
      "yeet",
      "/yeet",
      "Run wide open: allow every tool call without asking",
      "config",
    ),
    (
      "usage",
      "/usage",
      "Show token usage for the selected agent",
      "info",
    ),
  ]
  .into_iter()
  .map(|(name, usage, description, source)| SlashCommand::new(name, usage, description, source))
  .collect()
}

pub fn matches<'a>(commands: &'a [SlashCommand], input: &str) -> Vec<&'a SlashCommand> {
  let Some(query) = input.strip_prefix('/') else {
    return Vec::new();
  };
  if query.contains(char::is_whitespace) {
    return Vec::new();
  }
  let query = query.to_ascii_lowercase();
  let mut ranked: Vec<_> = commands
    .iter()
    .filter_map(|command| score(command, &query).map(|score| (score, command)))
    .collect();
  ranked.sort_by(|(left_score, left), (right_score, right)| {
    left_score
      .cmp(right_score)
      .then_with(|| left.name.cmp(&right.name))
  });
  ranked.into_iter().map(|(_, command)| command).collect()
}

fn score(command: &SlashCommand, query: &str) -> Option<usize> {
  if query.is_empty() {
    return Some(100);
  }
  let name = command.name.to_ascii_lowercase();
  if name == query {
    return Some(0);
  }
  if name.starts_with(query) {
    return Some(10 + name.len() - query.len());
  }
  if let Some(index) = name.find(query) {
    return Some(30 + index);
  }
  if is_subsequence(query, &name) {
    return Some(50 + name.len());
  }
  let haystack = format!("{} {}", command.usage, command.description).to_ascii_lowercase();
  haystack.find(query).map(|index| 80 + index)
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
  let mut chars = needle.chars();
  let mut next = chars.next();
  for candidate in haystack.chars() {
    if next == Some(candidate) {
      next = chars.next();
      if next.is_none() {
        return true;
      }
    }
  }
  next.is_none()
}
