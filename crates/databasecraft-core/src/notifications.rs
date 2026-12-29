//! Craft App Generalized Notification Bus and CTO Resident Watchdog.
//!
//! Provides proactive operational anomaly detection for 24/7 database operations:
//! - Disk space starvation (database file & WAL growth)
//! - Quiescence violation / high-frequency mutation anomalies on static tables (e.g. `employees`, `roles`)
//! - Integrity degradation & foreign-key orphan buildup
//! - Severity-rated notifications with 1-click remediation actions
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use crate::error::{validate_identifier, DatabaseCraftError};
use crate::history;
use databasecraft_store::{DatabaseStore, DiskUsage, SqlDialect};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Severity levels for Craft ecosystem notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationSeverity {
    Info,
    Warning,
    Critical,
    Disaster,
}

impl NotificationSeverity {
    pub fn as_str(&self) -> &'static str {
        match self {
            NotificationSeverity::Info => "info",
            NotificationSeverity::Warning => "warning",
            NotificationSeverity::Critical => "critical",
            NotificationSeverity::Disaster => "disaster",
        }
    }
}

/// Threat category classification for operational notifications.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationCategory {
    DiskStarvation,
    QuiescenceAnomaly,
    IntegrityDegraded,
    PerformanceStall,
    SecurityFence,
    MutationAudit,
}

impl NotificationCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            NotificationCategory::DiskStarvation => "disk_starvation",
            NotificationCategory::QuiescenceAnomaly => "quiescence_anomaly",
            NotificationCategory::IntegrityDegraded => "integrity_degraded",
            NotificationCategory::PerformanceStall => "performance_stall",
            NotificationCategory::SecurityFence => "security_fence",
            NotificationCategory::MutationAudit => "mutation_audit",
        }
    }
}

/// A structured notification emitted onto the Craft Notification Bus.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CraftNotification {
    pub id: String,
    pub timestamp: String,
    pub app: String,
    pub severity: NotificationSeverity,
    pub category: NotificationCategory,
    pub title: String,
    pub message: String,
    pub source_entity: Option<String>,
    pub metrics: Value,
    pub acknowledged: bool,
    pub suggested_action: Option<String>,
}

/// Rule defining expected quiescence for a table (e.g. `employees`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuiescentRule {
    pub table: String,
    pub max_mutations_per_minute: usize,
}

/// Thresholds for disk and storage warnings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiskThreshold {
    pub warn_db_bytes: u64,
    pub critical_db_bytes: u64,
    pub warn_wal_bytes: u64,
    /// Less free space than this on the drive of the database is a warning.
    pub warn_free_bytes: u64,
    /// Less free space than this is a disaster: the next write may fail.
    pub disaster_free_bytes: u64,
}

impl Default for DiskThreshold {
    fn default() -> Self {
        Self {
            warn_db_bytes: 100 * MB,
            critical_db_bytes: 500 * MB,
            warn_wal_bytes: 32 * MB,
            warn_free_bytes: 500 * MB,
            disaster_free_bytes: 50 * MB,
        }
    }
}

const MB: u64 = 1024 * 1024;

