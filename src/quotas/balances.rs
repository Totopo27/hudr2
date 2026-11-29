//! Account references are user readings; projections use only attributable local OpenCode records.
use crate::opencode::{
    estimate_tokens_cost, has_column, paired_message_and_part_tables, resolve_session_table_name,
};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{collections::HashMap, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Balance {
    #[default]
    Unset,
    Confirm,
    Unavailable,
    Estimate {
        reference: f64,
        spent: f64,
        turns: usize,
    },
}

impl Balance {
    pub fn values(self) -> (Option<f64>, Option<f64>, u8, f64) {
        if let Self::Estimate {
            reference, spent, ..
        } = self
        {
            let remaining = (reference - spent).max(0.0);
            (
                Some(reference),
                Some(remaining),
                (100.0 * remaining / reference).clamp(0.0, 100.0) as u8,
                spent,
            )
        } else {
            (None, None, 100, 0.0)
        }
    }
    pub fn notice(self) -> Option<&'static str> {
        match self {
            Self::Confirm => Some("saldo por confirmar"),
            Self::Unavailable => Some("sin datos de uso"),
            _ => None,
        }
    }
}

pub type Balances = HashMap<String, Balance>;

/// Reuse the projection on unrelated refresh events. Never cache a failed query.
pub(crate) fn cached_balances(cfg: &Path, db: &Path) -> Balances {
    use std::{path::PathBuf, sync::Mutex, time::SystemTime};
    type Stamp = (
        PathBuf,
        String,
        PathBuf,
        Option<(SystemTime, u64)>,
        Option<(SystemTime, u64)>,
    );
    static LAST: Mutex<Option<(Stamp, Balances)>> = Mutex::new(None);
    let Ok(text) = crate::paths::read_config_string(cfg) else {
        return Balances::new();
    };
    let stat = |path: &Path| {
        let m = path.metadata().ok()?;
        Some((m.modified().ok()?, m.len()))
    };
    let key = (
        cfg.to_owned(),
        text,
        db.to_owned(),
        stat(db),
        stat(&PathBuf::from(format!("{}-wal", db.display()))),
    );
    if let Ok(guard) = LAST.lock()
        && let Some((old, value)) = guard.as_ref()
        && *old == key
    {
        return value.clone();
    }
    let value = parse_balances(&key.1, db);
    if !value.values().any(|b| matches!(b, Balance::Unavailable))
        && let Ok(mut guard) = LAST.lock()
    {
        *guard = Some((key, value.clone()));
    }
    value
}

/// Reads public accounting fields only, in a single pass across all sessions and accounts.
/// No callers add session/child totals: each stored assistant row is visited only once.
pub fn read_balances(cfg: &Path, db: &Path) -> Balances {
    crate::paths::read_config_string(cfg)
        .ok()
        .map(|text| parse_balances(&text, db))
        .unwrap_or_default()
}

fn parse_balances(text: &str, db: &Path) -> Balances {
    let mut result = Balances::new();
    let Ok(config) = serde_json::from_str::<Value>(text) else {
        return result;
    };
    if config
        .get("api_key_budget")
        .and_then(Value::as_f64)
        .is_some()
    {
        result.insert(String::new(), Balance::Confirm);
    }
    let Some(entries) = config.get("account_budgets").and_then(Value::as_object) else {
        return result;
    };
    let mut since = HashMap::new();
    for (key, entry) in entries {
        let key = key.to_ascii_lowercase();
        let Some(reference) = entry.get("budget").unwrap_or(entry).as_f64() else {
            continue;
        };
        let Some(at) = entry.get("confirmed_at_ms").and_then(Value::as_i64) else {
            result.insert(key, Balance::Confirm);
            continue;
        };
        if entry.get("usage_db").and_then(Value::as_str) != db.to_str()
            || !reference.is_finite()
            || reference < 0.0
        {
            result.insert(key, Balance::Unavailable);
            continue;
        }
        since.insert(key.clone(), at);
        result.insert(
            key,
            Balance::Estimate {
                reference,
                spent: 0.0,
                turns: 0,
            },
        );
    }
    if let Some(min) = since.values().min().copied()
        && collect(db, min, &since, &mut result).is_err()
    {
        for key in since.keys() {
            result.insert(key.clone(), Balance::Unavailable);
        }
    }
    result
}

fn collect(
    db: &Path,
    min: i64,
    since: &HashMap<String, i64>,
    result: &mut Balances,
) -> rusqlite::Result<()> {
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let (table, _) = paired_message_and_part_tables(&conn, resolve_session_table_name(&conn));
    let table = table.ok_or(rusqlite::Error::InvalidQuery)?;
    let role = if has_column(&conn, table, "type") {
        "type"
    } else if has_column(&conn, table, "role") {
        "role"
    } else {
        "json_extract(data,'$.role')"
    };
    // Filter on the SQL timestamp before extracting JSON (which may contain long conversations).
    let updated = if has_column(&conn, table, "time_updated") {
        "coalesce(time_updated,json_extract(data,'$.time.completed'))"
    } else {
        "json_extract(data,'$.time.completed')"
    };
    let mut stmt = conn.prepare(&format!("SELECT
        coalesce(json_extract(data,'$.model.id'),json_extract(data,'$.model.modelID'),json_extract(data,'$.modelID'),json_extract(data,'$.model')),
        coalesce(json_extract(data,'$.model.providerID'),json_extract(data,'$.providerID')),
        json_extract(data,'$.time.completed'), json_extract(data,'$.cost'),
        coalesce(json_extract(data,'$.tokens'),json_extract(data,'$.usage'))
        FROM {table} WHERE {updated} >= ? AND {role}='assistant'"))?;
    let mut rows = stmt.query([min])?;
    while let Some(row) = rows.next()? {
        let Some(model) = row.get::<_, Option<String>>(0)? else {
            continue;
        };
        let is_proxy =
            |p: &str| p.eq_ignore_ascii_case("cliproxy") || p.eq_ignore_ascii_case("cpamc");
        let qualified = model.split_once('/').filter(|(p, _)| is_proxy(p));
        let provider = row.get::<_, Option<String>>(1)?;
        if !provider.as_deref().map_or(qualified.is_some(), is_proxy) {
            continue;
        }
        let route = qualified.map_or(model.as_str(), |(_, rest)| rest);
        let Some((prefix, name)) = route.split_once('/') else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let key = prefix.to_ascii_lowercase();
        let Some(&at) = since.get(&key) else { continue };
        let Some(completed) = row.get::<_, Option<i64>>(2)? else {
            continue;
        };
        if completed <= at {
            continue;
        }
        let Some(Balance::Estimate { spent, turns, .. }) = result.get_mut(&key) else {
            continue;
        };
        let reported = row.get::<_, Option<f64>>(3)?.unwrap_or_default();
        let cost = if reported > 0.0 {
            reported
        } else {
            let Some(t) = row
                .get::<_, Option<String>>(4)?
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            else {
                result.insert(key, Balance::Unavailable);
                continue;
            };
            let n = |v: &Value| v.as_i64().unwrap_or(0);
            estimate_tokens_cost(
                name,
                n(&t["input"]),
                n(&t["output"]) + n(&t["reasoning"]),
                n(&t["cache"]["read"]),
                n(&t["cache"]["write"]),
            )
        };
        *spent += cost;
        *turns += 1;
    }
    Ok(())
}
