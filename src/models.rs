use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HerdrPane {
    pub pane_id: String,
    pub tab_id: Option<String>,
    pub workspace_id: Option<String>,
    pub cwd: Option<String>,
    pub terminal_title: Option<String>,
    pub terminal_title_stripped: Option<String>,
    pub focused: bool,
    pub agent_status: Option<String>,
    pub agent: Option<String>,
    pub agent_session_id: Option<String>,
    #[serde(default)]
    pub tokens: HashMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AttributedChanges {
    pub files_count: usize,
    pub additions: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionTodo {
    pub title: String,
    pub status: String, // "pending" | "in_progress" | "done"
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubagentInvocation {
    pub session_id: String,
    pub role: String,
    pub model: String,
    pub model_short: String,
    pub local_prefix: Option<String>,
    pub status: String,
    pub tokens_input: i64,
    pub tokens_output: i64,
    pub cost: f64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AgentSession {
    pub session_id: Option<String>,
    pub provider_name: String, // "opencode", "pi", "gentle-shell"
    pub agent: String,
    pub model: String,
    pub model_short: String,
    pub thinking_level: Option<String>,
    pub local_prefix: Option<String>,
    pub tokens_input: i64,
    pub tokens_output: i64,
    pub active_turn_tokens: i64,
    pub context_limit: i64,
    pub cost: f64,
    pub last_turn_cost: f64,
    pub turn_count: usize,
    pub tool_reads: usize,
    pub tool_writes: usize,
    pub tool_bash: usize,
    pub tool_engram: usize,
    pub tool_total: usize,
    pub agent_status: String, // "idle" | "working"
    pub all_active_prefixes: HashSet<String>,
    pub subagent_invocations: Vec<SubagentInvocation>,
    pub attributed_changes: AttributedChanges,
    pub todos: Vec<SessionTodo>,
}

impl AgentSession {
    /// Devuelve el costo promedio por turno/petición en dólares ($).
    pub fn avg_turn_cost(&self) -> f64 {
        if self.turn_count > 0 {
            self.cost / self.turn_count as f64
        } else {
            0.0
        }
    }

    /// Devuelve el identificador del modelo activo (`model` si no está vacío, sino `model_short`).
    pub fn effective_model(&self) -> &str {
        if !self.model.is_empty() {
            &self.model
        } else {
            &self.model_short
        }
    }

    pub fn zenwarp_usages(&self) -> Vec<ZenWarpUsage> {
        let mut usages = Vec::new();
        if let (Some(actor_id), Some(route)) = (
            self.session_id.as_deref(),
            normalize_zenwarp_model(self.effective_model()),
        ) {
            usages.push(ZenWarpUsage {
                actor_id: actor_id.to_string(),
                parent_actor_id: None,
                actor_role: self.agent.clone(),
                model_id: route.model_id,
                route: route.route,
                activity_state: self.agent_status.clone(),
                started_at: None,
                finished_at: None,
            });
        }
        usages.extend(self.subagent_invocations.iter().filter_map(|invocation| {
            let route = normalize_zenwarp_model(&invocation.model)?;
            Some(ZenWarpUsage {
                actor_id: invocation.session_id.clone(),
                parent_actor_id: self.session_id.clone(),
                actor_role: invocation.role.clone(),
                model_id: route.model_id,
                route: route.route,
                activity_state: invocation.status.clone(),
                started_at: invocation.started_at,
                finished_at: invocation.finished_at,
            })
        }));
        usages
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZenWarpUsage {
    pub actor_id: String,
    pub parent_actor_id: Option<String>,
    pub actor_role: String,
    pub model_id: String,
    pub route: String,
    pub activity_state: String,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

struct ZenWarpRoute {
    model_id: String,
    route: String,
}

fn normalize_zenwarp_model(model: &str) -> Option<ZenWarpRoute> {
    let model = model.trim();
    let (route, model_id) = if let Some(model_id) = model.strip_prefix("zenwarp/") {
        ("direct", model_id)
    } else {
        let model_id = model.strip_prefix("cliproxy/zen/")?;
        ("cliproxy", model_id)
    };
    if model_id.is_empty() {
        return None;
    }
    Some(ZenWarpRoute {
        model_id: model_id.to_string(),
        route: route.to_string(),
    })
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HandoffSummary {
    pub id: i64,
    pub created_at_epoch: Option<i64>,
    pub relative_time: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EngramTelemetry {
    pub project: String,
    pub online: bool,
    pub daemon_online: bool,
    pub obs_count: usize,
    pub enrolled: bool,
    pub sync_status: Option<String>,
    pub last_handoff: Option<HandoffSummary>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GitFileChange {
    pub path: String,
    pub status_code: String, // "M", "A", "D", "?", "U"
    pub added: usize,
    pub deleted: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GitTelemetry {
    pub branch: String,
    pub head_short: Option<String>,
    pub modified: usize,
    pub untracked: usize,
    pub staged: usize,
    pub lines_added: usize,
    pub lines_deleted: usize,
    pub is_clean: bool,
    pub has_git: bool,
    pub recent_commits: Vec<String>,
    pub ahead_behind: Option<(usize, usize)>,
    pub files: Vec<GitFileChange>,
    pub cross_session_conflicts: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuotaPool {
    pub label: String,
    pub percent: u8,
    pub reset: String,
    pub pace: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AccountQuota {
    pub prefix: String,
    pub auth_file: String,
    pub rem_5h: u8,
    pub reset_5h: String,
    pub rem_wk: u8,
    pub reset_wk: String,
    pub is_critical: bool,
    pub is_warning: bool,
    pub has_error: bool,
    pub error_msg: String,
    pub pools: Vec<QuotaPool>,
}

/// Dónde vive la definición MCP, para que la tarjeta muestre el alcance real
/// antes de permitir un cambio persistente.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum McpScope {
    #[default]
    Project,
    Global,
    Agent,
}

impl McpScope {
    pub fn badge(self) -> &'static str {
        match self {
            McpScope::Project => "proj",
            McpScope::Global => "global",
            McpScope::Agent => "agente",
        }
    }
}

/// Forma de configuración que define el servidor. Determina qué campo gobierna
/// su estado (`disabled` en V2, `enabled` en la forma V1 compatible).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum McpConfigShape {
    /// `mcp.servers.<name>` (OpenCode V2). Campo de control: `disabled`.
    #[default]
    Servers,
    /// `mcp.<name>` (forma V1, aún compatible). Campo de control: `enabled`.
    Legacy,
    /// `mcpServers.<name>` (Pi / Gentle Shell). Sin toggle hasta verificar su semántica.
    AgentHost,
}

impl McpConfigShape {
    /// Campo persistente que controla el estado, o `None` si no está verificado.
    pub fn control_key(self) -> Option<&'static str> {
        match self {
            McpConfigShape::Servers => Some("disabled"),
            McpConfigShape::Legacy => Some("enabled"),
            McpConfigShape::AgentHost => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct McpServer {
    pub name: String,
    pub mcp_type: String, // "local" | "remote"
    pub enabled: bool,
    pub scope: McpScope,
    pub shape: McpConfigShape,
    /// Ruta absoluta del archivo que define este servidor.
    pub source: String,
}

impl McpServer {
    /// Solo se ofrece toggle cuando existe un campo documentado para escribir.
    pub fn toggleable(&self) -> bool {
        self.shape.control_key().is_some() && !self.source.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TreeNode {
    pub name: String,
    pub is_dir: bool,
    pub children: Vec<TreeNode>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectTreeData {
    pub root_path: String,
    pub total_dirs: usize,
    pub total_files: usize,
    pub tree: Vec<TreeNode>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolUpdateProgress {
    pub percent: u8,
    pub stage: String,
    pub spinner_idx: usize,
    pub elapsed_secs: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolVersionInfo {
    pub name: String,
    pub version: Option<String>,
    pub is_installed: bool,
    pub upstream_version: Option<String>,
    pub update_available: bool,
    pub is_updating: bool,
    pub update_progress: Option<ToolUpdateProgress>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EcosystemTelemetry {
    pub tools: Vec<ToolVersionInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OrchestratorStatus {
    Working, // Siendo usado y trabajando (en ejecución activa)
    Idle,    // Pausado / en espera / entre turnos
    #[default]
    Offline, // En desuso / apagado (sin sesión viva)
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SubAgentProfile {
    pub role: String,  // e.g. "worker", "explore", "verify", "jd-judge-a", "review-risk"
    pub model: String, // e.g. "agy2/gemini-3.8-flash-high"
    pub model_short: String, // e.g. "gemini-3.8-flash-high"
    pub prefix: Option<String>, // e.g. "agy2"
    pub thinking: Option<String>, // e.g. "high", "medium"
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OrchestratorProfile {
    pub name: String, // e.g. "fleet-codex", "fleet-tavo", "sdd-orchestrator-agy3"
    #[serde(default)]
    pub display_name: String, // e.g. "tavocodex", "tavoclaude", "sdd-agy3"
    pub model: String, // e.g. "gpt-5.6-sol", "tavoclaude/claude-opus-5-5"
    pub model_short: String, // e.g. "gpt-5.6-sol", "claude-opus-5-5"
    pub prefix: Option<String>, // e.g. "tavocodex", "tavoclaude", "gianniclaude"
    pub thinking: Option<String>, // e.g. "high", "medium"
    pub is_default: bool,
    pub status: OrchestratorStatus,
    pub is_critical: bool, // Evaluado estrictamente con el modelo soberano del orquestador
    pub is_warning: bool,
    pub rem_pct: u8,
    #[serde(default)]
    pub subagents: Vec<SubAgentProfile>,
    #[serde(default)]
    pub recently_finished: bool,
}

impl OrchestratorProfile {
    pub fn display_name(&self) -> &str {
        if !self.display_name.is_empty() {
            &self.display_name
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TelemetrySnapshot {
    pub balances: crate::quotas::balances::Balances,
    pub project_dir: String,
    pub agent_session: AgentSession,
    pub engram: EngramTelemetry,
    pub git: GitTelemetry,
    pub accounts: Vec<AccountQuota>,
    pub orchestrators: Vec<OrchestratorProfile>,
    pub mcps: Vec<McpServer>,
    pub tree: ProjectTreeData,
    pub ecosystem: EcosystemTelemetry,
    pub panes: Vec<HerdrPane>,
    pub my_pane_id: Option<String>,
    pub my_tab_id: Option<String>,
    pub sidebar_name: Option<String>,
    pub theme_name: Option<String>,
    pub is_editing_name: bool,
    pub name_input_buffer: String,
    pub check_updates: bool,
    pub is_editing_balance: bool,
    pub editing_balance_prefix: Option<String>,
    pub balance_input_buffer: String,
    pub sound_mode: crate::sound::SoundMode,
    pub tabbed_view: bool,
    pub config_path: Option<std::path::PathBuf>,
}

impl TelemetrySnapshot {
    pub fn balance(&self, prefix: &str) -> crate::quotas::balances::Balance {
        self.balances
            .get(&prefix.to_ascii_lowercase())
            .or_else(|| self.balances.get(""))
            .copied()
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCategory {
    Engram,
    Read,
    Write,
    Bash,
    Other,
}

pub fn classify_tool_name(raw: &str) -> ToolCategory {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return ToolCategory::Other;
    }

    if lower.contains("engram")
        || lower.starts_with("mem_")
        || lower.contains("_mem_")
        || lower.contains(":mem_")
        || lower.contains("/mem_")
    {
        return ToolCategory::Engram;
    }

    if matches!(
        lower.as_str(),
        "todoread" | "todowrite" | "todo_read" | "todo_write"
    ) || lower.contains("thread")
    {
        return ToolCategory::Other;
    }

    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();

    if tokens
        .iter()
        .any(|t| matches!(*t, "write" | "edit" | "patch" | "multiedit" | "replace"))
    {
        return ToolCategory::Write;
    }

    if lower == "list_dir"
        || tokens
            .iter()
            .any(|t| matches!(*t, "read" | "glob" | "grep" | "find" | "ls" | "rg" | "ripgrep" | "view"))
    {
        return ToolCategory::Read;
    }

    if tokens
        .iter()
        .any(|t| matches!(*t, "bash" | "shell" | "exec" | "cmd" | "command" | "terminal"))
    {
        return ToolCategory::Bash;
    }

    ToolCategory::Other
}