/// The alerts that `usage` causes at the limits `t`.
fn disk_alerts(usage: &DiskUsage, t: &DiskThreshold) -> Vec<CraftNotification> {
    let mb = |bytes: u64| format!("{:.1}", bytes as f64 / MB as f64);
    let (timestamp, now_secs) = NotificationBus::current_timestamp();
    let alert = |what: &str, severity, bytes: u64, limit: u64, title, message, action: &str| {
        CraftNotification {
            id: format!("disk-{what}-{now_secs}"),
            timestamp: timestamp.clone(),
            app: "databasecraft".to_string(),
            severity,
            category: NotificationCategory::DiskStarvation,
            title,
            message,
            source_entity: Some(format!("store:{what}")),
            metrics: json!({ "bytes": bytes, "threshold": limit }),
            acknowledged: false,
            suggested_action: Some(action.to_string()),
        }
    };
    let mut alerts = Vec::new();

    if let Some(free) = usage.free_bytes.filter(|f| *f < t.warn_free_bytes) {
        let (severity, limit) = if free < t.disaster_free_bytes {
            (NotificationSeverity::Disaster, t.disaster_free_bytes)
        } else {
            (NotificationSeverity::Warning, t.warn_free_bytes)
        };
        alerts.push(alert(
            "free_space",
            severity,
            free,
            limit,
            format!("Low Disk Space: {} MB Free", mb(free)),
            format!(
                "The drive that holds the database has {} MB free (threshold: {} MB).",
                mb(free),
                mb(limit)
            ),
            "Free up space on this drive or move the database to a larger one.",
        ));
    }
    if usage.db_bytes > t.warn_db_bytes {
        let (severity, limit) = if usage.db_bytes > t.critical_db_bytes {
            (NotificationSeverity::Critical, t.critical_db_bytes)
        } else {
            (NotificationSeverity::Warning, t.warn_db_bytes)
        };
        alerts.push(alert(
            "database_file",
            severity,
            usage.db_bytes,
            limit,
            format!("Large Database File: {} MB", mb(usage.db_bytes)),
            format!(
                "The database file has grown to {} MB (threshold: {} MB).",
                mb(usage.db_bytes),
                mb(limit)
            ),
            "Run VACUUM to give unused space back, or move old data to another file.",
        ));
    }
    if usage.wal_bytes > t.warn_wal_bytes {
        alerts.push(alert(
            "write_ahead_log",
            NotificationSeverity::Warning,
            usage.wal_bytes,
            t.warn_wal_bytes,
            format!("Large Write-Ahead Log: {} MB", mb(usage.wal_bytes)),
            format!(
                "The write-ahead log (WAL) has grown to {} MB (threshold: {} MB).",
                mb(usage.wal_bytes),
                mb(t.warn_wal_bytes)
            ),
            "Close other programs that read this database, then run `PRAGMA wal_checkpoint(TRUNCATE)` in the SQL Console.",
        ));
    }
    alerts
}

/// Configuration for the CTO Watchdog.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchdogConfig {
    pub quiescent_tables: Vec<QuiescentRule>,
    pub disk_thresholds: DiskThreshold,
}

impl Default for WatchdogConfig {
    fn default() -> Self {
        Self {
            quiescent_tables: vec![
                QuiescentRule {
                    table: "employees".to_string(),
                    max_mutations_per_minute: 5,
                },
                QuiescentRule {
                    table: "roles".to_string(),
                    max_mutations_per_minute: 2,
                },
                QuiescentRule {
                    table: "categories".to_string(),
                    max_mutations_per_minute: 10,
                },
                QuiescentRule {
                    table: "system_config".to_string(),
                    max_mutations_per_minute: 1,
                },
            ],
            disk_thresholds: DiskThreshold::default(),
        }
    }
}

/// Internal state tracking mutation timestamps per table for velocity calculation.
#[derive(Debug, Default)]
struct MutationTracker {
    /// Table name -> queue of mutation timestamps (in seconds since epoch)
    history: HashMap<String, VecDeque<u64>>,
}

impl MutationTracker {
    fn record(&mut self, table: &str, now: u64) {
        let entry = self.history.entry(table.to_lowercase()).or_default();
        entry.push_back(now);
        // Retain only timestamps from the last 120 seconds
        while let Some(&first) = entry.front() {
            if now.saturating_sub(first) > 120 {
                entry.pop_front();
            } else {
                break;
            }
        }
    }

    fn count_last_minute(&mut self, table: &str, now: u64) -> usize {
        let entry = self.history.entry(table.to_lowercase()).or_default();
        // Prune older than 120s
        while let Some(&first) = entry.front() {
            if now.saturating_sub(first) > 120 {
                entry.pop_front();
            } else {
                break;
            }
        }
        // Count entries in [now - 60, now]
        entry
            .iter()
            .filter(|&&ts| now.saturating_sub(ts) <= 60)
            .count()
    }
}

/// The Craft Notification Bus and Watchdog engine.
#[derive(Debug, Clone)]
pub struct NotificationBus {
    notifications: Arc<Mutex<VecDeque<CraftNotification>>>,
    config: Arc<Mutex<WatchdogConfig>>,
    tracker: Arc<Mutex<MutationTracker>>,
    max_history: usize,
}

