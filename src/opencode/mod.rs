//! Telemetría de OpenCode: lee `opencode.db` (solo lectura) para resolver la sesión
//! activa del espacio, su modelo/tokens/herramientas y las cuentas en uso.
//!
//! Submódulos:
//! - [`model_info`]: normalización de nombres de modelo y límites de contexto.
//! - [`prefix`]: atribución de sesiones a cuentas (prefijos y pools).
//! - [`session`]: consultas a `session_v2` y resolución de sesión por pane.

mod model_info;
mod prefix;
mod session;

pub use model_info::{
    clean_model_name, clean_opencode_terminal_title, estimate_tokens_cost,
    extract_model_name_from_val, is_opencode_terminal_title, resolve_model_context_limit,
    resolve_opencode_context_limit,
};
pub use prefix::{extract_prefix, normalize_model_str, resolve_pool_account_prefixes};
pub use session::{
    DbSessionRecord, has_column, hydrate_session_from_messages, paired_message_and_part_tables,
    resolve_session_for_pane, resolve_session_table_name, session_select_columns, table_exists,
};

use crate::models::{AccountQuota, AgentSession, AttributedChanges, HerdrPane, SubagentInvocation};
use crate::paths::resolve_opencode_db_path;
use rusqlite::{Connection, OpenFlags};
use session::{extract_tool_path, recent_alive_sessions};
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Debug)]
struct MessageStatsCacheEntry {
    time_updated: Option<i64>,
    active_turn_tokens: i64,
    tokens_input: Option<i64>,
    tokens_output: Option<i64>,
    cost: Option<f64>,
    last_turn_cost: f64,
    turn_count: usize,
    tool_total: usize,
    tool_reads: usize,
    tool_writes: usize,
    tool_bash: usize,
    tool_engram: usize,
    attributed_changes: AttributedChanges,
}

static MESSAGE_STATS_CACHE: LazyLock<Mutex<HashMap<String, MessageStatsCacheEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn clear_message_stats_cache() {
    if let Ok(mut guard) = MESSAGE_STATS_CACHE.lock() {
        guard.clear();
    }
}

pub fn apply_api_session_telemetry(
    session: &mut AgentSession,
    target_dir: &str,
    accounts_list: &[AccountQuota],
    payload: &serde_json::Value,
) {
    apply_api_session_with_db(session, target_dir, accounts_list, payload, None);
}