impl Default for NotificationBus {
    fn default() -> Self {
        Self::new(200)
    }
}

impl NotificationBus {
    pub fn new(max_history: usize) -> Self {
        Self {
            notifications: Arc::new(Mutex::new(VecDeque::with_capacity(max_history))),
            config: Arc::new(Mutex::new(WatchdogConfig::default())),
            tracker: Arc::new(Mutex::new(MutationTracker::default())),
            max_history,
        }
    }

    pub(crate) fn current_timestamp() -> (String, u64) {
        let now = SystemTime::now();
        let secs = match now.duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_secs(),
            Err(_) => 0,
        };
        let iso = chrono::DateTime::<chrono::Utc>::from(now)
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        (iso, secs)
    }

    /// Record a mutation event on a table to feed anomaly detection velocity.
    pub fn record_mutation(&self, table: &str) {
        let (_, now_secs) = Self::current_timestamp();
        if let Ok(mut tracker) = self.tracker.lock() {
            tracker.record(table, now_secs);
        }
    }

    /// Push an event onto the bus.
    pub fn emit(&self, notification: CraftNotification) {
        if let Ok(mut notifs) = self.notifications.lock() {
            if notifs.len() >= self.max_history {
                notifs.pop_front();
            }
            notifs.push_back(notification);
        }
    }

    /// Retrieve active notifications, optionally filtered by severity or acknowledgment.
    pub fn list(
        &self,
        severity: Option<NotificationSeverity>,
        unacknowledged_only: bool,
    ) -> Vec<CraftNotification> {
        let Ok(notifs) = self.notifications.lock() else {
            return Vec::new();
        };

        notifs
            .iter()
            .filter(|n| {
                if unacknowledged_only && n.acknowledged {
                    return false;
                }
                if let Some(target_sev) = severity {
                    if n.severity < target_sev {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect()
    }

    /// Acknowledge a notification by ID. Returns true if found and updated.
    pub fn acknowledge(&self, id: &str) -> bool {
        let Ok(mut notifs) = self.notifications.lock() else {
            return false;
        };

        for n in notifs.iter_mut() {
            if n.id == id {
                n.acknowledged = true;
                return true;
            }
        }
        false
    }

    /// Count unacknowledged warnings or critical notifications.
    pub fn unacknowledged_alert_count(&self) -> usize {
        let Ok(notifs) = self.notifications.lock() else {
            return 0;
        };
        notifs
            .iter()
            .filter(|n| !n.acknowledged && n.severity >= NotificationSeverity::Warning)
            .count()
    }

    /// Clear all acknowledged notifications from the ring buffer.
    pub fn clear_acknowledged(&self) {
        if let Ok(mut notifs) = self.notifications.lock() {
            notifs.retain(|n| !n.acknowledged);
        }
    }

    /// Retrieve current watchdog configuration.
    pub fn get_config(&self) -> WatchdogConfig {
        self.config.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// Register a quiescent table rule.
    pub fn register_quiescent_table(
        &self,
        table: &str,
        max_mutations_per_minute: usize,
    ) -> Result<(), DatabaseCraftError> {
        validate_identifier(table)?;
        if let Ok(mut conf) = self.config.lock() {
            conf.quiescent_tables
                .retain(|r| !r.table.eq_ignore_ascii_case(table));
            conf.quiescent_tables.push(QuiescentRule {
                table: table.to_string(),
                max_mutations_per_minute,
            });
        }
        Ok(())
    }

    /// Mutations in the last 60 seconds and the limit, for every watched table.
    pub fn quiescent_stats(&self) -> Value {
        let (_, now_secs) = Self::current_timestamp();
        let rules = self.get_config().quiescent_tables;
        let Ok(mut tracker) = self.tracker.lock() else {
            return Value::Null;
        };
        rules
            .iter()
            .map(|rule| {
                let stats = json!({
                    "mutations_last_minute": tracker.count_last_minute(&rule.table, now_secs),
                    "max_per_minute": rule.max_mutations_per_minute,
                });
                (rule.table.clone(), stats)
            })
            .collect()
    }

    /// Evaluate all operational rules against current database state and emit alerts.
    pub fn evaluate_watchdog(
        &self,
        store: &DatabaseStore,
    ) -> Result<Vec<CraftNotification>, DatabaseCraftError> {
        let (ts, now_secs) = Self::current_timestamp();
        let config = self.get_config();
        let mut new_alerts = Vec::new();

        // 1. Quiescence Anomaly Evaluation
        if let Ok(mut tracker) = self.tracker.lock() {
            for rule in &config.quiescent_tables {
                let actual_rate = tracker.count_last_minute(&rule.table, now_secs);
                if actual_rate > rule.max_mutations_per_minute {
                    let id = format!("quiescence-{}-{}", rule.table, now_secs);
                    let alert = CraftNotification {
                        id,
                        timestamp: ts.clone(),
                        app: "databasecraft".to_string(),
                        severity: if actual_rate > rule.max_mutations_per_minute * 5 {
                            NotificationSeverity::Critical
                        } else {
                            NotificationSeverity::Warning
                        },
                        category: NotificationCategory::QuiescenceAnomaly,
                        title: format!("Quiescence Anomaly on Table '{}'", rule.table),
                        message: format!(
                            "Table '{}' is expected to be quiescent but received {} mutations in the last 60 seconds (threshold: {}/min).",
                            rule.table, actual_rate, rule.max_mutations_per_minute
                        ),
                        source_entity: Some(format!("table:{}", rule.table)),
                        metrics: json!({
                            "table": rule.table,
                            "mutations_last_minute": actual_rate,
                            "threshold": rule.max_mutations_per_minute,
                        }),
                        acknowledged: false,
                        suggested_action: Some("Inspect active write processes or review recent queries in SQL Console.".to_string()),
                    };
                    new_alerts.push(alert);
                }
            }
        }

        // 2. On Dolt servers the commits say who changed a quiescent table, also from
        // other programs. Each commit is reported once.
        let known: Vec<String> = self.list(None, false).into_iter().map(|n| n.id).collect();
        for rule in &config.quiescent_tables {
            for c in history::commits_of_last_day(store, &rule.table)? {
                let text = |k: &str| c[k].as_str().unwrap_or("?");
                let id = format!("commit-{}-{}", rule.table, text("hash"));
                if known.contains(&id) {
                    continue;
                }
                new_alerts.push(CraftNotification {
                    id,
                    timestamp: ts.clone(),
                    app: "databasecraft".to_string(),
                    severity: NotificationSeverity::Warning,
                    category: NotificationCategory::QuiescenceAnomaly,
                    title: format!(
                        "Quiescent Table '{}' Changed by {}",
                        rule.table,
                        text("author")
                    ),
                    message: format!(
                        "Commit {} of {} by {} <{}>: {}",
                        text("hash"),
                        text("date"),
                        text("author"),
                        text("email"),
                        text("message")
                    ),
                    source_entity: Some(format!("table:{}", rule.table)),
                    metrics: json!({ "table": rule.table, "commit": c }),
                    acknowledged: false,
                    suggested_action: Some(
                        "Open the commit in the History view and check its changes.".to_string(),
                    ),
                });
            }
        }

        // Servers check their own storage; the rest is for SQLite files.
        if store.dialect() != SqlDialect::Sqlite {
            for alert in &new_alerts {
                self.emit(alert.clone());
            }
            return Ok(new_alerts);
        }

        // 3. File sizes and free disk space (nothing to measure in memory)
        let usage = store
            .disk_usage()
            .map_err(|e| DatabaseCraftError::Storage(e.to_string()))?;
        if let Some(usage) = usage {
            new_alerts.extend(disk_alerts(&usage, &config.disk_thresholds));
        }

        // 4. Integrity and Foreign-Key Orphan Evaluation
        let diag = store
            .diagnose()
            .map_err(|e| DatabaseCraftError::Storage(e.to_string()))?;

        if !diag.integrity_ok {
            let id = format!("integrity-fail-{}", now_secs);
            let alert = CraftNotification {
                id,
                timestamp: ts.clone(),
                app: "databasecraft".to_string(),
                severity: NotificationSeverity::Disaster,
                category: NotificationCategory::IntegrityDegraded,
                title: "Database B-Tree Integrity Check Failed".to_string(),
                message: format!(
                    "PRAGMA integrity_check failed with {} error message(s). Risk of silent data corruption.",
                    diag.integrity_errors.len()
                ),
                source_entity: Some("store:sqlite".to_string()),
                metrics: json!({
                    "integrity_errors": diag.integrity_errors,
                }),
                acknowledged: false,
                suggested_action: Some("Execute emergency repair: `databasecraft-cli repair --action auto` or salvage clone.".to_string()),
            };
            new_alerts.push(alert);
        } else if !diag.fk_violations.is_empty() {
            let id = format!("fk-orphans-{}", now_secs);
            let alert = CraftNotification {
                id,
                timestamp: ts.clone(),
                app: "databasecraft".to_string(),
                severity: NotificationSeverity::Warning,
                category: NotificationCategory::IntegrityDegraded,
                title: format!("Foreign Key Integrity: {} Orphaned Rows", diag.fk_violations.len()),
                message: format!(
                    "Detected {} orphaned child rows violating active foreign-key constraints.",
                    diag.fk_violations.len()
                ),
                source_entity: Some("store:foreign_keys".to_string()),
                metrics: json!({
                    "orphaned_rows": diag.fk_violations.len(),
                    "violations": diag.fk_violations,
                }),
                acknowledged: false,
                suggested_action: Some("Run `databasecraft-cli repair --action purge_orphans` to restore referential integrity.".to_string()),
            };
            new_alerts.push(alert);
        }

        // Emit all new alerts onto the bus
        for alert in &new_alerts {
            self.emit(alert.clone());
        }

        Ok(new_alerts)
    }
}

/// Global singleton notification bus for in-process access.
static GLOBAL_BUS: std::sync::OnceLock<NotificationBus> = std::sync::OnceLock::new();

/// Access the shared notification bus.
pub fn global_notification_bus() -> &'static NotificationBus {
    GLOBAL_BUS.get_or_init(NotificationBus::default)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Severity and entity of every alert at the default limits.
    fn found(db_mb: u64, wal_mb: u64, free_mb: Option<u64>) -> Vec<(&'static str, String)> {
        let usage = DiskUsage {
            db_bytes: db_mb * MB,
            wal_bytes: wal_mb * MB,
            free_bytes: free_mb.map(|f| f * MB),
        };
        disk_alerts(&usage, &DiskThreshold::default())
            .into_iter()
            .map(|a| (a.severity.as_str(), a.source_entity.unwrap_or_default()))
            .collect()
    }

    #[test]
    fn storage_at_its_limits_raises_no_alert() {
        assert_eq!(found(100, 32, Some(500)), []);
        assert_eq!(found(0, 0, None), [], "unknown free space is no alarm");
    }

    #[test]
    fn little_free_space_warns_and_almost_none_is_a_disaster() {
        let entity = || "store:free_space".to_string();
        assert_eq!(found(1, 0, Some(499)), [("warning", entity())]);
        assert_eq!(found(1, 0, Some(50)), [("warning", entity())]);
        assert_eq!(found(1, 0, Some(49)), [("disaster", entity())]);
        assert_eq!(found(1, 0, Some(0)), [("disaster", entity())]);
    }

    #[test]
    fn a_large_database_file_warns_and_a_huge_one_is_critical() {
        let entity = || "store:database_file".to_string();
        assert_eq!(found(101, 0, None), [("warning", entity())]);
        assert_eq!(found(500, 0, None), [("warning", entity())]);
        assert_eq!(found(501, 0, None), [("critical", entity())]);
    }

    #[test]
    fn every_storage_alert_has_its_own_id() {
        let usage = DiskUsage {
            db_bytes: 600 * MB,
            wal_bytes: 40 * MB,
            free_bytes: Some(MB),
        };
        let alerts = disk_alerts(&usage, &DiskThreshold::default());
        let ids: std::collections::HashSet<_> = alerts.iter().map(|a| &a.id).collect();
        assert_eq!((alerts.len(), ids.len()), (3, 3));
    }
}