fn apply_api_session_with_db(
    session: &mut AgentSession, target_dir: &str, accounts_list: &[AccountQuota],
    payload: &serde_json::Value, conn: Option<&Connection>,
) {
    let Some(items) = payload.get("data").and_then(serde_json::Value::as_array) else {
        return;
    };
    let norm_target = crate::paths::normalize_path(target_dir);
    let known_prefixes = crate::quotas::sorted_known_prefixes(accounts_list, None);
    let requested_root = session.session_id.as_deref().and_then(|session_id| {
        items.iter().find(|item| {
            item.get("id").and_then(serde_json::Value::as_str) == Some(session_id)
                && item
                    .pointer("/location/directory")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|directory| crate::paths::normalize_path(directory) == norm_target)
        })
    });
    // A pane can point at a child. Follow only its ancestry, never another root.
    let requested_root = requested_root.and_then(|mut item| {
        let mut visited = HashSet::new();
        while let Some(parent_id) = item
            .get("parentID")
            .or_else(|| item.get("parent_id"))
            .and_then(serde_json::Value::as_str)
        {
            if !visited.insert(parent_id) {
                return None;
            }
            item = items.iter().find(|candidate| {
                candidate.get("id").and_then(serde_json::Value::as_str) == Some(parent_id)
                    && candidate
                        .pointer("/location/directory")
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|dir| crate::paths::normalize_path(dir) == norm_target)
            })?;
        }
        Some(item)
    });
    let root = requested_root.or_else(|| {
        items
            .iter()
            .filter(|item| {
                let directory = item
                    .pointer("/location/directory")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                crate::paths::normalize_path(directory) == norm_target
                    && item
                        .get("parentID")
                        .and_then(serde_json::Value::as_str)
                        .is_none()
                    && item
                        .get("parent_id")
                        .and_then(serde_json::Value::as_str)
                        .is_none()
            })
            .max_by_key(|item| {
                item.pointer("/time/updated")
                    .or_else(|| item.pointer("/time/created"))
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(0)
            })
    });
    let Some(root) = root else {
        return;
    };
    let Some(root_id) = root.get("id").and_then(serde_json::Value::as_str) else {
        return;
    };

    let session_changed = session.session_id.as_deref() != Some(root_id);
    if session_changed {
        // A child's cumulative values are never a fallback for its parent.
        session.tokens_input = 0;
        session.tokens_output = 0;
        session.active_turn_tokens = 0;
        session.cost = 0.0;
        if let Some(db) = conn {
            if let Some(record) = session::query_one(db, "WHERE id = ?", [root_id]) {
                record.apply_to(session);
            }
            collect_message_stats(db, root_id, None, session);
        }
    }
    session.session_id = Some(root_id.to_string());
    if let Some(agent) = root.get("agent").and_then(serde_json::Value::as_str) {
        session.agent = agent.to_string();
    }
    let root_provider = root
        .pointer("/model/providerID")
        .or_else(|| root.pointer("/model/provider_id"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let root_model_id = root
        .pointer("/model/id")
        .or_else(|| root.pointer("/model/modelID"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if !root_model_id.is_empty() {
        session.model = qualified_runtime_model(root_provider, root_model_id);
        session.model_short = clean_model_name(&session.model)
            .rsplit('/')
            .next()
            .unwrap_or(&session.model)
            .to_string();
        session.context_limit = resolve_opencode_context_limit(target_dir, &session.model);
        session.local_prefix = extract_prefix(&session.agent, &session.model, &known_prefixes);
    }
    if let Some(api_cost) = root.get("cost").and_then(serde_json::Value::as_f64)
        && (api_cost > 0.0 || session.cost <= 0.0)
    {
        session.cost = api_cost;
    }
    let api_in = root
        .pointer("/tokens/input")
        .and_then(serde_json::Value::as_i64);
    let api_out = root
        .pointer("/tokens/output")
        .and_then(serde_json::Value::as_i64);
    let api_reason = root
        .pointer("/tokens/reasoning")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    let api_cache_read = root
        .pointer("/tokens/cache/read")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    let api_cache_write = root
        .pointer("/tokens/cache/write")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    if let Some(ti) = api_in
        && (session_changed || ti > 0 || session.tokens_input == 0)
    {
        session.tokens_input = ti;
    }
    if let Some(to) = api_out {
        let combined_out = to + api_reason;
        if session_changed
            || session.tokens_output == 0
            || api_reason > 0
            || combined_out > session.tokens_output
        {
            session.tokens_output = combined_out;
        }
    }
    let api_total =
        api_in.unwrap_or(0) + api_out.unwrap_or(0) + api_reason + api_cache_read + api_cache_write;
    if api_total > 0 && (session_changed || session.active_turn_tokens == 0) {
        session.active_turn_tokens = api_total;
    }
    let busy_ts = root.pointer("/time/busy").and_then(serde_json::Value::as_i64);
    let idle_ts = root.pointer("/time/idle").and_then(serde_json::Value::as_i64);
    let archived_ts = root
        .pointer("/time/archived")
        .and_then(serde_json::Value::as_i64);
    if archived_ts.is_some() {
        session.agent_status = "idle".to_string();
    } else if let (Some(b), Some(i)) = (busy_ts, idle_ts) {
        session.agent_status = if b > i { "working" } else { "idle" }.to_string();
    } else if idle_ts.is_some() {
        session.agent_status = "idle".to_string();
    } else if busy_ts.is_some() {
        session.agent_status = "working".to_string();
    }

    session.subagent_invocations.clear();
    for item in items {
        let parent_id = item
            .get("parentID")
            .or_else(|| item.get("parent_id"))
            .and_then(serde_json::Value::as_str);
        if parent_id != Some(root_id) {
            continue;
        }
        let directory = item
            .pointer("/location/directory")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if !directory.is_empty() && crate::paths::normalize_path(directory) != norm_target {
            continue;
        }

        let role = item
            .get("agent")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string();
        let provider = item
            .pointer("/model/providerID")
            .or_else(|| item.pointer("/model/provider_id"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let model_id = item
            .pointer("/model/id")
            .or_else(|| item.pointer("/model/modelID"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let model = qualified_runtime_model(provider, model_id);
        let model_short = clean_model_name(&model)
            .rsplit('/')
            .next()
            .unwrap_or(&model)
            .to_string();
        let local_prefix = extract_prefix(&role, &model, &known_prefixes);
        let started_at = item
            .pointer("/time/created")
            .and_then(serde_json::Value::as_i64);
        let busy_at = item
            .pointer("/time/busy")
            .and_then(serde_json::Value::as_i64);
        let finished_at = item
            .pointer("/time/idle")
            .and_then(serde_json::Value::as_i64)
            .into_iter()
            .chain(
                item.pointer("/time/archived")
                    .and_then(serde_json::Value::as_i64),
            )
            .max()
            .filter(|end| busy_at.is_none_or(|busy| *end >= busy));
        let status = if finished_at.is_some() {
            "idle"
        } else if busy_at.is_some() {
            "working"
        } else {
            "unknown"
        };

        session.subagent_invocations.push(SubagentInvocation {
            session_id: item
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            role,
            model,
            model_short,
            local_prefix,
            status: status.to_string(),
            tokens_input: item
                .pointer("/tokens/input")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0),
            tokens_output: item
                .pointer("/tokens/output")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0),
            cost: item
                .get("cost")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0),
            started_at,
            finished_at,
        });
    }
}

fn qualified_runtime_model(provider: &str, model_id: &str) -> String {
    if provider.eq_ignore_ascii_case("zenwarp") {
        format!(
            "zenwarp/{}",
            model_id.strip_prefix("zenwarp/").unwrap_or(model_id)
        )
    } else if provider.eq_ignore_ascii_case("cliproxy") && model_id.starts_with("zen/") {
        format!("cliproxy/{model_id}")
    } else if provider.is_empty() || model_id.contains('/') {
        model_id.to_string()
    } else {
        format!("{provider}/{model_id}")
    }
}

pub fn read_opencode_session(
    target_dir: &str,
    herdr_panes: &[HerdrPane],
    accounts_list: &[AccountQuota],
    my_pane_id: Option<&str>,
    my_tab_id: Option<&str>,
) -> AgentSession {
    let default_model = "sin-modelo".to_string();
    let default_limit = resolve_model_context_limit(&default_model);
    let mut session = AgentSession {
        provider_name: "opencode".to_string(),
        agent: "orchestrator".to_string(),
        model: default_model,
        model_short: "sin-modelo".to_string(),
        context_limit: default_limit,
        agent_status: "idle".to_string(),
        ..Default::default()
    };

    let db_path = resolve_opencode_db_path();
    if !db_path.exists() {
        return session;
    }

    let conn = match Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(c) => c,
        Err(_) => return session,
    };

    let _ = conn.busy_timeout(std::time::Duration::from_millis(1500));

    let norm_target = crate::paths::normalize_path(target_dir);
    let known_prefixes = crate::quotas::sorted_known_prefixes(accounts_list, Some(""));
    let is_not_self = |p: &HerdrPane| my_pane_id.map(|mp| mp != p.pane_id).unwrap_or(true);
    let is_pi_pane = |p: &HerdrPane| -> bool {
        matches!(
            p.agent.as_deref(),
            Some("pi") | Some("gentle-shell") | Some("gs2")
        ) || p
            .agent_session_id
            .as_deref()
            .is_some_and(|s| s.ends_with(".jsonl"))
    };

    // 1. Recolectar TODAS las cuentas activas desde los panes vivos de Herdr
    for p in herdr_panes {
        if is_pi_pane(p) {
            continue;
        }
        // Solo considerar panes que realmente estén ejecutando OpenCode o pertenezcan al espacio actual
        let is_agent_pane = p.agent_session_id.is_some()
            || p.agent.as_deref() == Some("opencode")
            || p.agent_status.as_deref() == Some("working")
            || p.terminal_title
                .as_deref()
                .is_some_and(is_opencode_terminal_title)
            || (p.cwd.as_deref().map(crate::paths::normalize_path).as_ref() == Some(&norm_target));

        if !is_agent_pane {
            continue;
        }

        if let Some(s) = resolve_session_for_pane(&conn, p) {
            let is_alive = s.time_archived.is_none()
                || (s.time_updated.unwrap_or(0) > s.time_archived.unwrap_or(0))
                || p.agent_status.as_deref() == Some("working")
                || (my_tab_id.is_some() && p.tab_id.as_deref() == my_tab_id);

            if is_alive {
                if let Some(pfx) = extract_prefix(
                    s.agent.as_deref().unwrap_or(""),
                    s.model.as_deref().unwrap_or(""),
                    &known_prefixes,
                ) {
                    session.all_active_prefixes.insert(pfx);
                }

                let model_str = s.model.as_deref().unwrap_or("");
                let pool_prefixes = resolve_pool_account_prefixes(model_str, &known_prefixes);
                for pp in pool_prefixes {
                    session.all_active_prefixes.insert(pp);
                }
            }
        }
    }

    // 2. Determinar el pane / sesión prioritaria para este espacio
    let is_same_cwd = |p: &HerdrPane| -> bool {
        p.cwd.as_deref().map(crate::paths::normalize_path).as_ref() == Some(&norm_target)
    };

    let sibling_pane = my_tab_id.and_then(|tid| {
        herdr_panes.iter().find(|p| {
            p.tab_id.as_deref() == Some(tid)
                && is_not_self(p)
                && !is_pi_pane(p)
                && (p.agent_session_id.is_some()
                    || p.agent.as_deref() == Some("opencode")
                    || is_same_cwd(p))
        })
    });

    // Prioridad para este espacio: panes que pertenezcan exactamente a este cwd (norm_target)
    let cwd_focused = herdr_panes
        .iter()
        .find(|p| is_same_cwd(p) && is_not_self(p) && !is_pi_pane(p) && p.focused);
    let cwd_working = herdr_panes.iter().find(|p| {
        is_same_cwd(p)
            && is_not_self(p)
            && !is_pi_pane(p)
            && p.agent_status.as_deref() == Some("working")
    });
    let cwd_any = herdr_panes
        .iter()
        .find(|p| is_same_cwd(p) && is_not_self(p) && !is_pi_pane(p));

    // Fallback global sólo si ningún pane está en este directorio
    let global_focused = herdr_panes
        .iter()
        .find(|p| is_not_self(p) && !is_pi_pane(p) && p.focused);
    let global_working = herdr_panes.iter().find(|p| {
        is_not_self(p) && !is_pi_pane(p) && p.agent_status.as_deref() == Some("working")
    });

    let primary_pane = sibling_pane
        .or(cwd_focused)
        .or(cwd_working)
        .or(cwd_any)
        .or(global_focused)
        .or(global_working);

    let mut target_session_id: Option<String> = None;
    let mut target_time_updated: Option<i64> = None;
    let mut target_raw_model: Option<String> = None;
    let mut target_raw_agent: Option<String> = None;

    if let Some(pp) = primary_pane {
        if let Some(status) = &pp.agent_status
            && status != "unknown"
        {
            session.agent_status = status.clone();
        }
        if let Some(target_s) = resolve_session_for_pane(&conn, pp) {
            target_session_id = Some(target_s.id.clone());
            target_time_updated = target_s.time_updated;
            target_raw_model = target_s.model.clone();
            target_raw_agent = target_s.agent.clone();
            target_s.apply_to(&mut session);
        }
    }

    // Fallback: si no se encontró sesión a través de los panes, consultar la sesión activa más reciente en DB
    if target_session_id.is_none() {
        let sessions = recent_alive_sessions(&conn);
        // 1) Coincidencia por directorio; 2) si aún no hay, la primera de la lista
        let by_dir = sessions.iter().find(|s| {
            s.directory.as_deref().is_some_and(|d| {
                let d_clean = crate::paths::normalize_path(d);
                d_clean == norm_target
                    || norm_target.ends_with(&format!("/{d_clean}"))
                    || d_clean.ends_with(&format!("/{norm_target}"))
            })
        });
        if let Some(s) = by_dir.or(sessions.first()) {
            target_session_id = Some(s.id.clone());
            target_time_updated = s.time_updated;
            target_raw_model = s.model.clone();
            target_raw_agent = s.agent.clone();
            s.apply_to(&mut session);
        }
    }

    // Prefijo de la cuenta local activa
    let agent_to_check = target_raw_agent.as_deref().unwrap_or(&session.agent);
    let model_to_check = target_raw_model.as_deref().unwrap_or(&session.model);
    if !session.model.is_empty() && session.model != "sin-modelo" {
        session.context_limit = resolve_opencode_context_limit(target_dir, model_to_check);
    }
    if let Some(local_pfx) = extract_prefix(agent_to_check, model_to_check, &known_prefixes) {
        session.local_prefix = Some(local_pfx.clone());
        session.all_active_prefixes.insert(local_pfx);
    }
    for pp in resolve_pool_account_prefixes(model_to_check, &known_prefixes) {
        session.all_active_prefixes.insert(pp);
    }

    // Si encontramos sesión, calcular tokens y herramientas
    if let Some(ref session_id) = target_session_id {
        collect_message_stats(&conn, session_id, target_time_updated, &mut session);
    }

    if let Some(payload) = session::local_fleet(&conn, target_dir, session.session_id.as_deref()) {
        apply_api_session_with_db(&mut session, target_dir, accounts_list, &payload, Some(&conn));
        collect_fleet_tool_stats(&conn, &mut session);
    }

    session
}

// The pane may have supplied a child's counters before the API resolved its root.
// Aggregate counters only; costs, tokens and file attribution are root metrics.
fn collect_fleet_tool_stats(conn: &Connection, session: &mut AgentSession) {
    let Some(root) = session.session_id.as_deref() else { return };
    let mut seen = HashSet::from([root]);
    for child in &session.subagent_invocations {
        if child.session_id.is_empty() || !seen.insert(&child.session_id) { continue; }
        let mut stats = AgentSession { model: child.model.clone(), ..Default::default() };
        collect_message_stats(conn, &child.session_id, None, &mut stats);
        session.tool_total += stats.tool_total;
        session.tool_reads += stats.tool_reads;
        session.tool_writes += stats.tool_writes;
        session.tool_bash += stats.tool_bash;
        session.tool_engram += stats.tool_engram;
    }
}

fn parse_tokens_from_value(val: &serde_json::Value) -> Option<i64> {
    let tokens_obj = val.get("tokens").or_else(|| val.get("usage"))?;
    let inp = tokens_obj
        .get("input")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let outp = tokens_obj
        .get("output")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let reasoning = tokens_obj
        .get("reasoning")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let cache_read = tokens_obj
        .get("cache")
        .and_then(|c| c.get("read"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let cache_write = tokens_obj
        .get("cache")
        .and_then(|c| c.get("write"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let total = inp + outp + reasoning + cache_read + cache_write;
    if total > 0 { Some(total) } else { None }
}

#[derive(Default)]
struct ToolStatsAcc {
    total: usize,
    reads: usize,
    writes: usize,
    bash: usize,
    engram: usize,
    modified_files: HashSet<String>,
}

fn is_tool_type(t: &str) -> bool {
    matches!(
        t.trim().to_ascii_lowercase().as_str(),
        "tool" | "tool-call" | "tool_call" | "tool-invocation" | "tool_use" | "toolcall"
    )
}

fn record_tool_item(tool_name: &str, item: &serde_json::Value, acc: &mut ToolStatsAcc) {
    if tool_name == "execute"
        && let Some(calls) = item.pointer("/state/metadata/toolCalls").and_then(|c| c.as_array())
    {
        let before = acc.total;
        for call in calls {
            if call.get("status").and_then(|s| s.as_str()) == Some("completed")
                && let Some(name) = call.get("tool").and_then(|s| s.as_str())
            {
                record_tool_leaf(name, call, acc);
            }
        }
        if acc.total != before { return; }
    }
    record_tool_leaf(tool_name, item, acc);
}

fn record_tool_leaf(tool_name: &str, item: &serde_json::Value, acc: &mut ToolStatsAcc) {
    if tool_name.trim().is_empty() {
        return;
    }
    acc.total += 1;
    match crate::models::classify_tool_name(tool_name) {
        crate::models::ToolCategory::Engram => acc.engram += 1,
        crate::models::ToolCategory::Read => acc.reads += 1,
        crate::models::ToolCategory::Write => {
            acc.writes += 1;
            if let Some(path_str) = extract_tool_path(item) {
                let norm = path_str.trim().replace('\\', "/");
                let clean = norm.strip_prefix("./").unwrap_or(&norm).trim();
                if !clean.is_empty() {
                    acc.modified_files.insert(clean.to_string());
                }
            }
        }
        crate::models::ToolCategory::Bash => acc.bash += 1,
        crate::models::ToolCategory::Other => {}
    }
}

/// Recorre los mensajes del asistente y partes de la sesión para calcular los tokens del turno
/// activo, el uso de herramientas por categoría y los archivos modificados.
/// Compatible con esquemas legacy (`session_v2` + `session_message` / `session_part`)
/// y esquemas modernos de OpenCode 1.19+ (`session` + `message` / `part`).
/// Si time_updated no ha cambiado, reutiliza el resultado cacheado para evitar queries
/// pesadas y deserialización de JSON repetitiva.
fn collect_message_stats(
    conn: &Connection,
    session_id: &str,
    time_updated: Option<i64>,
    session: &mut AgentSession,
) {
    let session_table = resolve_session_table_name(conn);
    let resolved_time_updated = time_updated.or_else(|| {
        let sql = format!("SELECT time_updated FROM {session_table} WHERE id = ?");
        conn.query_row(&sql, [session_id], |row| row.get(0)).ok()
    });

    if let Some(t_up) = resolved_time_updated
        && let Ok(guard) = MESSAGE_STATS_CACHE.lock()
        && let Some(cached) = guard.get(session_id)
        && cached.time_updated == Some(t_up)
    {
        session.active_turn_tokens = cached.active_turn_tokens;
        if let Some(ti) = cached.tokens_input {
            session.tokens_input = ti;
        }
        if let Some(to) = cached.tokens_output {
            session.tokens_output = to;
        }
        if let Some(c) = cached.cost {
            session.cost = c;
        }
        session.last_turn_cost = cached.last_turn_cost;
        session.turn_count = cached.turn_count;
        session.tool_total = cached.tool_total;
        session.tool_reads = cached.tool_reads;
        session.tool_writes = cached.tool_writes;
        session.tool_bash = cached.tool_bash;
        session.tool_engram = cached.tool_engram;
        session.attributed_changes = cached.attributed_changes.clone();
        return;
    }

    let mut msg_tools = ToolStatsAcc::default();
    let mut part_tools = ToolStatsAcc::default();
    let mut found_active_tokens = false;
    let mut msg_active_tokens: Option<(i64, i64)> = None;
    let mut part_active_tokens: Option<(i64, i64)> = None;
    let mut msg_tokens_in: i64 = 0;
    let mut msg_tokens_out: i64 = 0;
    let mut msg_cost: f64 = 0.0;
    let mut msg_turns: usize = 0;
    let mut msg_last_cost: Option<f64> = None;
    let mut part_tokens_in: i64 = 0;
    let mut part_tokens_out: i64 = 0;
    let mut part_cost: f64 = 0.0;
    let mut part_turns: usize = 0;
    let mut part_last_cost: Option<f64> = None;

    let (msg_table, part_table) = paired_message_and_part_tables(conn, session_table);

    // 1. Consultar tabla de mensajes emparejada con la tabla de sesiones activa
    if let Some(tbl) = msg_table
        && has_column(conn, tbl, "data")
    {
        let (type_filter, sql_filtered_assistant) = if has_column(conn, tbl, "type") {
            ("AND type = 'assistant'", true)
        } else if has_column(conn, tbl, "role") {
            ("AND role = 'assistant'", true)
        } else {
            ("", false)
        };
        let has_tc = has_column(conn, tbl, "time_created");
        let time_expr = if has_tc {
            "COALESCE(time_created, 0)"
        } else {
            "0"
        };
        let order_clause = if has_tc {
            "ORDER BY time_created DESC, rowid DESC"
        } else {
            "ORDER BY rowid DESC"
        };
        let sql = format!(
            "SELECT {time_expr}, data FROM {tbl} WHERE session_id = ? {type_filter} {order_clause}"
        );

        if let Ok(mut msg_stmt) = conn.prepare(&sql)
            && let Ok(msg_rows) = msg_stmt.query_map([session_id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
        {
            for (msg_time, data_raw) in msg_rows.flatten() {
                let Ok(val) = serde_json::from_str::<serde_json::Value>(&data_raw) else {
                    continue;
                };

                if !sql_filtered_assistant
                    && let Some(role) = val
                        .get("role")
                        .or_else(|| val.get("type"))
                        .and_then(|r| r.as_str())
                    && !role.eq_ignore_ascii_case("assistant")
                {
                    continue;
                }

                // Tokens de turno activo y acumulado de sesión desde message.data
                if msg_active_tokens.is_none()
                    && let Some(toks) = parse_tokens_from_value(&val)
                {
                    msg_active_tokens = Some((msg_time, toks));
                }

                let mut turn_cost = val.get("cost").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let mut turn_in = 0;
                let mut turn_out = 0;
                let mut turn_cr = 0;
                let mut turn_cw = 0;

                if let Some(tok_obj) = val.get("tokens").or_else(|| val.get("usage")) {
                    turn_in = tok_obj.get("input").and_then(|v| v.as_i64()).unwrap_or(0);
                    turn_out = tok_obj.get("output").and_then(|v| v.as_i64()).unwrap_or(0)
                        + tok_obj
                            .get("reasoning")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                    turn_cr = tok_obj
                        .get("cache")
                        .and_then(|c| c.get("read"))
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    turn_cw = tok_obj
                        .get("cache")
                        .and_then(|c| c.get("write"))
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);

                    msg_tokens_in += turn_in;
                    msg_tokens_out += turn_out;
                }
                msg_turns += 1;

                if turn_cost <= 0.0 && (turn_in > 0 || turn_out > 0 || turn_cr > 0 || turn_cw > 0) {
                    let msg_model =
                        extract_model_name_from_val(&val).unwrap_or_else(|| session.model.clone());
                    turn_cost =
                        estimate_tokens_cost(&msg_model, turn_in, turn_out, turn_cr, turn_cw);
                }

                if msg_last_cost.is_none() && turn_cost > 0.0 {
                    msg_last_cost = Some(turn_cost);
                }
                msg_cost += turn_cost;

                // Uso de herramientas en contenido estructurado
                let mut msg_had_content_tools = false;
                if let Some(content_arr) = val.get("content").and_then(|c| c.as_array()) {
                    for item in content_arr {
                        let is_tool = item
                            .get("type")
                            .and_then(|t| t.as_str())
                            .is_some_and(is_tool_type)
                            || item
                                .get("tool")
                                .and_then(|t| t.as_str())
                                .is_some_and(|s| !s.trim().is_empty());
                        if is_tool {
                            let tool_name = item
                                .get("name")
                                .and_then(|n| n.as_str())
                                .or_else(|| item.get("tool").and_then(|t| t.as_str()))
                                .unwrap_or("");
                            if !tool_name.trim().is_empty() {
                                msg_had_content_tools = true;
                                record_tool_item(tool_name, item, &mut msg_tools);
                            }
                        }
                    }
                }

                // Uso de herramientas en arrays alternativos (solo si content no aportó tool calls)
                if !msg_had_content_tools
                    && let Some(tools_arr) = val
                        .get("tool_calls")
                        .or_else(|| val.get("tools"))
                        .and_then(|t| t.as_array())
                {
                    for item in tools_arr {
                        let tool_name = item
                            .get("function")
                            .and_then(|f| f.get("name"))
                            .and_then(|n| n.as_str())
                            .or_else(|| item.get("name").and_then(|n| n.as_str()))
                            .or_else(|| item.get("tool").and_then(|t| t.as_str()))
                            .unwrap_or("");
                        record_tool_item(tool_name, item, &mut msg_tools);
                    }
                }
            }
        }
    }

    // 2. Consultar tabla de partes emparejada (`part` o `session_part`), ordenada de más reciente a más antigua
    if let Some(ptbl) = part_table
        && has_column(conn, ptbl, "data")
    {
        let type_expr = if has_column(conn, ptbl, "type") {
            "type"
        } else {
            "'unknown' AS type"
        };
        let type_filter = if has_column(conn, ptbl, "type") {
            "AND type IN ('tool', 'tool-call', 'tool_call', 'tool-invocation', 'tool_use', 'toolCall', 'step-finish', 'finish', 'tokens')"
        } else {
            ""
        };
        let has_tc = has_column(conn, ptbl, "time_created");
        let time_expr = if has_tc {
            "COALESCE(time_created, 0)"
        } else {
            "0"
        };
        let order_clause = if has_tc {
            "ORDER BY time_created DESC, rowid DESC"
        } else {
            "ORDER BY rowid DESC"
        };
        let psql = format!(
            "SELECT {type_expr}, {time_expr}, data FROM {ptbl} WHERE session_id = ? {type_filter} {order_clause}"
        );

        if let Ok(mut part_stmt) = conn.prepare(&psql)
            && let Ok(part_rows) = part_stmt.query_map([session_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
        {
            for (part_type, part_time, data_raw) in part_rows.flatten() {
                let Ok(val) = serde_json::from_str::<serde_json::Value>(&data_raw) else {
                    continue;
                };
                let effective_type = if part_type == "unknown" {
                    val.get("type").and_then(|t| t.as_str()).unwrap_or("")
                } else {
                    part_type.as_str()
                };

                let is_step_tokens = effective_type == "step-finish"
                    || effective_type == "finish"
                    || effective_type == "tokens"
                    || val.get("tokens").is_some()
                    || val.get("usage").is_some();

                if is_step_tokens {
                    if part_active_tokens.is_none()
                        && let Some(toks) = parse_tokens_from_value(&val)
                    {
                        part_active_tokens = Some((part_time, toks));
                    }
                    let mut turn_cost = val.get("cost").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let mut turn_in = 0;
                    let mut turn_out = 0;
                    let mut turn_cr = 0;
                    let mut turn_cw = 0;

                    if let Some(tok_obj) = val.get("tokens").or_else(|| val.get("usage")) {
                        turn_in = tok_obj.get("input").and_then(|v| v.as_i64()).unwrap_or(0);
                        turn_out = tok_obj.get("output").and_then(|v| v.as_i64()).unwrap_or(0)
                            + tok_obj
                                .get("reasoning")
                                .and_then(|v| v.as_i64())
                                .unwrap_or(0);
                        turn_cr = tok_obj
                            .get("cache")
                            .and_then(|c| c.get("read"))
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        turn_cw = tok_obj
                            .get("cache")
                            .and_then(|c| c.get("write"))
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);

                        part_tokens_in += turn_in;
                        part_tokens_out += turn_out;
                    }
                    part_turns += 1;

                    if turn_cost <= 0.0
                        && (turn_in > 0 || turn_out > 0 || turn_cr > 0 || turn_cw > 0)
                    {
                        let part_model = extract_model_name_from_val(&val)
                            .unwrap_or_else(|| session.model.clone());
                        turn_cost =
                            estimate_tokens_cost(&part_model, turn_in, turn_out, turn_cr, turn_cw);
                    }

                    if part_last_cost.is_none() && turn_cost > 0.0 {
                        part_last_cost = Some(turn_cost);
                    }
                    part_cost += turn_cost;
                }

                if is_tool_type(effective_type)
                    || (!is_step_tokens
                        && val
                            .get("tool")
                            .and_then(|t| t.as_str())
                            .is_some_and(|s| !s.trim().is_empty()))
                {
                    let tool_name = val
                        .get("name")
                        .and_then(|n| n.as_str())
                        .or_else(|| val.get("tool").and_then(|t| t.as_str()))
                        .unwrap_or("");
                    record_tool_item(tool_name, &val, &mut part_tools);
                }
            }
        }
    }

    // 3. Hidratar acumulado de sesión y costo si la tabla `session` no tenía columnas dedicadas o cost era 0.0
    let resolved_active = match (msg_active_tokens, part_active_tokens) {
        (Some((mt, m_toks)), Some((pt, p_toks))) => {
            if pt > mt {
                Some(p_toks)
            } else {
                Some(m_toks)
            }
        }
        (Some((_, m_toks)), None) => Some(m_toks),
        (None, Some((_, p_toks))) => Some(p_toks),
        (None, None) => None,
    };
    if let Some(toks) = resolved_active {
        session.active_turn_tokens = toks;
        found_active_tokens = true;
    }

    let mut cached_ti = None;
    let mut cached_to = None;
    let mut cached_cost = None;
    if session.tokens_input == 0 && session.tokens_output == 0 {
        let (ti, to) = if msg_tokens_in > 0 || msg_tokens_out > 0 {
            (msg_tokens_in, msg_tokens_out)
        } else {
            (part_tokens_in, part_tokens_out)
        };
        if ti > 0 || to > 0 {
            session.tokens_input = ti;
            session.tokens_output = to;
            cached_ti = Some(ti);
            cached_to = Some(to);
        }
    }

    if session.cost == 0.0 {
        let resolved_cost = if msg_cost > 0.0 { msg_cost } else { part_cost };
        if resolved_cost > 0.0 {
            session.cost = resolved_cost;
            cached_cost = Some(resolved_cost);
        } else if session.tokens_input > 0 || session.tokens_output > 0 {
            let fallback_cost = estimate_tokens_cost(
                &session.model,
                session.tokens_input,
                session.tokens_output,
                0,
                0,
            );
            if fallback_cost > 0.0 {
                session.cost = fallback_cost;
                cached_cost = Some(fallback_cost);
            }
        }
    }

    session.turn_count = if msg_turns > 0 {
        msg_turns
    } else if part_turns > 0 {
        part_turns
    } else if session.tokens_input > 0 || session.tokens_output > 0 {
        1
    } else {
        0
    };

    session.last_turn_cost = msg_last_cost.or(part_last_cost).unwrap_or(0.0);
    if session.last_turn_cost == 0.0 && session.turn_count > 0 && session.cost > 0.0 {
        session.last_turn_cost = session.cost / (session.turn_count as f64);
    }

    // 4. Fallback de tokens de turno: si las tablas de mensajes/partes no proveyeron el desglose,
    // utilizar el acumulado persistido directamente en el registro de sesión de OpenCode
    if (!found_active_tokens || session.active_turn_tokens == 0)
        && (session.tokens_input > 0 || session.tokens_output > 0)
    {
        session.active_turn_tokens = session.tokens_input + session.tokens_output;
    }

    let chosen_tools = if part_tools.total > 0 {
        part_tools
    } else {
        msg_tools
    };
    session.tool_total = chosen_tools.total;
    session.tool_reads = chosen_tools.reads;
    session.tool_writes = chosen_tools.writes;
    session.tool_bash = chosen_tools.bash;
    session.tool_engram = chosen_tools.engram;
    session.attributed_changes = AttributedChanges {
        files_count: chosen_tools.modified_files.len(),
        additions: 0,
    };

    if let Ok(mut guard) = MESSAGE_STATS_CACHE.lock() {
        if guard.len() >= 64 {
            guard.clear();
        }
        guard.insert(
            session_id.to_string(),
            MessageStatsCacheEntry {
                time_updated: resolved_time_updated,
                active_turn_tokens: session.active_turn_tokens,
                tokens_input: cached_ti,
                tokens_output: cached_to,
                cost: cached_cost,
                last_turn_cost: session.last_turn_cost,
                turn_count: session.turn_count,
                tool_total: session.tool_total,
                tool_reads: session.tool_reads,
                tool_writes: session.tool_writes,
                tool_bash: session.tool_bash,
                tool_engram: session.tool_engram,
                attributed_changes: session.attributed_changes.clone(),
            },
        );
    }
}

#[cfg(test)]
mod fleet_tests {

    #[test]
    fn fleet_tools_follow_selected_root_without_counting_foreign_sessions() {
        use super::*;
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE session_message(session_id TEXT, type TEXT, data TEXT);").unwrap();
        for (id, tool) in [("fleet-root", "read"), ("fleet-child", "execute"), ("fleet-other", "bash")] {
            let item = serde_json::json!({"type":"tool", "name":tool, "state":{"metadata":{"toolCalls":[{"tool":"engram.mem_save","status":"completed"}]}}});
            let data = serde_json::json!({"content":[item]});
            conn.execute("INSERT INTO session_message VALUES (?, 'assistant', ?)", rusqlite::params![id, data.to_string()]).unwrap();
        }
        let mut session = AgentSession { session_id: Some("fleet-child".into()), tool_total: 99, tokens_input: 9999, cost: 9.0, ..Default::default() };
        let data = serde_json::json!({"tokens":{"input":25,"output":5},"cost":0.11});
        conn.execute("INSERT INTO session_message VALUES ('fleet-root', 'assistant', ?)", [data.to_string()]).unwrap();
        let payload = serde_json::json!({"data":[
            {"id":"fleet-root","location":{"directory":"D:/fleet"}},
            {"id":"fleet-child","parentID":"fleet-root","location":{"directory":"D:/fleet"}}
        ]});
        apply_api_session_with_db(&mut session, "D:/fleet", &[], &payload, Some(&conn));
        collect_fleet_tool_stats(&conn, &mut session);
        assert_eq!((session.tokens_input, session.tokens_output, session.active_turn_tokens), (25, 5, 30));
        assert!((session.cost - 0.11).abs() < 1e-6);
        assert_eq!((session.tool_total, session.tool_reads, session.tool_engram, session.tool_bash), (2, 1, 1, 0));
    }

}
