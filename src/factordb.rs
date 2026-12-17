use crate::math::{
    self, factorize, lenstra_ecm, pollard_p_minus_1, qs_factor, squfof_factor, BigUint, MathError,
};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_DIGITS: usize = 4096;
pub const MAX_RECORDS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    #[serde(rename = "U")]
    Unit,
    #[serde(rename = "P")]
    Prime,
    #[serde(rename = "PRP")]
    ProbablePrime,
    #[serde(rename = "C")]
    Composite,
    #[serde(rename = "CF")]
    CompositeFactored,
    #[serde(rename = "FF")]
    FullyFactored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactorPower {
    pub factor: String,
    pub exponent: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactorDiscovery {
    pub factor: String,
    pub method: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecordEvent {
    Created {
        status: Status,
        timestamp: u64,
    },
    FactorDiscovered {
        factor: String,
        method: String,
        timestamp: u64,
    },
    StatusChanged {
        from: Status,
        to: Status,
        timestamp: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumberRecord {
    pub n: String,
    pub digits: usize,
    pub status: Status,
    pub known_factors: Vec<FactorPower>,
    pub remaining: Option<String>,
    pub history: Vec<FactorDiscovery>,
    #[serde(default)]
    pub events: Vec<RecordEvent>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LookupResponse {
    pub cached: bool,
    pub omega: usize,
    pub big_omega: u64,
    pub factor_count: usize,
    pub collections: Vec<String>,
    #[serde(flatten)]
    pub record: NumberRecord,
}

impl LookupResponse {
    pub fn from_record(cached: bool, record: NumberRecord) -> Self {
        let omega = record.known_factors.len();
        let big_omega = record.known_factors.iter().map(|f| f.exponent as u64).sum();
        let collections = COLLECTIONS
            .iter()
            .filter(|col| col.entries.iter().any(|(_, n, _)| *n == record.n))
            .map(|col| col.slug.to_string())
            .collect();
        Self {
            cached,
            omega,
            big_omega,
            factor_count: omega,
            collections,
            record,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusResponse {
    pub n: String,
    pub digits: usize,
    pub status: Status,
    pub factor_count: usize,
    pub remaining: Option<String>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryResponse {
    pub n: String,
    pub status: Status,
    pub history: Vec<FactorDiscovery>,
    pub events: Vec<RecordEvent>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MethodStats {
    pub method: String,
    pub factors_found: usize,
    pub records_touched: usize,
    pub largest_factor_digits: usize,
    pub largest_record_digits: usize,
    pub largest_record: String,
    pub ff_completions: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompletionEntry {
    pub n: String,
    pub digits: usize,
    pub from_status: Option<Status>,
    pub to_status: Status,
    pub known_factors: Vec<FactorPower>,
    pub methods: Vec<String>,
    pub completed_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardRecordRef {
    pub n: String,
    pub digits: usize,
    pub status: Status,
}

#[derive(Debug, Clone, Serialize)]
pub struct LargestFactorRef {
    pub factor: String,
    pub digits: usize,
    pub method: String,
    pub n: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardSummary {
    pub stats: StatsResponse,
    pub current_month: String,
    pub completions_this_month: usize,
    pub new_records_this_month: usize,
    pub largest_new_factor: Option<LargestFactorRef>,
    pub recent_completions: Vec<CompletionEntry>,
    pub largest_record: Option<DashboardRecordRef>,
    pub largest_prime: Option<DashboardRecordRef>,
    pub largest_prp: Option<DashboardRecordRef>,
    pub largest_ff: Option<DashboardRecordRef>,
    pub largest_cf: Option<DashboardRecordRef>,
    pub top_method: Option<MethodStats>,
    pub top_ff_method: Option<MethodStats>,
    pub method_leaders: Vec<MethodStats>,
    pub newest_completion: Option<CompletionEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatsResponse {
    pub records: usize,
    pub primes: usize,
    pub probable_primes: usize,
    pub composites: usize,
    pub composite_factored: usize,
    pub fully_factored: usize,
    pub units: usize,
    pub largest_digits: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecentEntry {
    pub n: String,
    pub digits: usize,
    pub status: Status,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphJsonNode {
    pub id: String,
    pub category: String,
    pub kind: String,
    pub title: String,
    pub summary: String,
    pub page_path: String,
    pub graph_path: String,
    pub facts: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphJsonEdge {
    pub from: String,
    pub to: Option<String>,
    pub to_kind: String,
    pub label: String,
    pub href: String,
    pub score: usize,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphJsonTrailStep {
    pub node_id: Option<String>,
    pub kind: String,
    pub label: String,
    pub href: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphJsonTrail {
    pub title: String,
    pub summary: String,
    pub steps: Vec<GraphJsonTrailStep>,
    pub cta_href: String,
    pub cta_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphJsonPathHop {
    pub from: String,
    pub to: String,
    pub to_kind: String,
    pub to_label: String,
    pub to_href: String,
    pub score: usize,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphJsonPath {
    pub from: String,
    pub to: String,
    pub found: bool,
    pub hop_count: usize,
    pub total_score: usize,
    pub hops: Vec<GraphJsonPathHop>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphJsonSummary {
    pub total_catalog_nodes: usize,
    pub returned_nodes: usize,
    pub returned_edges: usize,
    pub category_counts: std::collections::BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphApiResponse {
    pub mode: String,
    pub level: String,
    pub category_filter: Option<String>,
    pub summary: GraphJsonSummary,
    pub active_node: Option<GraphJsonNode>,
    pub nodes: Vec<GraphJsonNode>,
    pub edges: Vec<GraphJsonEdge>,
    pub trails: Vec<GraphJsonTrail>,
    pub path: Option<GraphJsonPath>,
}

pub struct FactorDbStore {
    records: RwLock<HashMap<String, NumberRecord>>,
    snapshot_path: Option<PathBuf>,
    max_records: usize,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn parse_positive_biguint(raw: &str) -> Result<(String, BigUint), MathError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(MathError(
            StatusCode::BAD_REQUEST,
            "Parameter n must not be empty",
        ));
    }
    if trimmed.len() > MAX_DIGITS {
        return Err(MathError(
            StatusCode::BAD_REQUEST,
            "Parameter n exceeds maximum 4096-digit limit",
        ));
    }
    let val = BigUint::from_dec_str(trimmed).map_err(|_| {
        MathError(
            StatusCode::BAD_REQUEST,
            "Parameter n must be a positive decimal integer",
        )
    })?;
    if val.is_zero() {
        return Err(MathError(
            StatusCode::BAD_REQUEST,
            "Parameter n must be greater than 0",
        ));
    }
    Ok((val.to_string(), val))
}

/// Computes a lightweight initial classification without running heavy factorization.
fn classify_initial(n_str: &str, val: &BigUint) -> NumberRecord {
    let digits = n_str.len();
    let ts = now_unix();

    if val.is_one() {
        return NumberRecord {
            n: n_str.to_string(),
            digits,
            status: Status::Unit,
            known_factors: Vec::new(),
            remaining: None,
            history: Vec::new(),
            events: vec![RecordEvent::Created {
                status: Status::Unit,
                timestamp: ts,
            }],
            updated_at: ts,
        };
    }

    match val.classify_primality() {
        Some(true) => NumberRecord {
            n: n_str.to_string(),
            digits,
            status: Status::Prime,
            known_factors: vec![FactorPower {
                factor: n_str.to_string(),
                exponent: 1,
            }],
            remaining: None,
            history: Vec::new(),
            events: vec![RecordEvent::Created {
                status: Status::Prime,
                timestamp: ts,
            }],
            updated_at: ts,
        },
        None => NumberRecord {
            n: n_str.to_string(),
            digits,
            status: Status::ProbablePrime,
            known_factors: vec![FactorPower {
                factor: n_str.to_string(),
                exponent: 1,
            }],
            remaining: None,
            history: Vec::new(),
            events: vec![RecordEvent::Created {
                status: Status::ProbablePrime,
                timestamp: ts,
            }],
            updated_at: ts,
        },
        Some(false) => NumberRecord {
            n: n_str.to_string(),
            digits,
            status: Status::Composite,
            known_factors: Vec::new(),
            remaining: Some(n_str.to_string()),
            history: Vec::new(),
            events: vec![RecordEvent::Created {
                status: Status::Composite,
                timestamp: ts,
            }],
            updated_at: ts,
        },
    }
}

fn add_factor_power(factors: &mut Vec<FactorPower>, factor_str: &str, exp: u32) {
    if let Some(existing) = factors.iter_mut().find(|fp| fp.factor == factor_str) {
        existing.exponent += exp;
    } else {
        factors.push(FactorPower {
            factor: factor_str.to_string(),
            exponent: exp,
        });
    }
    factors.sort_by(|a, b| {
        let ba = BigUint::from_dec_str(&a.factor).unwrap_or_else(|_| BigUint::zero());
        let bb = BigUint::from_dec_str(&b.factor).unwrap_or_else(|_| BigUint::zero());
        ba.cmp(&bb)
    });
}

fn record_discovery(
    history: &mut Vec<FactorDiscovery>,
    events: &mut Vec<RecordEvent>,
    factor_str: &str,
    method: &str,
    ts: u64,
) {
    if !history
        .iter()
        .any(|d| d.factor == factor_str && d.method == method)
    {
        history.push(FactorDiscovery {
            factor: factor_str.to_string(),
            method: method.to_string(),
            timestamp: ts,
        });
        events.push(RecordEvent::FactorDiscovered {
            factor: factor_str.to_string(),
            method: method.to_string(),
            timestamp: ts,
        });
    }
}

/// Applies a discovered factor (not necessarily prime) into `record`, updating `remaining`,
/// `known_factors`, `status`, and `history`. Returns `true` if `remaining` was reduced.
fn apply_factor(
    record: &mut NumberRecord,
    factor_val: &BigUint,
    method: &str,
    ts: u64,
) -> Result<bool, MathError> {
    if factor_val.is_zero() || factor_val.is_one() {
        return Err(MathError(
            StatusCode::BAD_REQUEST,
            "Submitted factor must be greater than 1",
        ));
    }
    let Some(rem_str) = record.remaining.clone() else {
        return Ok(false);
    };
    let mut rem = BigUint::from_dec_str(&rem_str).map_err(|_| {
        MathError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Corrupt remaining cofactor",
        )
    })?;

    if &rem < factor_val {
        return Err(MathError(
            StatusCode::BAD_REQUEST,
            "Submitted factor does not divide remaining cofactor",
        ));
    }

    let mut count = 0u32;
    while let Some((q, r)) = rem.div_rem(factor_val) {
        if !r.is_zero() {
            break;
        }
        rem = q;
        count += 1;
    }

    if count == 0 {
        return Err(MathError(
            StatusCode::BAD_REQUEST,
            "Submitted factor does not divide remaining cofactor",
        ));
    }

    let factor_str = factor_val.to_string();
    // If the submitted factor itself fits in i64 and is composite, split it via factorize()
    if let Some(f_i64) = factor_val.to_i64() {
        if let Ok(prime_parts) = factorize(f_i64) {
            for pf in prime_parts {
                let p_str = pf.prime.to_string();
                add_factor_power(&mut record.known_factors, &p_str, pf.power * count);
                record_discovery(&mut record.history, &mut record.events, &p_str, method, ts);
            }
        } else {
            add_factor_power(&mut record.known_factors, &factor_str, count);
            record_discovery(
                &mut record.history,
                &mut record.events,
                &factor_str,
                method,
                ts,
            );
        }
    } else {
        add_factor_power(&mut record.known_factors, &factor_str, count);
        record_discovery(
            &mut record.history,
            &mut record.events,
            &factor_str,
            method,
            ts,
        );
    }

    finalize_remaining(record, rem, method, ts);
    Ok(true)
}

fn finalize_remaining(record: &mut NumberRecord, rem: BigUint, method: &str, ts: u64) {
    let prev_status = record.status;
    record.updated_at = ts;
    if rem.is_one() {
        record.remaining = None;
        record.status = if record.known_factors.len() == 1 && record.known_factors[0].exponent == 1
        {
            Status::Prime
        } else {
            Status::FullyFactored
        };
        if record.status != prev_status {
            record.events.push(RecordEvent::StatusChanged {
                from: prev_status,
                to: record.status,
                timestamp: ts,
            });
        }
        return;
    }

    let rem_str = rem.to_string();
    match rem.classify_primality() {
        Some(true) => {
            add_factor_power(&mut record.known_factors, &rem_str, 1);
            record_discovery(
                &mut record.history,
                &mut record.events,
                &rem_str,
                method,
                ts,
            );
            record.remaining = None;
            record.status = Status::FullyFactored;
        }
        None => {
            // Probable prime cofactor > 63 bits
            add_factor_power(&mut record.known_factors, &rem_str, 1);
            record_discovery(
                &mut record.history,
                &mut record.events,
                &rem_str,
                method,
                ts,
            );
            record.remaining = None;
            record.status = Status::FullyFactored;
        }
        Some(false) => {
            record.remaining = Some(rem_str);
            record.status = if record.known_factors.is_empty() {
                Status::Composite
            } else {
                Status::CompositeFactored
            };
        }
    }
    if record.status != prev_status {
        record.events.push(RecordEvent::StatusChanged {
            from: prev_status,
            to: record.status,
            timestamp: ts,
        });
    }
}

impl FactorDbStore {
    fn resolve_snapshot_path_with<F>(
        var_lib_dir: &std::path::Path,
        mut get_env: F,
    ) -> Option<PathBuf>
    where
        F: FnMut(&str) -> Option<String>,
    {
        let non_empty = |v: Option<String>| -> Option<PathBuf> {
            v.map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        };
        if let Some(path) = non_empty(get_env("CRYPTO_LAB_FACTORDB_PATH")) {
            return Some(path);
        }
        if var_lib_dir.is_dir() {
            return Some(var_lib_dir.join("factordb.json"));
        }
        if let Some(local_app_data) = non_empty(get_env("LOCALAPPDATA")) {
            return Some(local_app_data.join("crypto-lab").join("factordb.json"));
        }
        if let Some(xdg_data_home) = non_empty(get_env("XDG_DATA_HOME")) {
            return Some(xdg_data_home.join("crypto-lab").join("factordb.json"));
        }
        if let Some(home) = non_empty(get_env("HOME")) {
            return Some(
                home.join(".local")
                    .join("share")
                    .join("crypto-lab")
                    .join("factordb.json"),
            );
        }
        None
    }

    pub fn default_snapshot_path() -> Option<PathBuf> {
        Self::resolve_snapshot_path_with(std::path::Path::new("/var/lib/crypto-lab"), |key| {
            std::env::var(key).ok()
        })
    }

    pub fn new(snapshot_path: Option<PathBuf>, max_records: usize) -> Self {
        let mut initial = HashMap::new();
        if let Some(ref path) = snapshot_path {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(list) = serde_json::from_str::<Vec<NumberRecord>>(&raw) {
                    for rec in list.into_iter().take(max_records) {
                        initial.insert(rec.n.clone(), rec);
                    }
                }
            }
        }
        Self {
            records: RwLock::new(initial),
            snapshot_path,
            max_records,
        }
    }

    fn persist_locked(&self, map: &HashMap<String, NumberRecord>) -> std::io::Result<()> {
        let Some(ref path) = self.snapshot_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut records: Vec<&NumberRecord> = map.values().collect();
        records.sort_by(|a, b| a.n.cmp(&b.n));
        let json = serde_json::to_string_pretty(&records).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    fn insert_bounded(&self, map: &mut HashMap<String, NumberRecord>, rec: NumberRecord) {
        if !map.contains_key(&rec.n) && map.len() >= self.max_records {
            if let Some(oldest_key) = map
                .iter()
                .min_by_key(|(_, r)| r.updated_at)
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest_key);
            }
        }
        map.insert(rec.n.clone(), rec);
        if let Err(err) = self.persist_locked(map) {
            eprintln!("factordb persistence failed: {err}");
        }
    }

    pub fn lookup(&self, raw_n: &str) -> Result<LookupResponse, MathError> {
        let (n_str, val) = parse_positive_biguint(raw_n)?;
        if let Some(rec) = self.records.read().unwrap().get(&n_str).cloned() {
            return Ok(LookupResponse::from_record(true, rec));
        }
        Ok(LookupResponse::from_record(
            false,
            classify_initial(&n_str, &val),
        ))
    }

    pub fn status(&self, raw_n: &str) -> Result<StatusResponse, MathError> {
        let res = self.lookup(raw_n)?;
        Ok(StatusResponse {
            n: res.record.n,
            digits: res.record.digits,
            status: res.record.status,
            factor_count: res.record.known_factors.len(),
            remaining: res.record.remaining,
            updated_at: res.record.updated_at,
        })
    }

    pub fn history(&self, raw_n: &str) -> Result<HistoryResponse, MathError> {
        let res = self.lookup(raw_n)?;
        Ok(HistoryResponse {
            n: res.record.n,
            status: res.record.status,
            history: res.record.history,
            events: res.record.events,
        })
    }

    pub fn methods(&self) -> Vec<MethodStats> {
        struct Acc {
            factors_found: usize,
            records: std::collections::HashSet<String>,
            ff_records: std::collections::HashSet<String>,
            largest_factor_digits: usize,
            largest_record_digits: usize,
            largest_record: String,
        }
        let map = self.records.read().unwrap();
        let mut by_method: HashMap<String, Acc> = HashMap::new();
        for rec in map.values() {
            for h in &rec.history {
                let entry = by_method.entry(h.method.clone()).or_insert_with(|| Acc {
                    factors_found: 0,
                    records: std::collections::HashSet::new(),
                    ff_records: std::collections::HashSet::new(),
                    largest_factor_digits: 0,
                    largest_record_digits: 0,
                    largest_record: String::new(),
                });
                entry.factors_found += 1;
                entry.records.insert(rec.n.clone());
                if rec.status == Status::FullyFactored {
                    entry.ff_records.insert(rec.n.clone());
                }
                if h.factor.len() > entry.largest_factor_digits {
                    entry.largest_factor_digits = h.factor.len();
                }
                if rec.digits > entry.largest_record_digits {
                    entry.largest_record_digits = rec.digits;
                    entry.largest_record = rec.n.clone();
                }
            }
        }
        let mut out: Vec<MethodStats> = by_method
            .into_iter()
            .map(|(method, acc)| MethodStats {
                method,
                factors_found: acc.factors_found,
                records_touched: acc.records.len(),
                largest_factor_digits: acc.largest_factor_digits,
                largest_record_digits: acc.largest_record_digits,
                largest_record: acc.largest_record,
                ff_completions: acc.ff_records.len(),
            })
            .collect();
        out.sort_by(|a, b| {
            b.factors_found
                .cmp(&a.factors_found)
                .then_with(|| b.largest_factor_digits.cmp(&a.largest_factor_digits))
                .then_with(|| a.method.cmp(&b.method))
        });
        out
    }

    pub fn completions(&self, limit: usize) -> Vec<CompletionEntry> {
        let cap = limit.clamp(1, 100);
        let map = self.records.read().unwrap();
        let mut out: Vec<CompletionEntry> = Vec::new();
        for rec in map.values() {
            if rec.status != Status::FullyFactored {
                continue;
            }
            let transition = rec.events.iter().rev().find_map(|ev| match ev {
                RecordEvent::StatusChanged {
                    from,
                    to: Status::FullyFactored,
                    timestamp,
                } => Some((Some(*from), *timestamp)),
                _ => None,
            });
            let (from_status, completed_at) = match transition {
                Some(pair) => pair,
                None if !rec.history.is_empty() => (None, rec.updated_at),
                None => continue,
            };
            let mut methods: Vec<String> = Vec::new();
            for h in &rec.history {
                if !methods.contains(&h.method) {
                    methods.push(h.method.clone());
                }
            }
            out.push(CompletionEntry {
                n: rec.n.clone(),
                digits: rec.digits,
                from_status,
                to_status: Status::FullyFactored,
                known_factors: rec.known_factors.clone(),
                methods,
                completed_at,
            });
        }
        out.sort_by(|a, b| {
            b.completed_at
                .cmp(&a.completed_at)
                .then_with(|| a.n.cmp(&b.n))
        });
        out.truncate(cap);
        out
    }

    pub fn dashboard(&self) -> DashboardSummary {
        let stats = self.stats();
        let methods = self.methods();
        let top_method = methods.first().cloned();
        let top_ff_method = methods
            .iter()
            .max_by(|a, b| {
                a.ff_completions
                    .cmp(&b.ff_completions)
                    .then_with(|| a.factors_found.cmp(&b.factors_found))
            })
            .cloned();
        let method_leaders: Vec<MethodStats> = methods.into_iter().take(5).collect();
        let all_completions = self.completions(100);
        let newest_completion = all_completions.first().cloned();
        let recent_completions: Vec<CompletionEntry> =
            all_completions.iter().take(5).cloned().collect();
        let current_month = format_utc_month(now_unix());
        let completions_this_month = all_completions
            .iter()
            .filter(|c| format_utc_month(c.completed_at) == current_month)
            .count();

        let map = self.records.read().unwrap();
        let new_records_this_month = map
            .values()
            .filter(|r| {
                let created_ts = r
                    .events
                    .iter()
                    .find_map(|ev| match ev {
                        RecordEvent::Created { timestamp, .. } => Some(*timestamp),
                        _ => None,
                    })
                    .unwrap_or(r.updated_at);
                format_utc_month(created_ts) == current_month
            })
            .count();

        let mut largest_new_factor: Option<LargestFactorRef> = None;
        for r in map.values() {
            for h in &r.history {
                if format_utc_month(h.timestamp) != current_month {
                    continue;
                }
                let replace = match &largest_new_factor {
                    None => true,
                    Some(cur) => {
                        h.factor.len() > cur.digits
                            || (h.factor.len() == cur.digits && h.timestamp > cur.timestamp)
                    }
                };
                if replace {
                    largest_new_factor = Some(LargestFactorRef {
                        factor: h.factor.clone(),
                        digits: h.factor.len(),
                        method: h.method.clone(),
                        n: r.n.clone(),
                        timestamp: h.timestamp,
                    });
                }
            }
        }

        let pick_largest = |pred: fn(Status) -> bool| -> Option<DashboardRecordRef> {
            map.values()
                .filter(|r| pred(r.status))
                .max_by(|a, b| a.digits.cmp(&b.digits).then_with(|| a.n.cmp(&b.n)))
                .map(|r| DashboardRecordRef {
                    n: r.n.clone(),
                    digits: r.digits,
                    status: r.status,
                })
        };

        DashboardSummary {
            stats,
            current_month,
            completions_this_month,
            new_records_this_month,
            largest_new_factor,
            recent_completions,
            largest_record: pick_largest(|_| true),
            largest_prime: pick_largest(|s| s == Status::Prime),
            largest_prp: pick_largest(|s| s == Status::ProbablePrime),
            largest_ff: pick_largest(|s| s == Status::FullyFactored),
            largest_cf: pick_largest(|s| s == Status::CompositeFactored),
            top_method,
            top_ff_method,
            method_leaders,
            newest_completion,
        }
    }

    pub fn stats(&self) -> StatsResponse {
        let map = self.records.read().unwrap();
        let mut resp = StatsResponse {
            records: map.len(),
            primes: 0,
            probable_primes: 0,
            composites: 0,
            composite_factored: 0,
            fully_factored: 0,
            units: 0,
            largest_digits: 0,
        };
        for rec in map.values() {
            match rec.status {
                Status::Unit => resp.units += 1,
                Status::Prime => resp.primes += 1,
                Status::ProbablePrime => resp.probable_primes += 1,
                Status::Composite => resp.composites += 1,
                Status::CompositeFactored => resp.composite_factored += 1,
                Status::FullyFactored => resp.fully_factored += 1,
            }
            if rec.digits > resp.largest_digits {
                resp.largest_digits = rec.digits;
            }
        }
        resp
    }

    pub fn recent(&self, limit: usize) -> Vec<RecentEntry> {
        let cap = limit.clamp(1, 100);
        let map = self.records.read().unwrap();
        let mut entries: Vec<RecentEntry> = map
            .values()
            .map(|rec| RecentEntry {
                n: rec.n.clone(),
                digits: rec.digits,
                status: rec.status,
                updated_at: rec.updated_at,
            })
            .collect();
        entries.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.n.cmp(&b.n)));
        entries.truncate(cap);
        entries
    }

    pub fn render_index_html(&self) -> String {
        let stats = self.stats();
        let recent = self.recent(25);
        let mut rows = String::new();
        if recent.is_empty() {
            rows.push_str(
                "<tr><td colspan=\"4\" class=\"muted\">No stored records yet. Look up a number above or submit factors via the API.</td></tr>",
            );
        } else {
            for entry in recent {
                let n_esc = html_escape(&entry.n);
                let n_short = if entry.n.len() > 48 {
                    format!("{}…{}", &entry.n[..22], &entry.n[entry.n.len() - 18..])
                } else {
                    entry.n.clone()
                };
                let n_short_esc = html_escape(&n_short);
                let st = status_label(entry.status);
                let updated = format_utc_date(entry.updated_at);
                rows.push_str(&format!(
                    "<tr><td><a href=\"factordb/{n_esc}\">{n_short_esc}</a></td><td>{}</td><td><span class=\"badge badge-{st}\">{st}</span></td><td>{updated}</td></tr>",
                    entry.digits
                ));
            }
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>FactorDB — crypto-lab</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <h1>FactorDB</h1>
      <p class="muted">Persistent arbitrary-precision factorization knowledge layer</p>
    </div>
    <div style="display:flex;gap:0.5rem;flex-wrap:wrap;">
      <a class="pill" href="factordb/dashboard">Dashboard</a>
      <a class="pill" href="factordb/highlights">Highlights</a>
      <a class="pill" href="factordb/partially-factored">Partially Factored</a>
      <a class="pill" href="factordb/completions">Completions</a>
      <a class="pill" href="factordb/largest">Largest</a>
      <a class="pill" href="factordb/methods">Methods</a>
      <a class="pill" href="factordb/collections">Collections</a>
      <a class="pill" href="factordb/map">Knowledge Map</a>
      <a class="pill" href="factordb/graph">Graph Navigator</a>
      <a class="pill" href="factordb/workspaces">Research Workspaces</a>
      <a class="pill" href="factordb/tracks">Learning Tracks</a>
      <a class="pill" href="factordb/topics">Topics</a>
      <a class="pill" href="factordb/learn">Learn</a>
      <a class="pill" href="factordb/recent">Recent</a>
      <a class="pill" href="factordb/random">Random</a>
      <a class="pill" href="v1/factordb/stats">JSON Stats</a>
    </div>
  </header>
  <form class="lookup-form" onsubmit="var v=this.n.value.trim();if(v){{window.location=(window.location.pathname.endsWith('/factordb')?'factordb/':'')+encodeURIComponent(v);}}return false;">
    <input name="n" type="text" inputmode="numeric" pattern="[0-9]+" placeholder="Enter positive integer n (up to 4096 digits)" required>
    <button type="submit">Lookup</button>
  </form>
  <section class="stats-grid">
    <div class="card"><span class="label">Records</span><strong>{}</strong></div>
    <div class="card"><span class="label">Primes</span><strong>{}</strong></div>
    <div class="card"><span class="label">PRP</span><strong>{}</strong></div>
    <div class="card"><span class="label">Composites</span><strong>{}</strong></div>
    <div class="card"><span class="label">Fully Factored</span><strong>{}</strong></div>
    <div class="card"><span class="label">Largest Digits</span><strong>{}</strong></div>
  </section>
  <section class="panel">
    <h2>Collections</h2>
    <div style="display:flex;gap:0.5rem;flex-wrap:wrap;">
      <a class="pill" href="factordb/collections/mersenne">Mersenne</a>
      <a class="pill" href="factordb/collections/rsa">RSA</a>
      <a class="pill" href="factordb/collections/fermat">Fermat</a>
      <a class="pill" href="factordb/collections/cunningham">Cunningham</a>
    </div>
  </section>
  <section class="panel">
    <h2>Research Workspaces</h2>
    <p class="muted">Bring records, methods, guides, comparisons, and milestones together around one investigation.</p>
    <a class="pill" href="factordb/workspaces">Browse research workspaces</a>
  </section>
  <section class="panel">
    <h2>Adaptive Learning Tracks</h2>
    <p class="muted">Follow prerequisite-aware Foundations, Factorization, and RSA/GNFS tracks that adapt next recommendations to your experience level.</p>
    <a class="pill" href="factordb/tracks">Browse learning tracks</a>
  </section>
  <section class="panel">
    <h2>Recent Records <a class="pill" style="float:right;font-weight:400" href="factordb/recent">All Recent →</a></h2>
    <table>
      <thead><tr><th>Number</th><th>Digits</th><th>Status</th><th>Updated (UTC)</th></tr></thead>
      <tbody>{rows}</tbody>
    </table>
  </section>
</main>
</body>
</html>"#,
            stats.records,
            stats.primes,
            stats.probable_primes,
            stats.composites + stats.composite_factored,
            stats.fully_factored,
            stats.largest_digits
        )
    }

    pub fn random_record_n(&self) -> Option<String> {
        let map = self.records.read().unwrap();
        if map.is_empty() {
            return None;
        }
        let mut keys: Vec<&String> = map.keys().collect();
        keys.sort();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as usize)
            .unwrap_or(0);
        Some(keys[nanos % keys.len()].clone())
    }

    pub fn render_partially_factored_html(&self) -> String {
        let map = self.records.read().unwrap();
        let mut cfs: Vec<&NumberRecord> = map
            .values()
            .filter(|r| r.status == Status::CompositeFactored)
            .collect();
        cfs.sort_by(|a, b| {
            b.digits
                .cmp(&a.digits)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });

        let mut cards = String::new();
        if cfs.is_empty() {
            cards.push_str(
                "<section class=\"panel\"><p class=\"muted\">No partially factored (CF) records yet.</p></section>",
            );
        } else {
            for rec in cfs {
                let n_esc = html_escape(&rec.n);
                let tree = html_escape(&format_factor_tree(rec));
                cards.push_str(&format!(
                    "<section class=\"panel\"><h2><a href=\"{n_esc}\">{n_esc}</a> <span class=\"badge badge-CF\">CF</span> <span class=\"muted\">({} digits)</span></h2><pre class=\"tree\">{tree}</pre></section>",
                    rec.digits
                ));
            }
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Partially Factored (CF) — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Partially Factored (CF)</h1>
    </div>
    <a class="pill" href="largest">Largest</a>
  </header>
  {cards}
</main>
</body>
</html>"#
        )
    }

    pub fn render_largest_html(&self, limit: usize) -> String {
        let cap = limit.clamp(1, 100);
        let map = self.records.read().unwrap();
        let mut list: Vec<&NumberRecord> = map.values().collect();
        list.sort_by(|a, b| {
            b.digits
                .cmp(&a.digits)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
                .then_with(|| a.n.cmp(&b.n))
        });
        list.truncate(cap);

        let mut rows = String::new();
        if list.is_empty() {
            rows.push_str("<tr><td colspan=\"4\" class=\"muted\">No stored records yet.</td></tr>");
        } else {
            for rec in list {
                let n_esc = html_escape(&rec.n);
                let n_short = if rec.n.len() > 48 {
                    format!("{}…{}", &rec.n[..22], &rec.n[rec.n.len() - 18..])
                } else {
                    rec.n.clone()
                };
                let st = status_label(rec.status);
                rows.push_str(&format!(
                    "<tr><td>{}d</td><td><span class=\"badge badge-{st}\">{st}</span></td><td><a href=\"{n_esc}\">{}</a></td><td>{}</td></tr>",
                    rec.digits,
                    html_escape(&n_short),
                    format_utc_date(rec.updated_at)
                ));
            }
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Largest Records — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Largest Records</h1>
    </div>
    <a class="pill" href="partially-factored">Partially Factored</a>
  </header>
  <section class="panel">
    <table>
      <thead><tr><th>Digits</th><th>Status</th><th>Number</th><th>Updated (UTC)</th></tr></thead>
      <tbody>{rows}</tbody>
    </table>
  </section>
</main>
</body>
</html>"#
        )
    }

    pub fn render_method_html(&self, method: &str) -> String {
        let needle = method.trim();
        let needle_esc = html_escape(needle);
        let map = self.records.read().unwrap();
        let mut events: Vec<(&NumberRecord, &FactorDiscovery)> = Vec::new();
        for rec in map.values() {
            for h in &rec.history {
                if h.method.eq_ignore_ascii_case(needle) {
                    events.push((rec, h));
                }
            }
        }
        events.sort_by(|a, b| {
            b.1.timestamp
                .cmp(&a.1.timestamp)
                .then_with(|| a.0.n.cmp(&b.0.n))
        });

        let mut rows = String::new();
        if events.is_empty() {
            rows.push_str(&format!(
                "<tr><td colspan=\"4\" class=\"muted\">No discoveries recorded for method <code>{needle_esc}</code> yet.</td></tr>"
            ));
        } else {
            for (rec, h) in events {
                let n_esc = html_escape(&rec.n);
                let n_short = if rec.n.len() > 36 {
                    format!("{}…{}", &rec.n[..16], &rec.n[rec.n.len() - 14..])
                } else {
                    rec.n.clone()
                };
                let st = status_label(rec.status);
                rows.push_str(&format!(
                    "<tr><td>{}</td><td><a href=\"../{n_esc}\">{}</a></td><td><span class=\"badge badge-{st}\">{st}</span></td><td>{}</td></tr>",
                    format_utc_date(h.timestamp),
                    html_escape(&n_short),
                    html_escape(&h.factor)
                ));
            }
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Method: {needle_esc} — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../../factordb">← FactorDB Index</a>
      <h1>Discoveries via <code>{needle_esc}</code></h1>
    </div>
    <a class="pill" href="../recent">Recent</a>
  </header>
  <section class="panel">
    <table>
      <thead><tr><th>Date (UTC)</th><th>Number</th><th>Status</th><th>Factor Discovered</th></tr></thead>
      <tbody>{rows}</tbody>
    </table>
  </section>
</main>
</body>
</html>"#
        )
    }

    pub fn render_highlights_html(&self) -> String {
        let d = self.dashboard();
        let fmt_ref = |opt: Option<DashboardRecordRef>| -> String {
            match opt {
                Some(r) => {
                    let n_esc = html_escape(&r.n);
                    let n_short = if r.n.len() > 28 {
                        format!("{}…{}", &r.n[..12], &r.n[r.n.len() - 10..])
                    } else {
                        r.n.clone()
                    };
                    let st = status_label(r.status);
                    format!(
                        "<a href=\"{n_esc}\">{}</a> <span class=\"muted\">({}d, <span class=\"badge badge-{st}\">{st}</span>)</span>",
                        html_escape(&n_short),
                        r.digits
                    )
                }
                None => "<span class=\"muted\">none</span>".to_string(),
            }
        };
        let top_method_html = match d.top_method {
            Some(m) => {
                let m_esc = html_escape(&m.method);
                format!(
                    "<a href=\"method/{m_esc}\"><code>{m_esc}</code></a> ({} factors, {} FF completions)",
                    m.factors_found, m.ff_completions
                )
            }
            None => "<span class=\"muted\">none</span>".to_string(),
        };
        let newest_html = match d.newest_completion {
            Some(c) => {
                let n_esc = html_escape(&c.n);
                let n_short = if c.n.len() > 28 {
                    format!("{}…{}", &c.n[..12], &c.n[c.n.len() - 10..])
                } else {
                    c.n.clone()
                };
                format!(
                    "<a href=\"{n_esc}\">{}</a> ({}d, {})",
                    html_escape(&n_short),
                    c.digits,
                    format_utc_date(c.completed_at)
                )
            }
            None => "<span class=\"muted\">none</span>".to_string(),
        };
        let largest_factor_html = match d.largest_new_factor {
            Some(lf) => {
                let f_short = if lf.factor.len() > 32 {
                    format!(
                        "{}…{}",
                        &lf.factor[..14],
                        &lf.factor[lf.factor.len() - 12..]
                    )
                } else {
                    lf.factor.clone()
                };
                let n_esc = html_escape(&lf.n);
                let m_esc = html_escape(&lf.method);
                format!(
                    "<a href=\"{n_esc}\">{}</a> ({}d, <a href=\"method/{m_esc}\"><code>{m_esc}</code></a>)",
                    html_escape(&f_short),
                    lf.digits
                )
            }
            None => "<span class=\"muted\">none</span>".to_string(),
        };

        let mut featured_rows = String::new();
        for (col_slug, label, n_str) in [
            ("rsa", "RSA-129", "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541"),
            ("rsa", "RSA-100", "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139"),
            ("fermat", "F7 (2^128 + 1)", "340282366920938463463374607431768211457"),
            ("fermat", "F6 (2^64 + 1)", "18446744073709551617"),
            ("mersenne", "M127 (2^127 - 1)", "170141183460469231731687303715884105727"),
        ] {
            if let Ok(res) = self.lookup(n_str) {
                let st = status_label(res.record.status);
                featured_rows.push_str(&format!(
                    "<tr><td><strong>{}</strong></td><td><a href=\"{}\">{}d</a></td><td><span class=\"badge badge-{st}\">{st}</span></td><td><a href=\"collections/{col_slug}\">{col_slug}</a></td></tr>",
                    html_escape(label),
                    html_escape(&res.record.n),
                    res.record.digits
                ));
            }
        }

        let mut story_cards = String::new();
        for (title, n_str, role_note) in [
            ("RSA-129", "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541", "Largest FF record"),
            ("F6 (2^64 + 1)", "18446744073709551617", "Classic Fermat / Cunningham factorisation"),
            ("2^96 + 1", "79228162514264337593543950337", "Active CF entry with unresolved cofactor"),
        ] {
            if let Ok(res) = self.lookup(n_str) {
                let st = status_label(res.record.status);
                let n_esc = html_escape(&res.record.n);
                let story = if res.record.events.is_empty() {
                    format!("Status {st}")
                } else {
                    res.record
                        .events
                        .iter()
                        .map(|ev| match ev {
                            RecordEvent::Created { status, .. } => {
                                format!("Created ({})", status_label(*status))
                            }
                            RecordEvent::FactorDiscovered { factor, method, .. } => {
                                let f_short = if factor.len() > 20 {
                                    format!("{}…{}", &factor[..8], &factor[factor.len() - 8..])
                                } else {
                                    factor.clone()
                                };
                                format!("{} found {}", html_escape(method), html_escape(&f_short))
                            }
                            RecordEvent::StatusChanged { from, to, .. } => {
                                format!("{} → {}", status_label(*from), status_label(*to))
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" &rarr; ")
                };
                story_cards.push_str(&format!(
                    "<p><strong><a href=\"{n_esc}\">{}</a></strong> <span class=\"badge badge-{st}\">{st}</span> <span class=\"muted\">({role_note})</span><br><span class=\"mono-wrap\">{story}</span></p>",
                    html_escape(title)
                ));
            }
        }

        let (dyk_cat, dyk_n, dyk_fact) = DID_YOU_KNOW[(now_unix() as usize) % DID_YOU_KNOW.len()];
        let dyk_cat_esc = html_escape(dyk_cat);
        let dyk_fact_esc = html_escape(dyk_fact);
        let dyk_link = format!("<a href=\"{}\">View record →</a>", html_escape(dyk_n));

        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Highlights — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>FactorDB Highlights</h1>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="timeline">Timeline</a>
      <a class="pill" href="compare">Compare</a>
      <a class="pill" href="map">Map</a>
      <a class="pill" href="paths">Paths</a>
      <a class="pill" href="explore/recommend">Recommend</a>
      <a class="pill" href="explore/which-algorithm">Wizard</a>
      <a class="pill" href="guides">Guides</a>
      <a class="pill" href="dashboard">Dashboard</a>
    </div>
  </header>
  <section class="panel">
    <h2>Did You Know? <span class="badge">{dyk_cat_esc}</span></h2>
    <p>{dyk_fact_esc} {dyk_link}</p>
  </section>
  <section class="panel">
    <h2>Records of Note</h2>
    <table>
      <tbody>
        <tr><th>Largest Prime</th><td>{}</td></tr>
        <tr><th>Largest PRP</th><td>{}</td></tr>
        <tr><th>Largest FF</th><td>{}</td></tr>
        <tr><th>Largest CF</th><td>{}</td></tr>
        <tr><th>Newest Completion</th><td>{newest_html}</td></tr>
        <tr><th>Largest Factor This Month</th><td>{largest_factor_html}</td></tr>
        <tr><th>Top Method</th><td>{top_method_html}</td></tr>
      </tbody>
    </table>
  </section>
  <section class="panel">
    <h2>Featured Records</h2>
    <table>
      <thead><tr><th>Label</th><th>Size</th><th>Status</th><th>Collection</th></tr></thead>
      <tbody>{featured_rows}</tbody>
    </table>
  </section>
  <section class="panel">
    <h2>Featured Discovery Stories</h2>
    {story_cards}
  </section>
</main>
</body>
</html>"#,
            fmt_ref(d.largest_prime),
            fmt_ref(d.largest_prp),
            fmt_ref(d.largest_ff),
            fmt_ref(d.largest_cf),
        )
    }

    pub fn render_dashboard_html(&self) -> String {
        let d = self.dashboard();
        let fmt_ref = |opt: Option<DashboardRecordRef>| -> String {
            match opt {
                Some(r) => {
                    let n_esc = html_escape(&r.n);
                    let n_short = if r.n.len() > 28 {
                        format!("{}…{}", &r.n[..12], &r.n[r.n.len() - 10..])
                    } else {
                        r.n.clone()
                    };
                    let st = status_label(r.status);
                    format!(
                        "<a href=\"{n_esc}\">{}</a> <span class=\"muted\">({}d, <span class=\"badge badge-{st}\">{st}</span>)</span>",
                        html_escape(&n_short),
                        r.digits
                    )
                }
                None => "<span class=\"muted\">none</span>".to_string(),
            }
        };
        let top_method_html = match d.top_method {
            Some(m) => {
                let m_esc = html_escape(&m.method);
                format!(
                    "<a href=\"method/{m_esc}\"><code>{m_esc}</code></a> ({} factors)",
                    m.factors_found
                )
            }
            None => "<span class=\"muted\">none</span>".to_string(),
        };
        let top_ff_html = match d.top_ff_method {
            Some(m) => {
                let m_esc = html_escape(&m.method);
                format!(
                    "<a href=\"method/{m_esc}\"><code>{m_esc}</code></a> ({} completions)",
                    m.ff_completions
                )
            }
            None => "<span class=\"muted\">none</span>".to_string(),
        };
        let newest_html = match d.newest_completion {
            Some(c) => {
                let n_esc = html_escape(&c.n);
                let n_short = if c.n.len() > 28 {
                    format!("{}…{}", &c.n[..12], &c.n[c.n.len() - 10..])
                } else {
                    c.n.clone()
                };
                format!(
                    "<a href=\"{n_esc}\">{}</a> ({}d, {})",
                    html_escape(&n_short),
                    c.digits,
                    format_utc_date(c.completed_at)
                )
            }
            None => "<span class=\"muted\">none</span>".to_string(),
        };
        let largest_factor_html = match d.largest_new_factor {
            Some(lf) => {
                let f_short = if lf.factor.len() > 32 {
                    format!(
                        "{}…{}",
                        &lf.factor[..14],
                        &lf.factor[lf.factor.len() - 12..]
                    )
                } else {
                    lf.factor.clone()
                };
                let n_esc = html_escape(&lf.n);
                let m_esc = html_escape(&lf.method);
                format!(
                    "<a href=\"{n_esc}\">{}</a> ({}d, <a href=\"method/{m_esc}\"><code>{m_esc}</code></a>)",
                    html_escape(&f_short),
                    lf.digits
                )
            }
            None => "<span class=\"muted\">none</span>".to_string(),
        };
        let mut recent_ff_rows = String::new();
        if d.recent_completions.is_empty() {
            recent_ff_rows
                .push_str("<tr><td colspan=\"3\" class=\"muted\">No FF completions yet.</td></tr>");
        } else {
            for c in &d.recent_completions {
                let n_esc = html_escape(&c.n);
                let n_short = if c.n.len() > 36 {
                    format!("{}…{}", &c.n[..16], &c.n[c.n.len() - 14..])
                } else {
                    c.n.clone()
                };
                let m_list = c.methods.join(", ");
                recent_ff_rows.push_str(&format!(
                    "<tr><td><a href=\"{n_esc}\">{}</a></td><td>{}d</td><td><code>{}</code></td></tr>",
                    html_escape(&n_short),
                    c.digits,
                    html_escape(&m_list)
                ));
            }
        }
        let mut method_leader_rows = String::new();
        if d.method_leaders.is_empty() {
            method_leader_rows.push_str(
                "<tr><td colspan=\"4\" class=\"muted\">No methods recorded yet.</td></tr>",
            );
        } else {
            for m in &d.method_leaders {
                let m_esc = html_escape(&m.method);
                method_leader_rows.push_str(&format!(
                    "<tr><td><a href=\"method/{m_esc}\"><code>{m_esc}</code></a></td><td>{}</td><td>{}</td><td>{}d</td></tr>",
                    m.factors_found, m.ff_completions, m.largest_factor_digits
                ));
            }
        }

        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Dashboard — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>FactorDB Dashboard</h1>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="timeline">Timeline</a>
      <a class="pill" href="compare">Compare</a>
      <a class="pill" href="../v1/factordb/dashboard">JSON</a>
    </div>
  </header>
  <section class="stats-grid">
    <div class="card"><span class="label">Total Records</span><strong>{}</strong></div>
    <div class="card"><span class="label">Primes</span><strong>{}</strong></div>
    <div class="card"><span class="label">PRP</span><strong>{}</strong></div>
    <div class="card"><span class="label">Partially Factored</span><strong>{}</strong></div>
    <div class="card"><span class="label">Fully Factored</span><strong>{}</strong></div>
    <div class="card"><span class="label">Largest Digits</span><strong>{}</strong></div>
  </section>
  <section class="panel">
    <h2>Global Records</h2>
    <table>
      <tbody>
        <tr><th>Largest Record</th><td>{}</td></tr>
        <tr><th>Largest Prime (P)</th><td>{}</td></tr>
        <tr><th>Largest Probable Prime (PRP)</th><td>{}</td></tr>
        <tr><th>Largest Fully Factored (FF)</th><td>{}</td></tr>
        <tr><th>Largest Partially Factored (CF)</th><td>{}</td></tr>
      </tbody>
    </table>
  </section>
  <section class="panel">
    <h2>Growth This Month ({})</h2>
    <table>
      <tbody>
        <tr><th>New Records This Month</th><td>{}</td></tr>
        <tr><th>Completions This Month</th><td>{}</td></tr>
        <tr><th>Largest New Factor</th><td>{largest_factor_html}</td></tr>
      </tbody>
    </table>
  </section>
  <section class="panel">
    <h2>Highlights</h2>
    <table>
      <tbody>
        <tr><th>Most Successful Method</th><td>{top_method_html}</td></tr>
        <tr><th>Most FF Completions</th><td>{top_ff_html}</td></tr>
        <tr><th>Newest Completion</th><td>{newest_html}</td></tr>
      </tbody>
    </table>
  </section>
  <section class="panel">
    <h2>Method Leaders <a class="pill" style="float:right;font-weight:400" href="methods">Full Leaderboard →</a></h2>
    <table>
      <thead><tr><th>Method</th><th>Factors</th><th>FF Completions</th><th>Largest Factor</th></tr></thead>
      <tbody>{method_leader_rows}</tbody>
    </table>
  </section>
  <section class="panel">
    <h2>Recent FF Completions <a class="pill" style="float:right;font-weight:400" href="completions">All Completions →</a></h2>
    <table>
      <thead><tr><th>Number</th><th>Digits</th><th>Methods</th></tr></thead>
      <tbody>{recent_ff_rows}</tbody>
    </table>
  </section>
</main>
</body>
</html>"#,
            d.stats.records,
            d.stats.primes,
            d.stats.probable_primes,
            d.stats.composite_factored,
            d.stats.fully_factored,
            d.stats.largest_digits,
            fmt_ref(d.largest_record),
            fmt_ref(d.largest_prime),
            fmt_ref(d.largest_prp),
            fmt_ref(d.largest_ff),
            fmt_ref(d.largest_cf),
            html_escape(&d.current_month),
            d.new_records_this_month,
            d.completions_this_month,
        )
    }

    pub fn render_completions_html(&self, limit: usize) -> String {
        let items = self.completions(limit);
        let total_completions = items.len();
        let largest_digits = items.iter().map(|i| i.digits).max().unwrap_or(0);
        let max_factors: u32 = items
            .iter()
            .map(|i| i.known_factors.iter().map(|f| f.exponent).sum())
            .max()
            .unwrap_or(0);
        let mut cards = String::new();
        if items.is_empty() {
            cards.push_str(
                "<section class=\"panel\"><p class=\"muted\">No completed factorizations recorded yet.</p></section>",
            );
        } else {
            let mut current_month = String::new();
            for item in items {
                let month = format_utc_month(item.completed_at);
                if month != current_month {
                    cards.push_str(&format!(
                        "<h2 style=\"margin:1.25rem 0 0.6rem;\">{month}</h2>"
                    ));
                    current_month = month;
                }
                let n_esc = html_escape(&item.n);
                let transition = match item.from_status {
                    Some(from) => {
                        let f = status_label(from);
                        format!("<span class=\"badge badge-{f}\">{f}</span> &rarr; <span class=\"badge badge-FF\">FF</span>")
                    }
                    None => "<span class=\"badge badge-FF\">FF</span>".to_string(),
                };
                let factors_expr = item
                    .known_factors
                    .iter()
                    .map(|fp| {
                        let f_esc = html_escape(&fp.factor);
                        if fp.exponent > 1 {
                            format!("{f_esc}<sup>{}</sup>", fp.exponent)
                        } else {
                            f_esc
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" &times; ");
                let methods_html = if item.methods.is_empty() {
                    "<span class=\"muted\">none</span>".to_string()
                } else {
                    item.methods
                        .iter()
                        .map(|m| {
                            let m_esc = html_escape(m);
                            format!("<a href=\"method/{m_esc}\"><code>{m_esc}</code></a>")
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                cards.push_str(&format!(
                    "<section class=\"panel\"><div class=\"top\" style=\"margin-bottom:0.5rem;\"><div><span class=\"muted\">{}</span><h2><a class=\"mono-wrap\" href=\"{n_esc}\">{n_esc}</a></h2></div><div>{transition}</div></div><p class=\"mono-wrap\"><strong>Factors:</strong> {factors_expr}</p><p><strong>Methods:</strong> {methods_html}</p></section>",
                    format_utc_date(item.completed_at)
                ));
            }
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Recent Completions — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Recent Completions</h1>
    </div>
    <a class="pill" href="../v1/factordb/completions">JSON</a>
  </header>
  <section class="stats-grid">
    <div class="card"><span class="label">Completions Shown</span><strong>{total_completions}</strong></div>
    <div class="card"><span class="label">Largest Completion</span><strong>{largest_digits}d</strong></div>
    <div class="card"><span class="label">Most Factors</span><strong>{max_factors}</strong></div>
  </section>
  {cards}
</main>
</body>
</html>"#
        )
    }

    pub fn render_learn_html(&self) -> String {
        let stats = self.stats();
        struct LessonDef<'a> {
            title: &'a str,
            difficulty: &'a str,
            body: &'a str,
            challenge_prompt: &'a str,
            answer_text: &'a str,
            answer_cmd: Option<&'a str>,
            exercise_cmd: &'a str,
            exercise_hint: Option<&'a str>,
            next_lesson: Option<(&'a str, &'a str)>,
            topic_href: &'a str,
            topic_lbl: &'a str,
            col_href: &'a str,
            col_lbl: &'a str,
            examples: &'a [(&'a str, &'a str)],
        }
        let lessons = [
            LessonDef {
                title: "1. Semiprimes",
                difficulty: "★☆☆☆☆ Introductory",
                body: "A semiprime is a natural number equal to the product of two primes n = p * q. Balancing p and q to be large and roughly equal in size makes factoring n hard—forming the basis of RSA moduli.",
                challenge_prompt: "Factor 8051.",
                answer_text: "8051 = 83 × 97",
                answer_cmd: Some("foxmath lookup 8051 --tree"),
                exercise_cmd: "foxmath lookup 8051 --tree",
                exercise_hint: Some("Factor 8051 into two 2-digit primes and check which method discovered them."),
                next_lesson: Some(("#step-2", "2. Prime Testing")),
                topic_href: "topics/rsa",
                topic_lbl: "RSA Topic",
                col_href: "collections/rsa",
                col_lbl: "RSA Collection",
                examples: &[
                    ("Lab-4d (8051)", "8051"),
                    ("RSA-100", "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139"),
                ],
            },
            LessonDef {
                title: "2. Prime Testing",
                difficulty: "★★☆☆☆ Easy",
                body: "Before attempting factorisation, primality tests distinguish proven primes (P, deterministic Miller-Rabin below 3.3e24), probable primes (PRP above 64 bits), and composites (C).",
                challenge_prompt: "Determine whether 561 is prime.",
                answer_text: "561 is composite. It is the smallest Carmichael number (561 = 3 × 11 × 17).",
                answer_cmd: Some("foxmath isprime 561"),
                exercise_cmd: "foxmath isprime 561",
                exercise_hint: Some("Compare the status of 9999999967 (P) against 170141183460469231731687303715884105727 (PRP), or test 561 directly."),
                next_lesson: Some(("#step-3", "3. Fermat Numbers")),
                topic_href: "topics/mersenne",
                topic_lbl: "Mersenne & Lucas-Lehmer",
                col_href: "highlights",
                col_lbl: "Highlights",
                examples: &[
                    ("9999999967 (P)", "9999999967"),
                    ("M127 (PRP)", "170141183460469231731687303715884105727"),
                ],
            },
            LessonDef {
                title: "3. Fermat Numbers",
                difficulty: "★★☆☆☆ Easy",
                body: "Fermat numbers F_k = 2^(2^k) + 1 grow double-exponentially. F0 through F4 are prime, Euler factored F5 = 641 * 6700417 in 1732, and no prime Fermat number above F4 = 65537 is known.",
                challenge_prompt: "Which famous mathematician discovered a factor of F5?",
                answer_text: "Leonhard Euler. 641 divides F5 = 2^32 + 1.",
                answer_cmd: None,
                exercise_cmd: "foxmath lookup 4294967297 --tree",
                exercise_hint: Some("Read the Historical Notes on F5 to see why Euler's modular divisor theorem ruled out primality."),
                next_lesson: Some(("#step-4", "4. Mersenne Primes")),
                topic_href: "topics/fermat",
                topic_lbl: "Fermat Topic",
                col_href: "collections/fermat",
                col_lbl: "Fermat Collection",
                examples: &[
                    ("F5 (2^32 + 1)", "4294967297"),
                    ("F6 (2^64 + 1)", "18446744073709551617"),
                ],
            },
            LessonDef {
                title: "4. Mersenne Primes",
                difficulty: "★★★☆☆ Intermediate",
                body: "A Mersenne prime has the form M_p = 2^p - 1. Only prime exponents p can yield primes, and by the Euclid-Euler theorem every Mersenne prime corresponds to an even perfect number 2^(p-1)(2^p - 1).",
                challenge_prompt: "Visit the M127 record page. Why is M127 historically significant?",
                answer_text: "M127 was one of the largest known primes of its era and held the prime record for 75 years (Lucas, 1876).",
                answer_cmd: None,
                exercise_cmd: "foxmath lookup 170141183460469231731687303715884105727",
                exercise_hint: Some("Visit the Mersenne collection and compare composite M67 with prime M127."),
                next_lesson: Some(("#step-5", "5. Pollard p - 1")),
                topic_href: "topics/mersenne",
                topic_lbl: "Mersenne Topic",
                col_href: "collections/mersenne",
                col_lbl: "Mersenne Collection",
                examples: &[
                    ("M67 (Cole 1903)", "147573952589676412927"),
                    ("M127 (Lucas 1876)", "170141183460469231731687303715884105727"),
                ],
            },
            LessonDef {
                title: "5. Pollard p - 1",
                difficulty: "★★★☆☆ Intermediate",
                body: "Pollard's p - 1 method detects prime factors p | n whenever p - 1 is B-smooth. Computing a^M mod n for M = lcm(1..B) yields a^M = 1 (mod p), so gcd(a^M - 1, n) exposes p. Lenstra's ECM generalizes this idea to random elliptic curves.",
                challenge_prompt: "Which method completed the factorisation of F6?",
                answer_text: "Pollard p−1. See the Record Story for F6.",
                answer_cmd: None,
                exercise_cmd: "foxmath lookup 18446744073709551617 --tree",
                exercise_hint: Some("Read the Record Story on F6 and identify the discovery method responsible for the factorisation."),
                next_lesson: Some(("#step-6", "6. Quadratic Sieve")),
                topic_href: "topics/pollard-p1",
                topic_lbl: "Pollard p - 1 Topic",
                col_href: "collections/cunningham",
                col_lbl: "Cunningham Collection",
                examples: &[
                    ("F6 (pm1)", "18446744073709551617"),
                    ("M29 (pm1)", "536870911"),
                ],
            },
            LessonDef {
                title: "6. Quadratic Sieve",
                difficulty: "★★★★☆ Advanced",
                body: "The Quadratic Sieve (and MPQS) collects smooth values of (x + ceil(sqrt(n)))^2 - n over a factor base of small primes, then uses linear algebra mod 2 to build a congruence of squares X^2 = Y^2 (mod n).",
                challenge_prompt: "What is the largest factor currently attributed to QS in the Method Leaderboard?",
                answer_text: "The 60-digit factor from RSA-120. Visit Topics → Quadratic Sieve.",
                answer_cmd: None,
                exercise_cmd: "foxmath lookup 1000000000001 --tree",
                exercise_hint: Some("Check the Method Leaderboard Statistics on the QS topic page to see the largest factor found."),
                next_lesson: Some(("#step-7", "7. RSA Challenge Numbers")),
                topic_href: "topics/qs",
                topic_lbl: "Quadratic Sieve Topic",
                col_href: "method/qs",
                col_lbl: "QS Method Page",
                examples: &[
                    ("10^12 + 1", "1000000000001"),
                    ("RSA-100", "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139"),
                ],
            },
            LessonDef {
                title: "7. RSA Challenge Numbers",
                difficulty: "★★★★★ Challenge",
                body: "Published from 1991 onward, the RSA Factoring Challenge benchmarked integer factorisation from 100 digits through 129 digits and beyond—driving MPQS, distributed Internet computation, and the General Number Field Sieve.",
                challenge_prompt: "Compare RSA-100 and RSA-129. Which contains larger prime factors?",
                answer_text: "RSA-129. Its factors are larger because the challenge number itself is larger (129 digits versus 100 digits).",
                answer_cmd: None,
                exercise_cmd: "foxmath lookup 114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541 --tree",
                exercise_hint: Some("Compare RSA-100 (qs) and RSA-129 (mpqs) and inspect their Discovery Timelines."),
                next_lesson: None,
                topic_href: "topics/rsa",
                topic_lbl: "RSA Topic",
                col_href: "collections/rsa",
                col_lbl: "RSA Collection",
                examples: &[
                    ("RSA-110", "35794234179725868774991807832568455403003778024228226193532908190484670252364677411513516111204504060317568667"),
                    ("RSA-129", "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541"),
                ],
            },
        ];

        let mut toc = String::new();
        let mut cards = String::new();
        for (idx, lesson) in lessons.iter().enumerate() {
            let step = idx + 1;
            toc.push_str(&format!(
                "<a class=\"pill\" href=\"#step-{step}\">{}</a> ",
                html_escape(lesson.title)
            ));
            let ex_links: String = lesson
                .examples
                .iter()
                .map(|(lbl, n_str)| {
                    format!(
                        "<a class=\"pill\" href=\"{}\">Featured: {}</a>",
                        html_escape(n_str),
                        html_escape(lbl)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            let completion_footer = match lesson.next_lesson {
                Some((href, lbl)) => format!(
                    "<div class=\"lesson-complete\"><strong>✓ Lesson Complete</strong><span><span class=\"muted\">Next:</span> <a class=\"pill\" href=\"{}\">{} &rarr;</a></span></div>",
                    html_escape(href),
                    html_escape(lbl)
                ),
                None => "<div class=\"lesson-complete\"><div><strong>🎓 Curriculum Complete</strong> <span class=\"muted\">Recommended Exploration:</span></div><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;\"><a class=\"pill\" href=\"learn/advanced\">Advanced Track &rarr;</a><a class=\"pill\" href=\"highlights\">Highlights</a><a class=\"pill\" href=\"dashboard\">Dashboard</a><a class=\"pill\" href=\"methods\">Methods</a><a class=\"pill\" href=\"collections/rsa\">RSA Collection</a><a class=\"pill\" href=\"#where-next\">Featured Records</a></div></div>".to_string(),
            };
            let hint_html = match lesson.exercise_hint {
                Some(hint) => format!(
                    "<p class=\"muted\" style=\"margin:0.25rem 0 0.75rem;\">Hint: {}</p>",
                    html_escape(hint)
                ),
                None => String::new(),
            };
            let answer_cmd_html = match lesson.answer_cmd {
                Some(cmd) => format!(
                    "<p class=\"muted\" style=\"margin:0.4rem 0 0.2rem;\">Try:</p><pre class=\"tree\">{}</pre>",
                    html_escape(cmd)
                ),
                None => String::new(),
            };
            cards.push_str(&format!(
                "<section id=\"step-{step}\" class=\"panel\"><div style=\"display:flex;justify-content:space-between;align-items:center;gap:0.5rem;flex-wrap:wrap;margin-bottom:0.25rem;\"><span class=\"muted\">Lesson {step} of {}</span><span class=\"badge difficulty-badge\">Difficulty: {}</span></div><h2>{}</h2><p>{}</p><div class=\"challenge-box\"><strong>Challenge</strong><p style=\"margin:0.35rem 0 0.5rem;\">{}</p><details class=\"reveal\"><summary>Reveal Answer</summary><div class=\"reveal-body\"><p style=\"margin:0.45rem 0 0;\">{}</p>{answer_cmd_html}</div></details></div><div style=\"border-top:1px solid var(--border);padding-top:0.75rem;margin-top:0.75rem;\"><strong>Try It Yourself</strong><pre class=\"tree\" style=\"margin:0.4rem 0;\">{}</pre>{hint_html}</div><div style=\"display:flex;gap:0.5rem;flex-wrap:wrap;margin-top:0.75rem;\"><a class=\"pill\" href=\"{}\">{}</a><a class=\"pill\" href=\"{}\">{}</a>{ex_links}</div>{completion_footer}</section>",
                lessons.len(),
                html_escape(lesson.difficulty),
                html_escape(lesson.title),
                html_escape(lesson.body),
                html_escape(lesson.challenge_prompt),
                html_escape(lesson.answer_text),
                html_escape(lesson.exercise_cmd),
                html_escape(lesson.topic_href),
                html_escape(lesson.topic_lbl),
                html_escape(lesson.col_href),
                html_escape(lesson.col_lbl),
            ));
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Learn Number Theory — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Learn Number Theory</h1>
      <p class="muted">A 7-step guided path from semiprimes and primality testing to RSA-129</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="learn/advanced">Advanced Track &rarr;</a>
      <a class="pill" href="map">Knowledge Map</a>
      <a class="pill" href="paths">Exploration Paths</a>
      <a class="pill" href="missions">Missions</a>
      <a class="pill" href="explore/which-algorithm">Algorithm Wizard</a>
      <a class="pill" href="guides">Research Guides</a>
      <a class="pill" href="timeline">Timeline</a>
      <a class="pill" href="compare">Compare</a>
      <a class="pill" href="topics">All Topics</a>
    </div>
  </header>
  <section class="stats-grid">
    <div class="card"><span class="label">Lessons</span><strong>{}</strong></div>
    <div class="card"><span class="label">Collections</span><strong>{}</strong></div>
    <div class="card"><span class="label">Stored Records</span><strong>{}</strong></div>
    <div class="card"><span class="label">Path</span><strong>Beginner &rarr; Advanced</strong></div>
  </section>
  <section class="panel">
    <h2>Curriculum</h2>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">{toc}</div>
  </section>
  {cards}
  <section id="where-next" class="panel">
    <h2>Where Next?</h2>
    <p class="muted">Continue exploring the FactorDB knowledge graph across analytics, collections, and featured historical records:</p>
    <p><strong>Explore:</strong>
      <a class="pill" href="learn/advanced">Advanced Track</a>
      <a class="pill" href="timeline">Timeline</a>
      <a class="pill" href="compare">Compare</a>
      <a class="pill" href="highlights">Highlights</a>
      <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="timeline">Timeline</a>
      <a class="pill" href="compare">Compare</a>
      <a class="pill" href="map">Map</a>
      <a class="pill" href="paths">Paths</a>
      <a class="pill" href="explore/recommend">Recommend</a>
      <a class="pill" href="explore/which-algorithm">Wizard</a>
      <a class="pill" href="guides">Guides</a>
      <a class="pill" href="dashboard">Dashboard</a>
    </div>
      <a class="pill" href="collections">Collections</a>
      <a class="pill" href="methods">Methods</a>
      <a class="pill" href="topics">Topics</a>
    </p>
    <p><strong>Recommended Records:</strong>
      <a class="pill" href="114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541">RSA-129</a>
      <a class="pill" href="4294967297">F5</a>
      <a class="pill" href="18446744073709551617">F6</a>
      <a class="pill" href="170141183460469231731687303715884105727">M127</a>
    </p>
  </section>
</main>
</body>
</html>"#,
            lessons.len(),
            COLLECTIONS.len(),
            stats.records
        )
    }

    pub fn render_learn_advanced_html(&self) -> String {
        let stats = self.stats();
        struct AdvLesson<'a> {
            title: &'a str,
            difficulty: &'a str,
            why: &'a str,
            succeeds: &'a str,
            fails: &'a str,
            challenge_prompt: &'a str,
            answer_text: &'a str,
            answer_cmd: Option<&'a str>,
            exercise_cmd: &'a str,
            exercise_hint: &'a str,
            next_lesson: Option<(&'a str, &'a str)>,
            links: &'a [(&'a str, &'a str)],
        }
        let lessons = [
            AdvLesson {
                title: "1. Pollard Rho",
                difficulty: "★★☆☆☆ Easy",
                why: "Iterates a pseudo-random polynomial map x_{i+1} = x_i^2 + c (mod n) and uses Floyd/Brent cycle detection with batched gcd(|x - y|, n) to spot collisions modulo an unknown prime factor p.",
                succeeds: "Detects small-to-medium prime factors in O(sqrt(p)) steps with O(1) memory, making it the default fast first-pass splitter for unbalanced composites.",
                fails: "Stalls on balanced semiprimes whose smallest prime factor exceeds ~25 digits, because O(sqrt(p)) iterations become infeasible.",
                challenge_prompt: "You need to split the 13-digit semiprime 1000036000099 with O(1) memory and no factor base. Which method would you choose first: Pollard Rho, Quadratic Sieve, or GNFS?",
                answer_text: "Pollard Rho. Because sqrt(p) ≈ 1,000, Pollard Rho splits 1000036000099 = 1000003 × 1000033 in milliseconds with O(1) memory, before sieve setup would even finish.",
                answer_cmd: Some("foxmath factor 1000036000099"),
                exercise_cmd: "foxmath lookup 1000036000099 --tree",
                exercise_hint: "Compare the two 7-digit factors and note how tiny sqrt(p) is compared to sqrt(n).",
                next_lesson: Some(("#adv-2", "2. Pollard p - 1 Deep Dive")),
                links: &[
                    ("Topic: Pollard Rho", "../topics/pollard"),
                    ("Method: pollard", "../method/pollard"),
                    ("RSA Collection", "../collections/rsa"),
                    ("Featured: Lab-13d", "../1000036000099"),
                ],
            },
            AdvLesson {
                title: "2. Pollard p - 1 Deep Dive",
                difficulty: "★★★☆☆ Intermediate",
                why: "By Fermat's Little Theorem, if p - 1 divides M = lcm(1..B), then a^M = 1 (mod p), so gcd(a^M - 1, n) reveals p. Stage 2 extends Stage 1 to catch one prime factor of p - 1 up to B2.",
                succeeds: "Factors numbers of any bit length instantaneously whenever p - 1 is B1-smooth (or B1-smooth plus one prime <= B2), such as F6 and M29.",
                fails: "Fails completely when p - 1 contains two large primes or a single prime above B2, which is why safe primes p = 2q + 1 resist p - 1.",
                challenge_prompt: "Which method would you choose for a 20-digit number like F6 whose smaller prime factor p has only small prime divisors in p - 1: Pollard p - 1, Dixon, or Trial Division?",
                answer_text: "Pollard p - 1. Because 274177 - 1 = 2^8 × 3^2 × 7 × 17 is 17-smooth (every prime factor of p - 1 is <= 17), Stage 1 splits F6 immediately.",
                answer_cmd: Some("foxmath pm1 18446744073709551617"),
                exercise_cmd: "foxmath lookup 18446744073709551617 --tree",
                exercise_hint: "Run foxmath pm1 on F6 and notice how small the smoothness bound B1 needs to be.",
                next_lesson: Some(("#adv-3", "3. Lenstra ECM")),
                links: &[
                    ("Topic: Pollard p - 1", "../topics/pollard-p1"),
                    ("Method: pm1", "../method/pm1"),
                    ("Featured: F6", "../18446744073709551617"),
                ],
            },
            AdvLesson {
                title: "3. Lenstra ECM",
                difficulty: "★★★☆☆ Intermediate",
                why: "Replaces the fixed multiplicative group (Z/pZ)* (order p - 1) with random elliptic curves E(F_p) whose group orders #E(F_p) vary over the Hasse interval [p + 1 - 2*sqrt(p), p + 1 + 2*sqrt(p)].",
                succeeds: "If one curve fails because #E(F_p) isn't smooth, trying another curve gives a fresh random group order—making ECM the champion for 15-to-55-digit factors inside huge integers.",
                fails: "Complexity depends on the smallest prime factor p; on balanced RSA moduli where p ≈ sqrt(n), ECM is slower than Quadratic Sieve or GNFS.",
                challenge_prompt: "A 60-digit composite resists Pollard p - 1 because p - 1 has a large prime factor. Why would you switch to ECM instead of increasing B1 indefinitely?",
                answer_text: "Pollard p - 1 is stuck with the single group order p - 1, whereas ECM samples new random elliptic curves until one has a B1-smooth group order #E(F_p).",
                answer_cmd: Some("foxmath ecm 1042387 --b1 50 --curves 20"),
                exercise_cmd: "foxmath ecm 1042387",
                exercise_hint: "Inspect the ECM topic page and compare curve-based discovery against p - 1.",
                next_lesson: Some(("#adv-4", "4. SQUFOF")),
                links: &[
                    ("Topic: Lenstra ECM", "../topics/ecm"),
                    ("Method: ecm", "../method/ecm"),
                    ("Featured: M67", "../147573952589676412927"),
                ],
            },
            AdvLesson {
                title: "4. SQUFOF",
                difficulty: "★★★☆☆ Intermediate",
                why: "Shanks's Square Forms Factorization walks the principal cycle of indefinite binary quadratic forms of discriminant D = kN until it hits a square form, then takes an inverse square root and walks backward to an ambiguous form exposing a factor.",
                succeeds: "Runs in O(N^(1/4)) using tiny coefficients bounded by 2*sqrt(D), making it blazing fast on 40-to-60-bit composites with zero factor-base memory.",
                fails: "Cannot factor perfect squares, may fail if a multiplier k hits a trivial ambiguous form (requiring a multiplier retry), and scales worse than subexponential sieves beyond ~70 bits.",
                challenge_prompt: "You have a 55-bit integer and almost zero RAM budget. Would you choose SQUFOF or Dixon's Method?",
                answer_text: "SQUFOF. It runs in O(N^(1/4)) using reduced quadratic forms whose coefficients stay bounded near sqrt(kN) with zero factor-base memory.",
                answer_cmd: Some("foxmath squfof 8051"),
                exercise_cmd: "foxmath squfof 1000036000099",
                exercise_hint: "Try SQUFOF on both 4-digit and 13-digit semiprimes and compare its speed to trial division.",
                next_lesson: Some(("#adv-5", "5. Dixon's Method")),
                links: &[
                    ("Topic: SQUFOF", "../topics/squfof"),
                    ("Method: squfof", "../method/squfof"),
                    ("RSA Collection", "../collections/rsa"),
                    ("Featured: Lab-4d", "../8051"),
                ],
            },
            AdvLesson {
                title: "5. Dixon's Method",
                difficulty: "★★★★☆ Advanced",
                why: "Generates random squares x^2 mod n, retains those that factor completely over a small prime factor base B, and solves a linear system over GF(2) on exponent parity vectors to obtain X^2 = Y^2 (mod n).",
                succeeds: "Cleanly demonstrates the congruence-of-squares framework that powers both Quadratic Sieve and GNFS on small-to-medium inputs.",
                fails: "Random residues x^2 mod n are roughly of size n, so the probability of B-smoothness drops rapidly above ~40 bits without Quadratic Sieve's polynomial structure.",
                challenge_prompt: "Why is Quadratic Sieve preferred over Dixon's Method above ~45 bits even though both use GF(2) elimination over a factor base?",
                answer_text: "Dixon's random x^2 mod n residues are O(n), whereas Quadratic Sieve's polynomial Q(x) ≈ sqrt(n) produces much smaller, far more B-smooth residues.",
                answer_cmd: Some("foxmath dixon 8051"),
                exercise_cmd: "foxmath dixon 1042387",
                exercise_hint: "Compare Dixon's random x^2 mod n sampling against Quadratic Sieve's sieving polynomial.",
                next_lesson: Some(("#adv-6", "6. Quadratic Sieve Internals")),
                links: &[
                    ("Topic: Dixon's Method", "../topics/dixon"),
                    ("Method: dixon", "../method/dixon"),
                    ("Topic: Quadratic Sieve", "../topics/qs"),
                    ("Featured: Lab-13d", "../1000036000099"),
                ],
            },
            AdvLesson {
                title: "6. Quadratic Sieve Internals",
                difficulty: "★★★★☆ Advanced",
                why: "Evaluates Q(x) = (x + ceil(sqrt(n)))^2 - n ≈ 2x*sqrt(n), which is O(sqrt(n)) rather than O(n), and uses sieve-array log subtraction across prime progressions plus MPQS multiple polynomials.",
                succeeds: "Dominates general-purpose factorization from ~50 bits up to ~110-120 decimal digits (factoring RSA-100, RSA-110, RSA-120, and RSA-129).",
                fails: "Above ~110-120 digits, GNFS beats QS/MPQS because number-field norms shrink faster than Q(x) ≈ sqrt(n); RSA-130 crossed that crossover.",
                challenge_prompt: "You have a balanced 100-digit RSA semiprime (RSA-100). Would you start with Pollard Rho, Pollard p - 1, or Quadratic Sieve (QS)?",
                answer_text: "Quadratic Sieve (QS / MPQS). Pollard Rho takes O(10^25) steps and Pollard p - 1 fails on non-smooth p - 1, whereas MPQS factored RSA-100 cleanly (and RSA-130 marked the later crossover to GNFS).",
                answer_cmd: Some("foxmath qs 1000036000099"),
                exercise_cmd: "foxmath lookup 1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557",
                exercise_hint: "Inspect RSA-130 alongside RSA-100 and RSA-129 in the RSA collection and QS topic.",
                next_lesson: Some(("#adv-7", "7. RSA Challenge Numbers in Practice")),
                links: &[
                    ("Topic: Quadratic Sieve", "../topics/qs"),
                    ("Method: qs", "../method/qs"),
                    ("Featured: RSA-130", "../1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557"),
                ],
            },
            AdvLesson {
                title: "7. RSA Challenge Numbers in Practice",
                difficulty: "★★★★★ Challenge",
                why: "Balanced RSA semiprimes n = p * q are chosen so neither p - 1 nor p + 1 is smooth and p ≈ q ≈ sqrt(n), neutralizing rho, p - 1, ECM, and SQUFOF simultaneously.",
                succeeds: "Subexponential sieves (MPQS for RSA-100..129, GNFS for RSA-130, RSA-140, and RSA-150) succeed by aggregating thousands of smooth relations across distributed clusters.",
                fails: "As modulus size grows from 130 to 150 digits (430 to 496 bits) and onward to 2048-bit keys, GNFS subexponential cost outpaces practical computation.",
                challenge_prompt: "You are given a 140-digit RSA semiprime (RSA-140). Why would both ECM and MPQS lose to GNFS here?",
                answer_text: "ECM scales with the 70-digit factor p ≈ sqrt(n), and MPQS loses its asymptotic edge above ~110-120 digits, making GNFS the fastest algorithm for RSA-130 (1996), RSA-140 (1999), RSA-150 (2004), and 512-bit RSA-155 (1999).",
                answer_cmd: None,
                exercise_cmd: "foxmath lookup 10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897",
                exercise_hint: "Browse the RSA Collection and GNFS topic to trace the full progression from RSA-100 through 512-bit RSA-155.",
                next_lesson: None,
                links: &[
                    ("Topic: GNFS", "../topics/gnfs"),
                    ("Topic: RSA", "../topics/rsa"),
                    ("RSA Collection", "../collections/rsa"),
                    ("Featured: RSA-140", "../21290246318258757547497882016271517497806703963277216278233383215381949984056495911366573853021918316783107387995317230889569230873441936471"),
                    ("Featured: RSA-150", "../155089812478348440509606754370011861770654545830995430655466945774312632703463465954363335027577729025391453996787414027003501631772186840890795964683"),
                    ("Featured: RSA-155", "../10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897"),
                ],
            },
        ];

        let mut toc = String::new();
        let mut cards = String::new();
        for (idx, lesson) in lessons.iter().enumerate() {
            let step = idx + 1;
            toc.push_str(&format!(
                "<a class=\"pill\" href=\"#adv-{step}\">{}</a> ",
                html_escape(lesson.title)
            ));
            let links_html: String = lesson
                .links
                .iter()
                .map(|(lbl, href)| {
                    format!(
                        "<a class=\"pill\" href=\"{}\">{}</a>",
                        html_escape(href),
                        html_escape(lbl)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            let answer_cmd_html = match lesson.answer_cmd {
                Some(cmd) => format!(
                    "<p class=\"muted\" style=\"margin:0.4rem 0 0.2rem;\">Try:</p><pre class=\"tree\">{}</pre>",
                    html_escape(cmd)
                ),
                None => String::new(),
            };
            let completion_footer = match lesson.next_lesson {
                Some((href, lbl)) => format!(
                    "<div class=\"lesson-complete\"><strong>✓ Lesson Complete</strong><span><span class=\"muted\">Next:</span> <a class=\"pill\" href=\"{}\">{} &rarr;</a></span></div>",
                    html_escape(href),
                    html_escape(lbl)
                ),
                None => "<div class=\"lesson-complete\"><div><strong>🎓 Advanced Track Complete</strong> <span class=\"muted\">Recommended Exploration:</span></div><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;\"><a class=\"pill\" href=\"../learn\">Foundations Track</a><a class=\"pill\" href=\"../highlights\">Highlights</a><a class=\"pill\" href=\"../dashboard\">Dashboard</a><a class=\"pill\" href=\"../methods\">Methods</a><a class=\"pill\" href=\"../collections/rsa\">RSA Collection</a></div></div>".to_string(),
            };
            cards.push_str(&format!(
                "<section id=\"adv-{step}\" class=\"panel\"><div style=\"display:flex;justify-content:space-between;align-items:center;gap:0.5rem;flex-wrap:wrap;margin-bottom:0.25rem;\"><span class=\"muted\">Advanced Lesson {step} of {}</span><span class=\"badge difficulty-badge\">Difficulty: {}</span></div><h2>{}</h2><p><strong>Why it works:</strong> {}</p><p><strong>When it succeeds:</strong> {}</p><p><strong>When it fails:</strong> {}</p><div class=\"challenge-box\"><strong>Challenge</strong><p style=\"margin:0.35rem 0 0.5rem;\">{}</p><details class=\"reveal\"><summary>Reveal Answer</summary><div class=\"reveal-body\"><p style=\"margin:0.45rem 0 0;\">{}</p>{answer_cmd_html}</div></details></div><div style=\"border-top:1px solid var(--border);padding-top:0.75rem;margin-top:0.75rem;\"><strong>Try It Yourself</strong><pre class=\"tree\" style=\"margin:0.4rem 0;\">{}</pre><p class=\"muted\" style=\"margin:0.25rem 0 0.75rem;\">Hint: {}</p></div><div style=\"display:flex;gap:0.5rem;flex-wrap:wrap;margin-top:0.75rem;\">{links_html}</div>{completion_footer}</section>",
                lessons.len(),
                html_escape(lesson.difficulty),
                html_escape(lesson.title),
                html_escape(lesson.why),
                html_escape(lesson.succeeds),
                html_escape(lesson.fails),
                html_escape(lesson.challenge_prompt),
                html_escape(lesson.answer_text),
                html_escape(lesson.exercise_cmd),
                html_escape(lesson.exercise_hint),
            ));
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Advanced Factoring Track — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../learn">&larr; Foundations Curriculum</a>
      <h1>Advanced Factoring Track</h1>
      <p class="muted">Algorithm internals, failure modes, and RSA Challenge benchmarks from Pollard Rho to GNFS</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="../learn">Foundations</a>
      <a class="pill" href="../map">Knowledge Map</a>
      <a class="pill" href="../paths">Exploration Paths</a>
      <a class="pill" href="../missions">Missions</a>
      <a class="pill" href="../explore/which-algorithm">Algorithm Wizard</a>
      <a class="pill" href="../guides">Research Guides</a>
      <a class="pill" href="../compare">Compare</a>
      <a class="pill" href="../timeline">Timeline</a>
      <a class="pill" href="../methods">Methods</a>
    </div>
  </header>
  <section class="stats-grid">
    <div class="card"><span class="label">Advanced Lessons</span><strong>{}</strong></div>
    <div class="card"><span class="label">Collections</span><strong>{}</strong></div>
    <div class="card"><span class="label">Stored Records</span><strong>{}</strong></div>
    <div class="card"><span class="label">Focus</span><strong>Algorithms &amp; Limits</strong></div>
  </section>
  <section class="panel">
    <h2>Advanced Syllabus</h2>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">{toc}</div>
  </section>
  {cards}
  <section id="case-studies" class="panel">
    <h2>Advanced Case Studies</h2>
    <p class="muted">Apply algorithm-selection intuition to realistic factoring scenarios before revealing the recommended strategy.</p>
    <div class="challenge-box">
      <strong>Case Study 1: 55-digit composite with unknown factor structure</strong>
      <p style="margin:0.35rem 0 0.5rem;">You receive a 55-digit integer and do not know whether it has small factors or balanced factors. Which method pipeline do you run first?</p>
      <details class="reveal">
        <summary>Reveal Answer</summary>
        <div class="reveal-body">
          <p style="margin:0.45rem 0 0;">Start with cheap trial division and Pollard Rho (milliseconds), then a quick Pollard <code>p - 1</code> / ECM pass to peel any <= 20-digit factor. If the cofactor remains balanced around 55 digits, switch to Quadratic Sieve (MPQS).</p>
          <p class="muted" style="margin:0.4rem 0 0.2rem;">Explore:</p>
          <a class="pill" href="../topics/ecm">ECM Topic</a> <a class="pill" href="../topics/qs">Quadratic Sieve Topic</a>
        </div>
      </details>
    </div>
    <div class="challenge-box">
      <strong>Case Study 2: Balanced 140-digit RSA semiprime (RSA-140)</strong>
      <p style="margin:0.35rem 0 0.5rem;">Both prime factors are 70 digits long with non-smooth <code>p - 1</code>. Why does GNFS beat both ECM and MPQS?</p>
      <details class="reveal">
        <summary>Reveal Answer</summary>
        <div class="reveal-body">
          <p style="margin:0.45rem 0 0;">ECM complexity grows with the smallest factor <code>p</code> (70 digits is far beyond routine ECM), and MPQS's <code>L_n[1/2, 1]</code> complexity loses to GNFS's <code>L_n[1/3, c]</code> above ~110-120 digits.</p>
          <p class="muted" style="margin:0.4rem 0 0.2rem;">Explore:</p>
          <a class="pill" href="../topics/gnfs">GNFS Topic</a> <a class="pill" href="../21290246318258757547497882016271517497806703963277216278233383215381949984056495911366573853021918316783107387995317230889569230873441936471">RSA-140 Record</a>
        </div>
      </details>
    </div>
    <div class="challenge-box">
      <strong>Case Study 3: Composite with B-smooth p - 1 (F6)</strong>
      <p style="margin:0.35rem 0 0.5rem;">Why does Pollard <code>p - 1</code> win immediately on <code>F6 = 2^64 + 1</code> even against general-purpose methods?</p>
      <details class="reveal">
        <summary>Reveal Answer</summary>
        <div class="reveal-body">
          <p style="margin:0.45rem 0 0;">The factor <code>274177</code> has <code>p - 1 = 2^8 &times; 3^2 &times; 7 &times; 17</code> (17-smooth), so computing <code>a^M mod n</code> with tiny <code>B1</code> exposes <code>274177</code> in microseconds without building a factor base or sieving.</p>
          <p class="muted" style="margin:0.4rem 0 0.2rem;">Try:</p>
          <pre class="tree">foxmath pm1 18446744073709551617</pre>
        </div>
      </details>
    </div>
  </section>
</main>
</body>
</html>"#,
            lessons.len(),
            COLLECTIONS.len(),
            stats.records
        )
    }

    pub fn render_topics_index_html(&self) -> String {
        let mut cards = String::new();
        for t in TOPIC_DEFS {
            let slug = html_escape(t.slug);
            let title = html_escape(t.title);
            let summary = html_escape(t.summary);
            cards.push_str(&format!(
                "<section class=\"panel\"><h2><a href=\"topics/{slug}\">{title}</a></h2><p class=\"muted\">{summary}</p></section>"
            ));
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Topics — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Mathematical Concepts &amp; Topics</h1>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="timeline">Timeline</a>
      <a class="pill" href="compare">Compare</a>
      <a class="pill" href="collections">Collections</a>
    </div>
  </header>
  {cards}
</main>
</body>
</html>"#
        )
    }

    pub fn render_timeline_page_html(&self) -> String {
        struct Milestone<'a> {
            year: &'a str,
            title: &'a str,
            summary: &'a str,
            record_label: &'a str,
            record_n: &'a str,
            links: &'a [(&'a str, &'a str)],
        }
        let milestones = [
            Milestone {
                year: "1732",
                title: "Euler Factors F5",
                summary: "Leonhard Euler disproved Fermat's conjecture by proving 641 divides F5 = 2^32 + 1 using modular divisor constraints.",
                record_label: "F5",
                record_n: "4294967297",
                links: &[("Topic: Fermat", "topics/fermat"), ("Collection: Fermat", "collections/fermat")],
            },
            Milestone {
                year: "1876",
                title: "Lucas Proves M127 Prime",
                summary: "Édouard Lucas proved 2^127 - 1 prime by hand, setting a 75-year record for the largest known prime.",
                record_label: "M127",
                record_n: "170141183460469231731687303715884105727",
                links: &[("Topic: Mersenne", "topics/mersenne"), ("Collection: Mersenne", "collections/mersenne")],
            },
            Milestone {
                year: "1880",
                title: "Landry Factors F6",
                summary: "Fortune Landry factored F6 = 2^64 + 1 into 274177 × 67280421310721 at age 82.",
                record_label: "F6",
                record_n: "18446744073709551617",
                links: &[("Topic: Fermat", "topics/fermat"), ("Topic: Pollard p - 1", "topics/pollard-p1")],
            },
            Milestone {
                year: "1903",
                title: "Cole Factors M67",
                summary: "Frank Nelson Cole silently proved 2^67 - 1 = 193707721 × 761838257287 on an AMS chalkboard.",
                record_label: "M67",
                record_n: "147573952589676412927",
                links: &[("Topic: Mersenne", "topics/mersenne"), ("Collection: Mersenne", "collections/mersenne")],
            },
            Milestone {
                year: "1970",
                title: "Morrison & Brillhart Factor F7 (CFRAC)",
                summary: "The Continued Fraction Method combined smooth relations via GF(2) linear algebra to split F7 = 2^128 + 1.",
                record_label: "F7",
                record_n: "340282366920938463463374607431768211457",
                links: &[("Topic: Fermat", "topics/fermat"), ("Method: cfrac", "method/cfrac")],
            },
            Milestone {
                year: "1974",
                title: "Pollard's p - 1 Method",
                summary: "John Pollard introduced modular exponentiation a^M mod n to exploit B-smoothness of p - 1.",
                record_label: "M29",
                record_n: "536870911",
                links: &[("Topic: Pollard p - 1", "topics/pollard-p1"), ("Method: pm1", "method/pm1")],
            },
            Milestone {
                year: "1975",
                title: "Pollard's Rho Algorithm",
                summary: "Birthday-paradox cycle detection unlocked O(sqrt(p)) factoring in O(1) space.",
                record_label: "Lab-13d",
                record_n: "1000036000099",
                links: &[("Topic: Pollard Rho", "topics/pollard"), ("Method: pollard", "method/pollard")],
            },
            Milestone {
                year: "1981",
                title: "Dixon's Method & Pomerance's Quadratic Sieve",
                summary: "Dixon proved rigorous subexponential bounds for random squares while Carl Pomerance replaced random squares with polynomial sieving.",
                record_label: "Lab-4d",
                record_n: "8051",
                links: &[("Topic: Dixon", "topics/dixon"), ("Topic: QS", "topics/qs"), ("Compare: Dixon vs QS", "compare")],
            },
            Milestone {
                year: "1985",
                title: "Lenstra Elliptic Curve Method (ECM)",
                summary: "Hendrik Lenstra generalized Pollard p - 1 to random elliptic curves over Z/nZ for output-sensitive medium-factor discovery.",
                record_label: "CF-32d",
                record_n: "10000030000000000000000007000021",
                links: &[("Topic: ECM", "topics/ecm"), ("Method: ecm", "method/ecm")],
            },
            Milestone {
                year: "1991",
                title: "RSA-100 Opens the RSA Challenge",
                summary: "Arjen Lenstra factored the 100-digit RSA-100 modulus using MPQS.",
                record_label: "RSA-100",
                record_n: "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139",
                links: &[("Topic: RSA", "topics/rsa"), ("Topic: QS", "topics/qs")],
            },
            Milestone {
                year: "1994",
                title: "RSA-129 & Distributed MPQS",
                summary: "Roughly 1,600 Internet volunteers factored RSA-129 over 8 months, decrypting \"The Magic Words are Squeamish Ossifrage\".",
                record_label: "RSA-129",
                record_n: "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541",
                links: &[("Topic: RSA", "topics/rsa"), ("Collection: RSA", "collections/rsa")],
            },
            Milestone {
                year: "1996",
                title: "RSA-130 Marks the GNFS Crossover",
                summary: "The General Number Field Sieve surpassed MPQS on general 130-digit RSA moduli.",
                record_label: "RSA-130",
                record_n: "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557",
                links: &[("Topic: GNFS", "topics/gnfs"), ("Method: gnfs", "method/gnfs")],
            },
            Milestone {
                year: "1999",
                title: "RSA-140 & 512-Bit RSA-155",
                summary: "Improved GNFS polynomial selection cracked RSA-140 (Feb) and broke the 512-bit RSA-155 barrier (Aug).",
                record_label: "RSA-155",
                record_n: "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897",
                links: &[("Topic: GNFS", "topics/gnfs"), ("RSA-140", "21290246318258757547497882016271517497806703963277216278233383215381949984056495911366573853021918316783107387995317230889569230873441936471")],
            },
            Milestone {
                year: "2004",
                title: "RSA-150 Factored via GNFS",
                summary: "A 496-bit RSA modulus factored into two 75-digit primes via lattice sieving and Block Lanczos linear algebra.",
                record_label: "RSA-150",
                record_n: "155089812478348440509606754370011861770654545830995430655466945774312632703463465954363335027577729025391453996787414027003501631772186840890795964683",
                links: &[("Topic: GNFS", "topics/gnfs"), ("Collection: RSA", "collections/rsa")],
            },
        ];

        let mut rows = String::new();
        for m in &milestones {
            let st_badge = self
                .lookup(m.record_n)
                .map(|r| {
                    let st = status_label(r.record.status);
                    format!("<span class=\"badge badge-{st}\">{st}</span>")
                })
                .unwrap_or_default();
            let extra_links: String = m
                .links
                .iter()
                .map(|(lbl, href)| {
                    format!(
                        "<a class=\"pill\" href=\"{}\">{}</a>",
                        html_escape(href),
                        html_escape(lbl)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            rows.push_str(&format!(
                "<section id=\"milestone-{}\" class=\"panel\"><div style=\"display:flex;justify-content:space-between;align-items:center;gap:0.5rem;flex-wrap:wrap;\"><span class=\"badge\">{}</span>{st_badge}</div><h2 style=\"margin-top:0.4rem;\">{}</h2><p>{}</p><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;\"><a class=\"pill\" href=\"{}\">Record: {}</a>{extra_links}</div></section>",
                html_escape(m.year),
                html_escape(m.year),
                html_escape(m.title),
                html_escape(m.summary),
                html_escape(m.record_n),
                html_escape(m.record_label),
            ));
        }

        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Historical Breakthroughs Timeline — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Historical Breakthroughs Timeline</h1>
      <p class="muted">From Euler's 1732 F5 factorisation to modern GNFS RSA Challenge milestones</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="compare">Compare Methods</a>
      <a class="pill" href="missions">Missions</a>
      <a class="pill" href="learn/advanced">Advanced Track</a>
      <a class="pill" href="highlights">Highlights</a>
    </div>
  </header>
  <section class="stats-grid">
    <div class="card"><span class="label">Milestones</span><strong>{}</strong></div>
    <div class="card"><span class="label">Span</span><strong>1732 &rarr; 2004</strong></div>
    <div class="card"><span class="label">Era Shift</span><strong>CFRAC &rarr; QS &rarr; GNFS</strong></div>
  </section>
  {rows}
</main>
</body>
</html>"#,
            milestones.len()
        )
    }

    pub fn render_compare_html(&self) -> String {
        struct Comparison<'a> {
            anchor: &'a str,
            title: &'a str,
            left_name: &'a str,
            right_name: &'a str,
            rows: &'a [(&'a str, &'a str, &'a str)],
            links: &'a [(&'a str, &'a str)],
        }
        let comparisons = [
            Comparison {
                anchor: "comparison-rho-vs-pm1",
                title: "Pollard Rho vs Pollard p - 1",
                left_name: "Pollard Rho",
                right_name: "Pollard p - 1",
                rows: &[
                    ("Best Use Case", "General small-to-medium prime factors", "Numbers whose prime factor p has B-smooth p - 1"),
                    ("Strengths", "Zero structure assumptions; O(1) memory; fast first pass", "Instantaneous even on huge n when p - 1 is smooth"),
                    ("Weaknesses", "O(sqrt(p)) stalls above ~25-digit factors", "Fails completely if p - 1 has a large prime factor"),
                    ("Typical Factor Size", "Up to ~20-25 digits", "Any size if p - 1 <= B1/B2 smooth"),
                    ("Memory Requirements", "O(1)", "O(1) in Stage 1; small buffer in Stage 2"),
                    ("Historical Usage", "Default front-end splitter since 1975", "Factored F6 and smooth Cunningham entries since 1974"),
                    ("Representative Records", "Lab-4d (8051), Lab-13d (1000036000099)", "F6 (2^64 + 1), M29 (2^29 - 1)"),
                ],
                links: &[
                    ("Topic: Pollard Rho", "topics/pollard"),
                    ("Topic: Pollard p - 1", "topics/pollard-p1"),
                    ("Record: F6", "18446744073709551617"),
                ],
            },
            Comparison {
                anchor: "comparison-pm1-vs-ecm",
                title: "Pollard p - 1 vs Lenstra ECM",
                left_name: "Pollard p - 1",
                right_name: "Lenstra ECM",
                rows: &[
                    ("Best Use Case", "Single quick smoothness check on p - 1", "Extracting 15-to-60-digit factors from arbitrary composites"),
                    ("Strengths", "Simple modular exponentiation; very fast per attempt", "Can retry infinitely many random elliptic curves E(F_p)"),
                    ("Weaknesses", "Stuck with fixed group order p - 1", "Higher constant overhead per curve than p - 1"),
                    ("Typical Factor Size", "Smooth p - 1 only", "15-60+ digits (output-sensitive in p)"),
                    ("Memory Requirements", "Minimal", "Low (curve points + Stage 2 baby-step/FFT)"),
                    ("Historical Usage", "1974 precursor that inspired ECM", "Standard medium-factor engine since 1985"),
                    ("Representative Records", "F6 (18446744073709551617)", "CF-32d (10000030000000000000000007000021), M67"),
                ],
                links: &[
                    ("Topic: Pollard p - 1", "topics/pollard-p1"),
                    ("Topic: ECM", "topics/ecm"),
                    ("Record: CF-32d", "10000030000000000000000007000021"),
                ],
            },
            Comparison {
                anchor: "comparison-dixon-vs-qs",
                title: "Dixon's Method vs Quadratic Sieve (QS)",
                left_name: "Dixon's Method",
                right_name: "Quadratic Sieve (QS)",
                rows: &[
                    ("Best Use Case", "Teaching congruence of squares + GF(2) elimination", "Balanced composites from ~50 bits up to ~110 digits"),
                    ("Strengths", "Simple theory and rigorous complexity proof", "Sieve-array log subtraction + small residues Q(x) ~ sqrt(n)"),
                    ("Weaknesses", "Random x^2 mod n residues stay O(n); too slow > ~45 bits", "Loses asymptotic edge to GNFS above ~110-120 digits"),
                    ("Typical Input Size", "20-45 bits", "50 bits to ~110-120 decimal digits"),
                    ("Memory Requirements", "Small factor base + GF(2) matrix", "Sieve interval + large GF(2) relation matrix"),
                    ("Historical Usage", "1981 theoretical bridge", "Workhorse behind RSA-100 through RSA-129 (MPQS)"),
                    ("Representative Records", "Lab-4d (8051)", "RSA-100, RSA-110, RSA-120, RSA-129"),
                ],
                links: &[
                    ("Topic: Dixon", "topics/dixon"),
                    ("Topic: QS", "topics/qs"),
                    ("Record: RSA-129", "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541"),
                ],
            },
            Comparison {
                anchor: "comparison-qs-vs-gnfs",
                title: "Quadratic Sieve vs General Number Field Sieve (GNFS)",
                left_name: "Quadratic Sieve (MPQS)",
                right_name: "GNFS",
                rows: &[
                    ("Best Use Case", "Balanced composites under ~110 digits", "Balanced RSA-style integers above ~110-120 digits"),
                    ("Strengths", "Simpler setup; beats GNFS below crossover", "Asymptotically faster L_n[1/3, c] subexponential scaling"),
                    ("Weaknesses", "L_n[1/2, 1] degrades steeply past 120 digits", "Complex polynomial selection, lattice sieve, Block Lanczos"),
                    ("Typical Input Size", "Under ~110-120 decimal digits", "Above ~110-120 decimal digits (130-250+ digits)"),
                    ("Memory Requirements", "Moderate relation matrix", "Large distributed filtering & sparse linear algebra"),
                    ("Historical Usage", "Dominated 1981-1994 (RSA-100 to RSA-129)", "Dominated 1996 onward (RSA-130, RSA-140, RSA-150, RSA-155)"),
                    ("Representative Records", "RSA-100, RSA-129", "RSA-130, RSA-140, RSA-150, RSA-155"),
                ],
                links: &[
                    ("Topic: QS", "topics/qs"),
                    ("Topic: GNFS", "topics/gnfs"),
                    ("Collection: RSA", "collections/rsa"),
                ],
            },
        ];

        let mut panels = String::new();
        for c in &comparisons {
            let mut trs = String::new();
            for (dim, left, right) in c.rows {
                trs.push_str(&format!(
                    "<tr><th>{}</th><td>{}</td><td>{}</td></tr>",
                    html_escape(dim),
                    html_escape(left),
                    html_escape(right)
                ));
            }
            let link_pills: String = c
                .links
                .iter()
                .map(|(lbl, href)| {
                    format!(
                        "<a class=\"pill\" href=\"{}\">{}</a>",
                        html_escape(href),
                        html_escape(lbl)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            panels.push_str(&format!(
                "<section class=\"panel\"><h2 id=\"{}\">{}</h2><table><thead><tr><th>Dimension</th><th>{}</th><th>{}</th></tr></thead><tbody>{trs}</tbody></table><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;margin-top:0.75rem;\">{link_pills}</div></section>",
                html_escape(c.anchor),
                html_escape(c.title),
                html_escape(c.left_name),
                html_escape(c.right_name)
            ));
        }

        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Algorithm Comparisons — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Side-by-Side Algorithm Comparisons</h1>
      <p class="muted">When to choose Pollard Rho, p - 1, ECM, Dixon, Quadratic Sieve, or GNFS</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="timeline">Timeline</a>
      <a class="pill" href="missions">Missions</a>
      <a class="pill" href="explore/which-algorithm">Wizard</a>
      <a class="pill" href="guides">Guides</a>
      <a class="pill" href="learn/advanced">Advanced Track</a>
      <a class="pill" href="topics">All Topics</a>
    </div>
  </header>
  {panels}
</main>
</body>
</html>"#
        )
    }

    pub fn render_explore_wizard_html(
        &self,
        size: &str,
        factor_hint: &str,
        balanced: &str,
        memory: &str,
    ) -> String {
        let size = match size.trim() {
            "small" | "medium" | "large" | "huge" => size.trim(),
            _ => "medium",
        };
        let factor_hint = match factor_hint.trim() {
            "unknown" | "small_factor" | "medium_factor" | "smooth_pm1" => factor_hint.trim(),
            _ => "unknown",
        };
        let balanced = match balanced.trim() {
            "yes" | "no" => balanced.trim(),
            _ => "no",
        };
        let memory = match memory.trim() {
            "normal" | "low" => memory.trim(),
            _ => "normal",
        };

        struct Recommendation<'a> {
            method: &'a str,
            why: &'a str,
            fallback: &'a str,
            cli_cmd: &'a str,
            topic_href: &'a str,
            topic_lbl: &'a str,
            records: &'a [(&'a str, &'a str)],
        }

        let rec = if factor_hint == "smooth_pm1" {
            Recommendation {
                method: "Pollard p - 1",
                why: "When p - 1 is B-smooth, modular exponentiation a^M mod n exposes the factor in milliseconds regardless of the full bit length of n.",
                fallback: "If Stage 1 and Stage 2 miss, switch to Lenstra ECM so you aren't limited to the single group order p - 1.",
                cli_cmd: "foxmath pm1 18446744073709551617",
                topic_href: "../topics/pollard-p1",
                topic_lbl: "Pollard p - 1 Topic",
                records: &[
                    ("F6", "18446744073709551617"),
                    ("M29", "536870911"),
                ],
            }
        } else if factor_hint == "small_factor" {
            Recommendation {
                method: "Pollard Rho",
                why: "Small factors (<= 25 digits) fall in O(sqrt(p)) steps with O(1) memory, before sieve setup would even finish.",
                fallback: "If no factor appears quickly, escalate to SQUFOF (for <= 62 bits) or ECM.",
                cli_cmd: "foxmath factor 1000036000099",
                topic_href: "../topics/pollard",
                topic_lbl: "Pollard Rho Topic",
                records: &[
                    ("Lab-4d (8051)", "8051"),
                    ("Lab-13d", "1000036000099"),
                ],
            }
        } else if factor_hint == "medium_factor" && balanced != "yes" {
            Recommendation {
                method: "Lenstra ECM",
                why: "ECM is output-sensitive in the smallest prime factor p (L_p[1/2, sqrt(2)]), making it the champion for 20-to-60-digit factors embedded in much larger composites.",
                fallback: "If curves with increasing B1/B2 find nothing, the remaining cofactor may be balanced and require MPQS or GNFS.",
                cli_cmd: "foxmath ecm 1042387 --b1 50 --curves 20",
                topic_href: "../topics/ecm",
                topic_lbl: "ECM Topic",
                records: &[
                    ("M67", "147573952589676412927"),
                    ("CF-32d", "10000030000000000000000007000021"),
                ],
            }
        } else if size == "small" {
            if memory == "low" || balanced == "yes" {
                Recommendation {
                    method: "SQUFOF (Shanks's Square Forms)",
                    why: "For composites up to ~60 bits (<= 18 digits), SQUFOF runs in O(N^(1/4)) using tiny word-sized integers and O(1) memory.",
                    fallback: "Use Pollard Rho if N is a perfect square or hits a trivial multiplier.",
                    cli_cmd: "foxmath squfof 1000036000099",
                    topic_href: "../topics/squfof",
                    topic_lbl: "SQUFOF Topic",
                    records: &[
                        ("Lab-4d (8051)", "8051"),
                        ("Lab-13d", "1000036000099"),
                    ],
                }
            } else {
                Recommendation {
                    method: "Pollard Rho -> SQUFOF",
                    why: "Under 60 bits, a quick Pollard Rho pass peels small factors in microseconds, and SQUFOF splits any remaining balanced cofactor.",
                    fallback: "Quadratic Sieve is available for educational comparison via foxmath qs.",
                    cli_cmd: "foxmath factor 1000036000099",
                    topic_href: "../topics/pollard",
                    topic_lbl: "Pollard Rho Topic",
                    records: &[
                        ("Lab-4d (8051)", "8051"),
                        ("Lab-13d", "1000036000099"),
                    ],
                }
            }
        } else if size == "huge" {
            Recommendation {
                method: "General Number Field Sieve (GNFS)",
                why: "Above ~110-120 decimal digits on balanced composites, GNFS achieves L_n[1/3, c] complexity by sieving in rational and algebraic number fields simultaneously.",
                fallback: "Always run cheap trial division, Pollard Rho, and a modest ECM pass first in case the number is actually unbalanced.",
                cli_cmd: "foxmath lookup 10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897 --tree",
                topic_href: "../topics/gnfs",
                topic_lbl: "GNFS Topic",
                records: &[
                    ("RSA-130", "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557"),
                    ("RSA-155", "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897"),
                ],
            }
        } else if balanced == "yes" && memory == "normal" {
            Recommendation {
                method: "Quadratic Sieve (QS / MPQS)",
                why: "For balanced semiprimes from ~20 to ~115 digits with RAM available, QS/MPQS's L_n[1/2, 1] sieving beats ECM (whose cost scales with sqrt(n)) and beats GNFS's high setup overhead.",
                fallback: "Once modulus size crosses ~110-120 digits, switch to GNFS.",
                cli_cmd: "foxmath qs 1000036000099",
                topic_href: "../topics/qs",
                topic_lbl: "Quadratic Sieve Topic",
                records: &[
                    ("RSA-100", "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139"),
                    ("RSA-129", "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541"),
                ],
            }
        } else {
            Recommendation {
                method: "Lenstra ECM (after Pollard Rho / p - 1)",
                why: "With unknown factor balance or tight RAM above 60 bits, ECM runs in low memory and extracts small-to-medium prime factors in time proportional to the factor rather than n.",
                fallback: "If ECM finds no factor and RAM is available under 115 digits, escalate to MPQS (or GNFS above 115 digits).",
                cli_cmd: "foxmath ecm 1042387",
                topic_href: "../topics/ecm",
                topic_lbl: "ECM Topic",
                records: &[
                    ("M67", "147573952589676412927"),
                    ("CF-32d", "10000030000000000000000007000021"),
                ],
            }
        };

        let sel = |cur: &str, val: &str| -> &'static str {
            if cur == val {
                " selected"
            } else {
                ""
            }
        };
        let mut rec_links = String::new();
        for (lbl, n_str) in rec.records {
            let st_badge = self
                .lookup(n_str)
                .map(|r| {
                    let st = status_label(r.record.status);
                    format!(" <span class=\"badge badge-{st}\">{st}</span>")
                })
                .unwrap_or_default();
            rec_links.push_str(&format!(
                "<a class=\"pill\" href=\"../{}\">{}{}</a> ",
                html_escape(n_str),
                html_escape(lbl),
                st_badge
            ));
        }

        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Algorithm Selection Wizard — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../../factordb">&larr; FactorDB Index</a>
      <h1>Algorithm Selection Wizard</h1>
      <p class="muted">Zero-JS server-rendered guide: answer four questions to pick the right factoring engine</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="recommend">Recommend</a>
      <a class="pill" href="../compare">Compare</a>
      <a class="pill" href="../paths">Paths</a>
      <a class="pill" href="../missions">Missions</a>
      <a class="pill" href="../guides">Guides</a>
      <a class="pill" href="../learn/advanced">Advanced Track</a>
    </div>
  </header>

  <section class="panel">
    <h2>Input Profile</h2>
    <form class="wizard-form" method="get" action="which-algorithm">
      <div class="wizard-grid">
        <label>
          <span class="label">1. Input size?</span>
          <select name="size">
            <option value="small"{}>Small (&le; 60 bits / &le; 18 digits)</option>
            <option value="medium"{}>Medium (19&ndash;55 digits)</option>
            <option value="large"{}>Large (56&ndash;115 digits)</option>
            <option value="huge"{}>Huge (&gt; 115 digits)</option>
          </select>
        </label>
        <label>
          <span class="label">2. Known factor structure?</span>
          <select name="factor_hint">
            <option value="unknown"{}>Unknown / General</option>
            <option value="small_factor"{}>Likely has small factor (&le; 25 digits)</option>
            <option value="medium_factor"{}>20&ndash;60 digit factor in large composite</option>
            <option value="smooth_pm1"{}>Suspected B-smooth p - 1</option>
          </select>
        </label>
        <label>
          <span class="label">3. Balanced RSA semiprime?</span>
          <select name="balanced">
            <option value="no"{}>No / Unbalanced</option>
            <option value="yes"{}>Yes (p &asymp; q &asymp; sqrt(n))</option>
          </select>
        </label>
        <label>
          <span class="label">4. Memory constraints?</span>
          <select name="memory">
            <option value="normal"{}>Normal (RAM available for sieves)</option>
            <option value="low"{}>Tight RAM / O(1) memory preferred</option>
          </select>
        </label>
      </div>
      <div style="margin-top:0.9rem;display:flex;gap:0.5rem;align-items:center;flex-wrap:wrap;">
        <button type="submit">Recommend Algorithm</button>
        <a class="pill" href="which-algorithm">Reset</a>
      </div>
    </form>
  </section>

  <section class="panel">
    <span class="muted">Recommended Method</span>
    <h2 style="margin-top:0.25rem;font-size:1.35rem;">{}</h2>
    <p><strong>Why:</strong> {}</p>
    <p><strong>Fallback / Next Step:</strong> {}</p>
    <div style="border-top:1px solid var(--border);padding-top:0.75rem;margin-top:0.75rem;">
      <strong>Try with FoxMath CLI</strong>
      <pre class="tree" style="margin:0.4rem 0;">{}</pre>
    </div>
    <p style="margin-top:0.75rem;"><strong>Related Records:</strong> {rec_links}</p>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;margin-top:0.75rem;">
      <a class="pill" href="{}">{}</a>
      <a class="pill" href="../compare">Side-by-Side Comparisons</a>
      <a class="pill" href="../timeline">Breakthroughs Timeline</a>
      <a class="pill" href="../learn/advanced">Advanced Track</a>
    </div>
  </section>
</main>
</body>
</html>"#,
            sel(size, "small"),
            sel(size, "medium"),
            sel(size, "large"),
            sel(size, "huge"),
            sel(factor_hint, "unknown"),
            sel(factor_hint, "small_factor"),
            sel(factor_hint, "medium_factor"),
            sel(factor_hint, "smooth_pm1"),
            sel(balanced, "no"),
            sel(balanced, "yes"),
            sel(memory, "normal"),
            sel(memory, "low"),
            html_escape(rec.method),
            html_escape(rec.why),
            html_escape(rec.fallback),
            html_escape(rec.cli_cmd),
            html_escape(rec.topic_href),
            html_escape(rec.topic_lbl),
        )
    }

    pub fn render_explore_recommend_html(
        &self,
        interest: &str,
        level: &str,
        surprise: bool,
    ) -> String {
        struct JourneyStep {
            kind: &'static str,
            label: String,
            href: String,
            why: String,
        }

        let norm_interest = match interest {
            "factorization" | "primes" | "number-theory" | "cryptography" => interest,
            _ => "cryptography",
        };
        let norm_level = match level {
            "beginner" | "intermediate" | "advanced" => level,
            _ => "intermediate",
        };

        let sel = |current: &str, expected: &str| -> &'static str {
            if current == expected {
                " selected"
            } else {
                ""
            }
        };

        let mut steps: Vec<JourneyStep> = Vec::new();
        let mut graph_signals: Vec<String> = Vec::new();
        let route_heading: String;
        let route_summary: String;

        if surprise {
            let TopConnectedNodes {
                records: top_records,
                topics: top_topics,
                ..
            } = self.compute_top_connected_nodes();
            let anchor = top_records.first().cloned().unwrap_or_else(|| {
                (
                    "M127".to_string(),
                    "170141183460469231731687303715884105727".to_string(),
                    4,
                )
            });
            route_heading = format!("Today's Exploration: {}", anchor.0);
            route_summary = format!(
                "Generated from the highest-centrality anchor in the knowledge graph ({} with {} direct links) and its top dynamic neighbors.",
                anchor.0, anchor.2
            );
            steps.push(JourneyStep {
                kind: "Anchor Record",
                label: anchor.0.clone(),
                href: format!("../{}", anchor.1),
                why: format!("Highest-centrality record ({} graph links)", anchor.2),
            });
            if let Ok(res) = self.lookup(&anchor.1) {
                for rec in recommend_for_record(&res).into_iter().take(4) {
                    steps.push(JourneyStep {
                        kind: "Connected Node",
                        label: rec.label,
                        href: format!("../{}", rec.href),
                        why: rec.reason,
                    });
                }
            }
            if let Some((t_title, t_slug, t_deg)) = top_topics.first() {
                if !steps
                    .iter()
                    .any(|s| s.href.ends_with(&format!("/topics/{t_slug}")))
                {
                    steps.push(JourneyStep {
                        kind: "Top Topic",
                        label: topic_pill_label(t_slug, t_title),
                        href: format!("../topics/{t_slug}"),
                        why: format!("Most linked topic ({t_deg} graph links)"),
                    });
                }
            }
            graph_signals.push("Graph centrality ranking (Most Important Records)".to_string());
            graph_signals.push("Dynamic neighbor scoring via recommend_for_record".to_string());
            graph_signals.push("Top linked topic cross-reference".to_string());
        } else {
            fn push_topic(steps: &mut Vec<JourneyStep>, slug: &str, why: &str) {
                if let Some(t) = TOPIC_DEFS.iter().find(|t| t.slug == slug) {
                    steps.push(JourneyStep {
                        kind: "Topic",
                        label: topic_pill_label(t.slug, t.title),
                        href: format!("../topics/{}", t.slug),
                        why: why.to_string(),
                    });
                }
            }
            fn push_collection(steps: &mut Vec<JourneyStep>, slug: &str, why: &str) {
                if let Some(c) = COLLECTIONS.iter().find(|c| c.slug == slug) {
                    steps.push(JourneyStep {
                        kind: "Collection",
                        label: collection_pill_label(c.slug, c.title),
                        href: format!("../collections/{}", c.slug),
                        why: why.to_string(),
                    });
                }
            }
            fn push_guide(steps: &mut Vec<JourneyStep>, slug: &str, why: &str) {
                if let Some(g) = RESEARCH_GUIDES.iter().find(|g| g.slug == slug) {
                    steps.push(JourneyStep {
                        kind: "Guide",
                        label: guide_pill_label(g.slug, g.title),
                        href: format!("../guides/{}", g.slug),
                        why: why.to_string(),
                    });
                }
            }
            fn push_mission(steps: &mut Vec<JourneyStep>, id: &str, why: &str) {
                if let Some(m) = MISSIONS.iter().find(|m| m.id == id) {
                    steps.push(JourneyStep {
                        kind: "Mission",
                        label: mission_short_label(m),
                        href: format!("../missions#{}", m.id),
                        why: why.to_string(),
                    });
                }
            }
            fn push_record(
                steps: &mut Vec<JourneyStep>,
                col_slug: &str,
                rec_label: &str,
                why: &str,
            ) {
                if let Some(col) = COLLECTIONS.iter().find(|c| c.slug == col_slug) {
                    if let Some((lbl, n_str, _)) =
                        col.entries.iter().find(|(lbl, _, _)| *lbl == rec_label)
                    {
                        steps.push(JourneyStep {
                            kind: "Record",
                            label: (*lbl).to_string(),
                            href: format!("../{}", n_str),
                            why: why.to_string(),
                        });
                    }
                }
            }

            match (norm_interest, norm_level) {
                ("cryptography", "beginner") => {
                    route_heading = "Cryptography (Beginner) — Recommended Journey".to_string();
                    route_summary = "Start with why balanced semiprimes underpin RSA, explore the RSA Collection, and inspect RSA-100.".to_string();
                    push_topic(&mut steps, "rsa", "Core semiprime hardness intuition");
                    push_collection(
                        &mut steps,
                        "rsa",
                        "Shared collection with RSA Challenge benchmarks",
                    );
                    push_record(
                        &mut steps,
                        "rsa",
                        "RSA-100",
                        "First 100-digit RSA Challenge milestone (1991)",
                    );
                    push_guide(
                        &mut steps,
                        "rsa",
                        "Structured reading path for RSA benchmarks",
                    );
                    steps.push(JourneyStep {
                        kind: "Path",
                        label: "Cryptography Path".to_string(),
                        href: "../paths#path-crypto".to_string(),
                        why: "End-to-end Cryptography exploration route".to_string(),
                    });
                    graph_signals.push("Shared collection: rsa".to_string());
                    graph_signals.push("Matching topic: rsa -> RSA Research Guide".to_string());
                }
                ("cryptography", "intermediate") => {
                    route_heading = "Cryptography (Intermediate) — Recommended Journey".to_string();
                    route_summary = "Bridge MPQS-era RSA-100 to GNFS-era RSA-155 through Mission 1 and the GNFS topic.".to_string();
                    push_topic(&mut steps, "rsa", "Shared RSA semiprime foundation");
                    push_collection(&mut steps, "rsa", "Full RSA Challenge progression");
                    push_record(&mut steps, "rsa", "RSA-100", "1991 MPQS baseline");
                    push_mission(
                        &mut steps,
                        "mission-1",
                        "Investigates why GNFS beat MPQS on RSA-140",
                    );
                    push_topic(&mut steps, "gnfs", "Shared method on RSA-130..155");
                    push_record(&mut steps, "rsa", "RSA-155", "1999 512-bit GNFS landmark");
                    graph_signals.push("Shared collection: rsa".to_string());
                    graph_signals.push("Shared mission: Mission 1 (RSA-140)".to_string());
                    graph_signals.push("Shared method: gnfs".to_string());
                }
                ("cryptography", "advanced") => {
                    route_heading = "Cryptography (Advanced) — Recommended Journey".to_string();
                    route_summary = "Dive straight into the QS-to-GNFS crossover, Mission 1, and 512-bit RSA-155.".to_string();
                    push_topic(
                        &mut steps,
                        "gnfs",
                        "Subexponential L_n[1/3, c] sieve mechanics",
                    );
                    push_mission(
                        &mut steps,
                        "mission-1",
                        "Algorithm-selection case study on RSA-140",
                    );
                    steps.push(JourneyStep {
                        kind: "Compare",
                        label: "Compare: QS vs GNFS".to_string(),
                        href: "../compare".to_string(),
                        why: "Side-by-side ~110-120 digit crossover analysis".to_string(),
                    });
                    push_guide(&mut steps, "gnfs", "Deep-dive GNFS research guide");
                    push_record(
                        &mut steps,
                        "rsa",
                        "RSA-155",
                        "512-bit GNFS record in live FactorDB",
                    );
                    steps.push(JourneyStep {
                        kind: "Track",
                        label: "Advanced Factoring Track".to_string(),
                        href: "../learn/advanced".to_string(),
                        why: "Case studies and algorithm-choice challenges".to_string(),
                    });
                    graph_signals.push("Shared topic: gnfs".to_string());
                    graph_signals.push("Matching guide: GNFS Research Guide".to_string());
                    graph_signals.push("Method comparison: QS vs GNFS".to_string());
                }
                ("factorization", "beginner") => {
                    route_heading =
                        "Factorization Algorithms (Beginner) — Recommended Journey".to_string();
                    route_summary = "Learn classic small-and-medium integer factoring methods before moving to sieves.".to_string();
                    push_topic(
                        &mut steps,
                        "pollard",
                        "Birthday-paradox cycle detection (O(n^(1/4)))",
                    );
                    push_topic(
                        &mut steps,
                        "dixon",
                        "Congruence of squares x^2 = y^2 (mod n)",
                    );
                    push_topic(
                        &mut steps,
                        "squfof",
                        "O(1)-space continued-fraction form reduction",
                    );
                    steps.push(JourneyStep {
                        kind: "Wizard",
                        label: "Algorithm Selection Wizard".to_string(),
                        href: "../explore/which-algorithm".to_string(),
                        why: "Match input size & constraints to a factoring engine".to_string(),
                    });
                    steps.push(JourneyStep {
                        kind: "Path",
                        label: "Factorization Path".to_string(),
                        href: "../paths#path-factor".to_string(),
                        why: "Ordered progression from Rho to GNFS".to_string(),
                    });
                    graph_signals
                        .push("Shared factoring topics: pollard, dixon, squfof".to_string());
                    graph_signals.push("Interactive selection: Algorithm Wizard".to_string());
                }
                ("factorization", "intermediate") => {
                    route_heading =
                        "Factorization Algorithms (Intermediate) — Recommended Journey".to_string();
                    route_summary =
                        "See why Lenstra's ECM replaced Pollard p - 1 for 20-to-60-digit factors."
                            .to_string();
                    push_topic(
                        &mut steps,
                        "pollard-p1",
                        "Fixed-group smooth p - 1 factoring",
                    );
                    push_topic(&mut steps, "ecm", "Random elliptic curve group orders");
                    push_record(
                        &mut steps,
                        "cunningham",
                        "CF-32d",
                        "Medium-factor ECM showcase record",
                    );
                    push_mission(&mut steps, "mission-2", "Compares p - 1 vs ECM directly");
                    push_guide(&mut steps, "ecm", "Structured ECM research guide");
                    graph_signals.push("Shared mission: Mission 2 (ECM vs p - 1)".to_string());
                    graph_signals.push("Matching guide: ECM Research Guide".to_string());
                    graph_signals.push("Featured record: CF-32d".to_string());
                }
                ("factorization", "advanced") => {
                    route_heading =
                        "Factorization Algorithms (Advanced) — Recommended Journey".to_string();
                    route_summary = "Compare sieve regimes and trace the GNFS takeover from RSA-130 to RSA-155.".to_string();
                    steps.push(JourneyStep {
                        kind: "Compare",
                        label: "Compare: QS vs GNFS".to_string(),
                        href: "../compare".to_string(),
                        why: "Memory, complexity, and crossover trade-offs".to_string(),
                    });
                    push_topic(
                        &mut steps,
                        "gnfs",
                        "Algebraic & rational smoothness sieving",
                    );
                    push_mission(&mut steps, "mission-1", "RSA-140 decision reasoning");
                    steps.push(JourneyStep {
                        kind: "Timeline",
                        label: "Historical Breakthroughs Timeline".to_string(),
                        href: "../timeline".to_string(),
                        why: "1981-2005 sieve milestones".to_string(),
                    });
                    push_record(&mut steps, "rsa", "RSA-155", "512-bit GNFS landmark");
                    graph_signals.push("Shared topic: gnfs".to_string());
                    graph_signals.push("Shared mission: Mission 1 (RSA-140)".to_string());
                    graph_signals.push("Historical milestone: Timeline".to_string());
                }
                ("primes", "beginner") => {
                    route_heading = "Prime Discovery (Beginner) — Recommended Journey".to_string();
                    route_summary = "Explore Mersenne primes, Lucas's 1876 proof on M127, and the Prime Discovery Path.".to_string();
                    push_topic(
                        &mut steps,
                        "mersenne",
                        "2^p - 1 structure and Lucas-Lehmer test",
                    );
                    push_record(
                        &mut steps,
                        "mersenne",
                        "M127",
                        "Lucas 1876 39-digit Mersenne prime",
                    );
                    steps.push(JourneyStep {
                        kind: "Path",
                        label: "Prime Discovery Path".to_string(),
                        href: "../paths#path-primes".to_string(),
                        why: "Curated route through Mersenne primes".to_string(),
                    });
                    steps.push(JourneyStep {
                        kind: "Investigation",
                        label: "Investigation: M127".to_string(),
                        href: "../missions#investigation-m127".to_string(),
                        why: "Guided investigation of Lucas-Lehmer primality".to_string(),
                    });
                    steps.push(JourneyStep {
                        kind: "Timeline",
                        label: "Timeline Milestone (1876)".to_string(),
                        href: "../timeline".to_string(),
                        why: "Historical context for M127".to_string(),
                    });
                    graph_signals.push("Shared collection: mersenne".to_string());
                    graph_signals.push("Featured record: M127".to_string());
                    graph_signals.push("Related investigation: M127".to_string());
                }
                ("primes", _) => {
                    route_heading = format!(
                        "Prime Discovery ({}) — Recommended Journey",
                        if norm_level == "advanced" {
                            "Advanced"
                        } else {
                            "Intermediate"
                        }
                    );
                    route_summary = "Contrast composite Mersenne numbers like M67 with prime records like M127.".to_string();
                    push_collection(&mut steps, "mersenne", "Full M11..M127 collection");
                    push_record(
                        &mut steps,
                        "mersenne",
                        "M67",
                        "Cole's 1903 silent chalkboard proof",
                    );
                    push_record(&mut steps, "mersenne", "M127", "Lucas 1876 39-digit prime");
                    push_topic(
                        &mut steps,
                        "mersenne",
                        "Lucas-Lehmer test & even perfect numbers",
                    );
                    steps.push(JourneyStep {
                        kind: "Investigation",
                        label: "Investigation: M127".to_string(),
                        href: "../missions#investigation-m127".to_string(),
                        why: "Deep dive into M127's historical impact".to_string(),
                    });
                    steps.push(JourneyStep {
                        kind: "Timeline",
                        label: "Historical Breakthroughs Timeline".to_string(),
                        href: "../timeline".to_string(),
                        why: "1876-1903 prime & factoring milestones".to_string(),
                    });
                    graph_signals.push("Shared collection: mersenne".to_string());
                    graph_signals.push("Featured records: M67, M127".to_string());
                }
                _ => {
                    route_heading = format!(
                        "Number Theory ({}) — Recommended Journey",
                        match norm_level {
                            "beginner" => "Beginner",
                            "advanced" => "Advanced",
                            _ => "Intermediate",
                        }
                    );
                    route_summary = "Trace Fermat numbers from Euler's F5 proof to Cunningham lifecycle states (P, PRP, CF, FF).".to_string();
                    push_topic(&mut steps, "fermat", "Double-exponential F_k = 2^(2^k) + 1");
                    push_record(&mut steps, "fermat", "F5", "Euler 1732: 641 * 6700417");
                    push_record(
                        &mut steps,
                        "fermat",
                        "F6",
                        "Landry 1880 / Pollard p - 1 showcase",
                    );
                    push_collection(
                        &mut steps,
                        "cunningham",
                        "Lifecycle Spotlight: P, PRP, CF, FF",
                    );
                    push_mission(
                        &mut steps,
                        "mission-3",
                        "Three-century arc from F5 to Cunningham",
                    );
                    steps.push(JourneyStep {
                        kind: "Path",
                        label: "Fermat & Cunningham Path".to_string(),
                        href: "../paths#path-fermat".to_string(),
                        why: "Connected algebraic factorization route".to_string(),
                    });
                    graph_signals.push("Shared collections: fermat, cunningham".to_string());
                    graph_signals
                        .push("Shared mission: Mission 3 (Euler -> Cunningham)".to_string());
                }
            }
        }

        if !surprise {
            for workspace in workbenches_for_topics(workbench_interest_topics(norm_interest))
                .into_iter()
                .take(3)
            {
                let shared_topic_score = workspace
                    .topics
                    .iter()
                    .filter(|topic| workbench_interest_topics(norm_interest).contains(topic))
                    .count()
                    * WEIGHT_SHARED_TOPIC;
                steps.push(JourneyStep {
                    kind: "Research Workbench",
                    label: format!("{} Workbench", workspace.title),
                    href: format!("../workbench/{}?level={norm_level}", workspace.slug),
                    why: format!(
                        "Shared Topic (+{shared_topic_score}); {} level carried forward",
                        track_level_label(norm_level)
                    ),
                });
            }
            if steps.iter().any(|step| step.kind == "Research Workbench") {
                graph_signals.push(
                    "Research Workbenches ranked by shared topics; selected difficulty is preserved"
                        .to_string(),
                );
            }
        }

        let mut step_rows = String::new();
        for (i, s) in steps.iter().enumerate() {
            step_rows.push_str(&format!(
                "<tr><td><strong>{}</strong></td><td><span class=\"pill\">{}</span></td><td><a href=\"{}\"><strong>{}</strong></a></td><td class=\"muted\">{}</td></tr>",
                i + 1,
                html_escape(s.kind),
                html_escape(&s.href),
                html_escape(&s.label),
                html_escape(&s.why),
            ));
        }
        let signal_items: String = graph_signals
            .iter()
            .map(|sig| format!("<li>{}</li>", html_escape(sig)))
            .collect::<Vec<_>>()
            .join("");

        format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Recommendation Engine — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../../factordb">&larr; FactorDB Index</a>
      <h1>Interactive Recommendation Engine</h1>
      <p class="muted">Enter the FactorDB knowledge graph by intent: pick a topic area and experience level, or try Surprise Me</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="../map">Knowledge Map</a>
      <a class="pill" href="../tracks">Learning Tracks</a>
      <a class="pill" href="journey">Personalized Journeys</a>
      <a class="pill" href="which-algorithm">Wizard</a>
      <a class="pill" href="../paths">Paths</a>
      <a class="pill" href="../missions">Missions</a>
      <a class="pill" href="../guides">Guides</a>
      <a class="pill" href="../map#workbenches">Research Workbenches</a>
    </div>
  </header>

  <section class="panel">
    <h2>1. Choose Your Focus</h2>
    <form class="wizard-form" method="get" action="recommend">
      <div class="wizard-grid">
        <label>
          <span class="label">What are you interested in?</span>
          <select name="interest">
            <option value="cryptography"{}>Cryptography</option>
            <option value="factorization"{}>Factorization Algorithms</option>
            <option value="primes"{}>Prime Discovery</option>
            <option value="number-theory"{}>Number Theory</option>
          </select>
        </label>
        <label>
          <span class="label">Experience Level</span>
          <select name="level">
            <option value="beginner"{}>Beginner</option>
            <option value="intermediate"{}>Intermediate</option>
            <option value="advanced"{}>Advanced</option>
          </select>
        </label>
      </div>
      <div style="margin-top:0.9rem;display:flex;gap:0.5rem;align-items:center;flex-wrap:wrap;">
        <button type="submit">Build My Journey</button>
        <button type="submit" name="mode" value="surprise">Surprise Me</button>
        <a class="pill" href="recommend">Reset</a>
      </div>
    </form>
  </section>

  <section class="panel">
    <h2>2. {}</h2>
    <p class="muted">{}</p>
    <table>
      <thead><tr><th>Step</th><th>Type</th><th>Destination</th><th>Graph Rationale</th></tr></thead>
      <tbody>{step_rows}</tbody>
    </table>
  </section>

  <section class="panel">
    <h2>3. Why These Recommendations?</h2>
    <p class="muted">This route is assembled deterministically from FactorDB's knowledge graph edges:</p>
    <ul>{signal_items}</ul>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;margin-top:0.75rem;">
      <a class="pill" href="../map">Explore Full Knowledge Map</a>
      <a class="pill" href="../compare">Compare Algorithms</a>
      <a class="pill" href="../timeline">Historical Timeline</a>
    </div>
  </section>
</main>
</body>
</html>"##,
            sel(norm_interest, "cryptography"),
            sel(norm_interest, "factorization"),
            sel(norm_interest, "primes"),
            sel(norm_interest, "number-theory"),
            sel(norm_level, "beginner"),
            sel(norm_level, "intermediate"),
            sel(norm_level, "advanced"),
            html_escape(&route_heading),
            html_escape(&route_summary),
        )
    }

    pub fn render_explore_journey_html(
        &self,
        interest: &str,
        depth: &str,
        difficulty: &str,
    ) -> String {
        #[derive(Clone, Copy)]
        enum JourneyNode {
            Track(&'static str),
            Topic(&'static str),
            Collection(&'static str),
            Guide(&'static str),
            Record(&'static str),
            Mission(&'static str),
            M127Investigation,
            Timeline(&'static str),
            Compare(&'static str),
            Wizard,
            Path(&'static str, &'static str),
            Map,
        }

        #[derive(Clone, Copy)]
        struct JourneyStepSpec {
            node: JourneyNode,
            why: &'static str,
        }

        struct JourneyStep {
            kind: &'static str,
            label: String,
            href: String,
            why: &'static str,
        }

        fn resolve_step(
            node: JourneyNode,
            track_level: &str,
            why: &'static str,
        ) -> Option<JourneyStep> {
            let (kind, label, href) = match node {
                JourneyNode::Track(slug) => {
                    let track = TRACKS.iter().find(|track| track.slug == slug)?;
                    (
                        "Learning track",
                        track.title.to_string(),
                        format!("../tracks/{slug}?level={track_level}"),
                    )
                }
                JourneyNode::Topic(slug) => {
                    let topic = TOPIC_DEFS.iter().find(|topic| topic.slug == slug)?;
                    (
                        "Topic",
                        topic_pill_label(topic.slug, topic.title),
                        format!("../topics/{slug}"),
                    )
                }
                JourneyNode::Collection(slug) => {
                    let collection = COLLECTIONS
                        .iter()
                        .find(|collection| collection.slug == slug)?;
                    (
                        "Collection",
                        collection_pill_label(collection.slug, collection.title),
                        format!("../collections/{slug}"),
                    )
                }
                JourneyNode::Guide(slug) => {
                    let guide = RESEARCH_GUIDES.iter().find(|guide| guide.slug == slug)?;
                    (
                        "Research guide",
                        guide_pill_label(guide.slug, guide.title),
                        format!("../guides/{slug}"),
                    )
                }
                JourneyNode::Record(label) => {
                    let (record_label, n, _) = workspace_record_by_label(label)?;
                    ("Record", record_label.to_string(), format!("../{n}"))
                }
                JourneyNode::Mission(id) => {
                    let mission = MISSIONS.iter().find(|mission| mission.id == id)?;
                    (
                        "Research mission",
                        mission_short_label(mission),
                        format!("../missions#{id}"),
                    )
                }
                JourneyNode::M127Investigation => (
                    "Investigation",
                    "Investigation: Why M127 Was Important".to_string(),
                    "../missions#investigation-m127".to_string(),
                ),
                JourneyNode::Timeline(year) => (
                    "Timeline",
                    format!("Timeline milestone ({year})"),
                    format!("../timeline#milestone-{year}"),
                ),
                JourneyNode::Compare(comparison) => {
                    let label = match comparison {
                        "pm1-vs-ecm" => "Compare: Pollard p - 1 vs ECM",
                        "qs-vs-gnfs" => "Compare: QS vs GNFS",
                        _ => return None,
                    };
                    (
                        "Comparison",
                        label.to_string(),
                        format!("../compare#comparison-{comparison}"),
                    )
                }
                JourneyNode::Wizard => (
                    "Tool",
                    "Algorithm Selection Wizard".to_string(),
                    "../explore/which-algorithm".to_string(),
                ),
                JourneyNode::Path(slug, label) => (
                    "Exploration path",
                    label.to_string(),
                    format!("../paths#{slug}"),
                ),
                JourneyNode::Map => (
                    "Knowledge map",
                    "Knowledge Map".to_string(),
                    "../map".to_string(),
                ),
            };

            Some(JourneyStep {
                kind,
                label,
                href,
                why,
            })
        }

        const CRYPTO_STEPS: &[JourneyStepSpec] = &[
            JourneyStepSpec {
                node: JourneyNode::Track("foundations"),
                why: "Start with the shared number-theory and factoring foundations.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("rsa"),
                why: "Learn why balanced semiprimes anchor public-key cryptography.",
            },
            JourneyStepSpec {
                node: JourneyNode::Collection("rsa"),
                why: "Follow the connected RSA Challenge benchmark collection.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("RSA-100"),
                why: "Begin with the first 100-digit RSA Challenge milestone.",
            },
            JourneyStepSpec {
                node: JourneyNode::Mission("mission-1"),
                why: "Work through the algorithm choice behind RSA-140.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("gnfs"),
                why: "See how GNFS crossed the RSA-130 threshold and scaled further.",
            },
            JourneyStepSpec {
                node: JourneyNode::Compare("qs-vs-gnfs"),
                why: "Compare the sieve regimes at their practical crossover.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("RSA-155"),
                why: "Inspect the 512-bit GNFS landmark in the RSA collection.",
            },
            JourneyStepSpec {
                node: JourneyNode::Map,
                why: "Continue from the connected topics, records, and methods.",
            },
        ];
        const PRIME_STEPS: &[JourneyStepSpec] = &[
            JourneyStepSpec {
                node: JourneyNode::Topic("mersenne"),
                why: "Start with Mersenne structure and the Lucas-Lehmer test.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("M127"),
                why: "Open the 39-digit Mersenne prime proved by Lucas.",
            },
            JourneyStepSpec {
                node: JourneyNode::Timeline("1876"),
                why: "Place Lucas's proof in its historical context.",
            },
            JourneyStepSpec {
                node: JourneyNode::M127Investigation,
                why: "Investigate why M127 shaped prime discovery for decades.",
            },
            JourneyStepSpec {
                node: JourneyNode::Collection("mersenne"),
                why: "Compare the connected Mersenne prime and composite records.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("M67"),
                why: "Contrast M127 with Cole's 1903 Mersenne factorization.",
            },
            JourneyStepSpec {
                node: JourneyNode::Path("path-primes", "Prime Discovery Path"),
                why: "Follow the broader curated route through prime milestones.",
            },
            JourneyStepSpec {
                node: JourneyNode::Track("foundations"),
                why: "Build further context with the Foundations curriculum.",
            },
            JourneyStepSpec {
                node: JourneyNode::Map,
                why: "Explore the wider prime, method, and record connections.",
            },
        ];
        const CRYPTO_BEGINNER_STEPS: &[JourneyStepSpec] = &[
            JourneyStepSpec {
                node: JourneyNode::Track("foundations"),
                why: "Start with the accessible number-theory and factoring foundations.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("rsa"),
                why: "Understand the semiprime idea behind RSA.",
            },
            JourneyStepSpec {
                node: JourneyNode::Collection("rsa"),
                why: "Browse the RSA Challenge from its earliest benchmarks.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("RSA-100"),
                why: "Open the first 100-digit challenge record.",
            },
            JourneyStepSpec {
                node: JourneyNode::Wizard,
                why: "Use the algorithm wizard to explore a guided method choice.",
            },
            JourneyStepSpec {
                node: JourneyNode::Guide("rsa"),
                why: "Use the RSA research guide for additional context.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("RSA-110"),
                why: "Continue with the next RSA Challenge benchmark.",
            },
            JourneyStepSpec {
                node: JourneyNode::Map,
                why: "Explore the connected topics and records when ready.",
            },
        ];
        const CRYPTO_ADVANCED_STEPS: &[JourneyStepSpec] = &[
            JourneyStepSpec {
                node: JourneyNode::Record("RSA-129"),
                why: "Begin at the final major MPQS-era RSA Challenge record.",
            },
            JourneyStepSpec {
                node: JourneyNode::Mission("mission-1"),
                why: "Analyze the algorithm choice behind RSA-140.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("gnfs"),
                why: "Trace the GNFS crossover and its asymptotic advantage.",
            },
            JourneyStepSpec {
                node: JourneyNode::Compare("qs-vs-gnfs"),
                why: "Compare QS and GNFS at their practical crossover.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("RSA-155"),
                why: "Inspect the 512-bit GNFS landmark.",
            },
            JourneyStepSpec {
                node: JourneyNode::Guide("gnfs"),
                why: "Read the GNFS research guide for deeper algorithm details.",
            },
            JourneyStepSpec {
                node: JourneyNode::Track("rsa-gnfs"),
                why: "Continue into the advanced RSA and GNFS curriculum.",
            },
            JourneyStepSpec {
                node: JourneyNode::Map,
                why: "Explore the full graph of related methods and records.",
            },
        ];
        const FACTORIZATION_STEPS: &[JourneyStepSpec] = &[
            JourneyStepSpec {
                node: JourneyNode::Wizard,
                why: "Choose an algorithm using input size and factor hints.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("pollard"),
                why: "Begin with Pollard Rho's cycle-based factor discovery.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("pollard-p1"),
                why: "See how smooth p - 1 group orders can reveal a factor.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("ecm"),
                why: "Follow ECM's use of varying elliptic-curve group orders.",
            },
            JourneyStepSpec {
                node: JourneyNode::Compare("pm1-vs-ecm"),
                why: "Compare ECM with the fixed-group limitation of p - 1.",
            },
            JourneyStepSpec {
                node: JourneyNode::Mission("mission-2"),
                why: "Apply the comparison to medium-factor discovery.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("gnfs"),
                why: "Finish by seeing when large-input sieving becomes appropriate.",
            },
        ];
        const FACTORIZATION_DEEP_STEPS: &[JourneyStepSpec] = &[
            JourneyStepSpec {
                node: JourneyNode::Track("foundations"),
                why: "Establish prerequisites before comparing factoring methods.",
            },
            JourneyStepSpec {
                node: JourneyNode::Track("factorization"),
                why: "Use the adaptive track to connect methods and records.",
            },
            JourneyStepSpec {
                node: JourneyNode::Wizard,
                why: "Choose an algorithm using input size and factor hints.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("pollard"),
                why: "Begin with Pollard Rho's cycle-based factor discovery.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("pollard-p1"),
                why: "See how smooth p - 1 group orders can reveal a factor.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("ecm"),
                why: "Follow ECM's use of varying elliptic-curve group orders.",
            },
            JourneyStepSpec {
                node: JourneyNode::Compare("pm1-vs-ecm"),
                why: "Compare ECM with the fixed-group limitation of p - 1.",
            },
            JourneyStepSpec {
                node: JourneyNode::Mission("mission-2"),
                why: "Apply the comparison to medium-factor discovery.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("gnfs"),
                why: "See when large-input sieving becomes appropriate.",
            },
            JourneyStepSpec {
                node: JourneyNode::Compare("qs-vs-gnfs"),
                why: "Extend the comparison to the QS-to-GNFS crossover.",
            },
        ];
        const FACTORIZATION_BEGINNER_STEPS: &[JourneyStepSpec] = &[
            JourneyStepSpec {
                node: JourneyNode::Track("foundations"),
                why: "Establish the basic concepts before comparing methods.",
            },
            JourneyStepSpec {
                node: JourneyNode::Wizard,
                why: "Use input size and factor hints to choose a starting method.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("pollard"),
                why: "Start with Pollard Rho's cycle-based method.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("pollard-p1"),
                why: "Explore the p - 1 method's smoothness intuition.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("ecm"),
                why: "See how ECM generalizes the smoothness idea.",
            },
            JourneyStepSpec {
                node: JourneyNode::Mission("mission-2"),
                why: "Apply the comparison to medium-size factors.",
            },
            JourneyStepSpec {
                node: JourneyNode::Track("factorization"),
                why: "Continue through the guided factorization curriculum.",
            },
        ];
        const FACTORIZATION_ADVANCED_STEPS: &[JourneyStepSpec] = &[
            JourneyStepSpec {
                node: JourneyNode::Track("factorization"),
                why: "Start with the advanced factorization curriculum.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("ecm"),
                why: "Review output-sensitive factor discovery with ECM.",
            },
            JourneyStepSpec {
                node: JourneyNode::Compare("pm1-vs-ecm"),
                why: "Compare ECM with Pollard p - 1's fixed-group limitation.",
            },
            JourneyStepSpec {
                node: JourneyNode::Mission("mission-2"),
                why: "Apply the comparison to medium-factor discovery.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("gnfs"),
                why: "Move from factor-size-sensitive ECM to large-input sieving.",
            },
            JourneyStepSpec {
                node: JourneyNode::Compare("qs-vs-gnfs"),
                why: "Compare the leading classical sieve approaches.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("RSA-155"),
                why: "Inspect a landmark record factored with GNFS.",
            },
            JourneyStepSpec {
                node: JourneyNode::Map,
                why: "Explore the full graph of connected algorithms and records.",
            },
        ];
        const NUMBER_THEORY_STEPS: &[JourneyStepSpec] = &[
            JourneyStepSpec {
                node: JourneyNode::Track("foundations"),
                why: "Start with shared concepts and computational number theory.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("fermat"),
                why: "Explore Fermat numbers and their restricted prime divisors.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("F5"),
                why: "See Euler's factorization of the first composite Fermat number.",
            },
            JourneyStepSpec {
                node: JourneyNode::Timeline("1732"),
                why: "Connect F5 to Euler's 1732 proof.",
            },
            JourneyStepSpec {
                node: JourneyNode::Collection("fermat"),
                why: "Follow related Fermat-number examples and factoring methods.",
            },
            JourneyStepSpec {
                node: JourneyNode::Mission("mission-3"),
                why: "Trace the historical path from F5 to Cunningham records.",
            },
            JourneyStepSpec {
                node: JourneyNode::Topic("mersenne"),
                why: "Compare another structured family linked to prime discovery.",
            },
            JourneyStepSpec {
                node: JourneyNode::Record("M127"),
                why: "Inspect the Mersenne prime with a 75-year record.",
            },
            JourneyStepSpec {
                node: JourneyNode::Collection("cunningham"),
                why: "See prime, probable-prime, and factorization states together.",
            },
            JourneyStepSpec {
                node: JourneyNode::Map,
                why: "Explore connected topics, records, and methods.",
            },
        ];

        let norm_interest = match interest.trim().to_ascii_lowercase().as_str() {
            "cryptography" | "factorization" | "primes" | "number-theory" => {
                interest.trim().to_ascii_lowercase()
            }
            _ => "cryptography".to_string(),
        };
        let norm_depth = match depth.trim().to_ascii_lowercase().as_str() {
            "quick" | "standard" | "deep" => depth.trim().to_ascii_lowercase(),
            _ => "standard".to_string(),
        };
        let depth_default_difficulty = match norm_depth.as_str() {
            "quick" => "beginner",
            "deep" => "advanced",
            _ => "intermediate",
        };
        let difficulty_omitted = difficulty.trim().is_empty();
        let norm_difficulty = match difficulty.trim().to_ascii_lowercase().as_str() {
            "" => depth_default_difficulty.to_string(),
            "beginner" | "intermediate" | "advanced" => difficulty.trim().to_ascii_lowercase(),
            _ => "intermediate".to_string(),
        };
        let depth_label = match norm_depth.as_str() {
            "quick" => "Quick Tour",
            "deep" => "Deep Dive",
            _ => "Standard Journey",
        };
        let difficulty_label = track_level_label(&norm_difficulty);
        let duration = match norm_depth.as_str() {
            "quick" => "~15 minutes",
            "deep" => "2+ hours",
            _ => "~45 minutes",
        };
        let track_level = norm_difficulty.as_str();
        let interest_label = match norm_interest.as_str() {
            "factorization" => "Factorization Algorithms",
            "primes" => "Prime Discovery",
            "number-theory" => "Number Theory",
            _ => "Cryptography",
        };
        let (profile, topic_slugs): (&[JourneyStepSpec], &[&str]) =
            match (norm_interest.as_str(), norm_difficulty.as_str()) {
                ("cryptography", "beginner") => (CRYPTO_BEGINNER_STEPS, &["rsa", "gnfs"]),
                ("cryptography", "advanced") => (CRYPTO_ADVANCED_STEPS, &["rsa", "gnfs"]),
                ("factorization", "beginner") => (
                    FACTORIZATION_BEGINNER_STEPS,
                    &["pollard", "pollard-p1", "ecm"],
                ),
                ("factorization", "advanced") if norm_depth == "deep" && difficulty_omitted => (
                    FACTORIZATION_DEEP_STEPS,
                    &["pollard", "pollard-p1", "ecm", "gnfs"],
                ),
                ("factorization", "advanced") => (
                    FACTORIZATION_ADVANCED_STEPS,
                    &["ecm", "gnfs", "qs", "pollard-p1"],
                ),
                ("factorization", _) if norm_depth == "deep" => (
                    FACTORIZATION_DEEP_STEPS,
                    &["pollard", "pollard-p1", "ecm", "gnfs"],
                ),
                ("factorization", _) => (
                    FACTORIZATION_STEPS,
                    &["pollard", "pollard-p1", "ecm", "gnfs"],
                ),
                ("primes", _) => (PRIME_STEPS, &["mersenne"]),
                ("number-theory", _) => (NUMBER_THEORY_STEPS, &["fermat", "mersenne"]),
                _ => (CRYPTO_STEPS, &["rsa", "gnfs"]),
            };
        let step_limit = match norm_depth.as_str() {
            "quick" => 4,
            "standard" => 7,
            _ => usize::MAX,
        };
        let steps: Vec<JourneyStep> = profile
            .iter()
            .take(step_limit)
            .map(|spec| {
                resolve_step(spec.node, track_level, spec.why)
                    .expect("journey step must reference a registered FactorDB node")
            })
            .collect();

        let mut graph_recommendations = Vec::new();
        for slug in topic_slugs {
            let topic = TOPIC_DEFS
                .iter()
                .find(|topic| topic.slug == *slug)
                .expect("journey interest must reference a registered graph topic");
            for mut recommendation in recommend_for_topic_at_level(topic, &norm_difficulty) {
                if strip_level_fit_contribution(&mut recommendation, &norm_difficulty) {
                    continue;
                }
                push_workspace_rec(&mut graph_recommendations, recommendation);
            }
        }
        apply_level_fit(&mut graph_recommendations, &norm_difficulty, "../");
        graph_recommendations
            .sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
        graph_recommendations = select_level_fit_recommendations(&graph_recommendations, 3);

        let step_rows = steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                format!(
                    "<li class=\"journey-step\"><div><span class=\"journey-kind\">Step {} · {}</span><br><a href=\"{}\"><strong>{}</strong></a></div><p>{}</p></li>",
                    index + 1,
                    html_escape(step.kind),
                    html_escape(&step.href),
                    html_escape(&step.label),
                    html_escape(step.why),
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let graph_rows = graph_recommendations
            .iter()
            .map(|recommendation| {
                format!(
                    "<li><a href=\"{}\"><strong>{}</strong></a><p>{} · graph score {}</p></li>",
                    html_escape(&recommendation.href),
                    html_escape(&recommendation.label),
                    html_escape(&recommendation.reason),
                    recommendation.score,
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let selected = |current: &str, expected: &str| -> &'static str {
            if current == expected {
                " selected"
            } else {
                ""
            }
        };
        let bookmark_href = format!(
            "journey?interest={}&depth={}&difficulty={}",
            norm_interest, norm_depth, norm_difficulty
        );
        let bookmark_path = format!(
            "/factordb/explore/journey?interest={}&depth={}&difficulty={}",
            norm_interest, norm_depth, norm_difficulty
        );

        format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Personalized Exploration Journeys, FactorDB</title>
<style>{FACTORDB_CSS}
.journey-steps {{ margin: 0; padding-left: 1.65rem; }}
.journey-step {{ padding: 0.7rem 0.45rem; border-bottom: 1px solid var(--border); }}
.journey-step:last-child {{ border-bottom: 0; }}
.journey-kind {{ color: var(--muted); font-size: 0.82rem; font-weight: 600; }}
.journey-step p {{ margin: 0.25rem 0 0; color: var(--muted); font-size: 0.9rem; }}
.journey-share {{ overflow-wrap: anywhere; }}
.journey-steps a:focus-visible, .journey-share a:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 3px; border-radius: 2px; }}
@media (max-width: 640px) {{
  .journey-page .top {{ display: block; }}
  .journey-page .workspace-header-links {{ margin-top: 0.75rem; }}
}}
</style>{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap journey-page">
  <header class="top">
    <div>
      <a class="muted" href="../../factordb">&larr; FactorDB Index</a>
      <h1>Personalized Exploration Journeys</h1>
      <p class="muted">Choose an interest, time budget, and difficulty to build a shareable route through FactorDB's connected learning content.</p>
    </div>
    <nav class="workspace-header-links" aria-label="Related FactorDB pages">
      <a class="pill" href="../map">Knowledge Map</a>
      <a class="pill" href="../tracks">Learning Tracks</a>
      <a class="pill" href="recommend">Recommendations</a>
      <a class="pill" href="../paths">Exploration Paths</a>
    </nav>
  </header>

  <section class="panel">
    <h2>Choose your journey</h2>
    <form class="wizard-form" method="get" action="journey">
      <div class="wizard-grid">
        <label>
          <span class="label">Interest</span>
          <select name="interest">
            <option value="cryptography"{}>Cryptography</option>
            <option value="factorization"{}>Factorization Algorithms</option>
            <option value="primes"{}>Prime Discovery</option>
            <option value="number-theory"{}>Number Theory</option>
          </select>
        </label>
        <label>
          <span class="label">Depth</span>
          <select name="depth">
            <option value="quick"{}>Quick Tour</option>
            <option value="standard"{}>Standard Journey</option>
            <option value="deep"{}>Deep Dive</option>
          </select>
        </label>
        <label>
          <span class="label">Difficulty</span>
          <select name="difficulty">
            <option value="beginner"{}>Beginner</option>
            <option value="intermediate"{}>Intermediate</option>
            <option value="advanced"{}>Advanced</option>
          </select>
        </label>
      </div>
      <div style="margin-top:0.9rem;display:flex;gap:0.5rem;align-items:center;flex-wrap:wrap;">
        <button type="submit">Build journey</button>
        <a class="pill" href="journey">Reset</a>
      </div>
    </form>
  </section>

  <section class="panel">
    <div style="display:flex;justify-content:space-between;align-items:center;gap:0.6rem;flex-wrap:wrap;">
      <h2 style="margin:0;">{}</h2>
      <span class="badge">{}</span>
    </div>
    <p class="muted">An ordered route for {}. Start at the top and follow each link; this page works without JavaScript or an account.</p>
    <ol class="journey-steps">{}</ol>
  </section>

  <section class="panel">
    <h2>Why this journey?</h2>
    <p>Built for <strong>{}</strong> at <strong>{}</strong> depth and <strong>{}</strong> difficulty. Route ordering and linked tracks use that difficulty; matching follow-ups receive a +3 Level Fit bonus.</p>
    <p class="muted">Related destinations are graph-ranked for the selected interest and difficulty:</p>
    <ul class="workspace-recommendations">{}</ul>
  </section>

  <section class="panel journey-share">
    <h2>Continue later</h2>
    <p class="muted">Bookmark or share this URL to reopen the same selections:</p>
    <p><a href="{}"><code>{}</code></a></p>
  </section>
</main>
</body>
</html>"##,
            selected(&norm_interest, "cryptography"),
            selected(&norm_interest, "factorization"),
            selected(&norm_interest, "primes"),
            selected(&norm_interest, "number-theory"),
            selected(&norm_depth, "quick"),
            selected(&norm_depth, "standard"),
            selected(&norm_depth, "deep"),
            selected(&norm_difficulty, "beginner"),
            selected(&norm_difficulty, "intermediate"),
            selected(&norm_difficulty, "advanced"),
            html_escape(&format!("{interest_label} · {depth_label}")),
            html_escape(duration),
            html_escape(interest_label),
            step_rows,
            html_escape(interest_label),
            html_escape(depth_label),
            html_escape(difficulty_label),
            graph_rows,
            html_escape(&bookmark_href),
            html_escape(&bookmark_path),
        )
    }

    pub fn render_guides_index_html(&self) -> String {
        let mut cards = String::new();
        for g in RESEARCH_GUIDES {
            cards.push_str(&format!(
                "<section class=\"panel\"><h2><a href=\"guides/{}\">{}</a></h2><p class=\"muted\">{}</p><a class=\"pill\" href=\"guides/{}\">Start Guide &rarr;</a></section>",
                html_escape(g.slug),
                html_escape(g.title),
                html_escape(g.subtitle),
                html_escape(g.slug),
            ));
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Guided Research Paths — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">&larr; FactorDB Index</a>
      <h1>Guided Research Paths</h1>
      <p class="muted">Curated journeys connecting concepts, historical milestones, records, and CLI experiments</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="explore/recommend">Recommend</a>
      <a class="pill" href="explore/which-algorithm">Algorithm Wizard</a>
      <a class="pill" href="paths">Exploration Paths</a>
      <a class="pill" href="missions">Missions</a>
      <a class="pill" href="map#workbenches">Research Workbenches</a>
      <a class="pill" href="timeline">Timeline</a>
      <a class="pill" href="compare">Compare</a>
    </div>
  </header>
  {cards}
</main>
</body>
</html>"#
        )
    }

    pub fn render_guide_html(&self, slug: &str) -> Result<String, MathError> {
        let guide = RESEARCH_GUIDES
            .iter()
            .find(|g| g.slug.eq_ignore_ascii_case(slug.trim()))
            .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown research guide"))?;

        let mut rec_rows = String::new();
        for (lbl, n_str, role) in guide.records {
            if let Ok(res) = self.lookup(n_str) {
                let st = status_label(res.record.status);
                let n_esc = html_escape(&res.record.n);
                rec_rows.push_str(&format!(
                    "<tr><td><strong>{}</strong></td><td><a href=\"../{n_esc}\">{}d</a></td><td><span class=\"badge badge-{st}\">{st}</span></td><td>{}</td></tr>",
                    html_escape(lbl),
                    res.record.digits,
                    html_escape(role)
                ));
            }
        }
        let concepts_html: String = guide
            .concepts
            .iter()
            .map(|(lbl, href)| {
                format!(
                    "<a class=\"pill\" href=\"{}\">{}</a>",
                    html_escape(href),
                    html_escape(lbl)
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let milestones_html: String = guide
            .milestones
            .iter()
            .map(|m| format!("<li>{}</li>", html_escape(m)))
            .collect::<Vec<_>>()
            .join("");
        let guide_workbenches = workbenches_for_guide(guide.slug);
        let workbench_panel = if guide_workbenches.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"panel\"><h2>Research workbenches</h2><p class=\"muted\">Continue this guide in a graph-connected dossier:</p><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;\">{}</div></section>",
                workbench_links(&guide_workbenches, "../workbench/", "intermediate")
            )
        };

        Ok(format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{} — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../guides">&larr; All Research Guides</a>
      <h1>{}</h1>
      <p class="muted">{}</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="../explore/which-algorithm">Algorithm Wizard</a>
      <a class="pill" href="../timeline">Timeline</a>
      <a class="pill" href="../compare">Compare</a>
      <a class="pill" href="../map#workbenches">Workbenches</a>
    </div>
  </header>
  <section class="panel">
    <h2>1. Start Here</h2>
    <p>{}</p>
  </section>
  <section class="panel">
    <h2>2. Key Concepts</h2>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">{concepts_html}</div>
  </section>
  {workbench_panel}
  <section class="panel">
    <h2>3. Important Records</h2>
    <table>
      <thead><tr><th>Record</th><th>Size</th><th>Status</th><th>Role in Journey</th></tr></thead>
      <tbody>{rec_rows}</tbody>
    </table>
  </section>
  <section class="panel">
    <h2>4. Historical Milestones</h2>
    <ul>{milestones_html}</ul>
    <a class="pill" href="../timeline">Explore Full Timeline &rarr;</a>
  </section>
  <section class="panel">
    <h2>5. Hands-On CLI &amp; Advanced Reading</h2>
    <pre class="tree" style="margin:0.4rem 0 0.75rem;">{}</pre>
    <p>{}</p>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="../learn/advanced">Advanced Track</a>
      <a class="pill" href="../compare">Method Comparisons</a>
    </div>
  </section>
</main>
</body>
</html>"#,
            html_escape(guide.title),
            html_escape(guide.title),
            html_escape(guide.subtitle),
            html_escape(guide.start_here),
            html_escape(guide.cli_cmd),
            html_escape(guide.advanced_reading),
        ))
    }

    pub fn render_missions_html(&self) -> String {
        self.render_missions_html_at_level(None)
    }

    pub fn render_missions_html_at_level(&self, level: Option<&str>) -> String {
        let active_level = normalize_track_level(level.unwrap_or("intermediate"));
        let mut cards = String::new();
        for (idx, m) in MISSIONS.iter().enumerate() {
            let mut rec_pills = String::new();
            for (lbl, n_str) in m.records {
                let st_badge = self
                    .lookup(n_str)
                    .map(|r| {
                        let st = status_label(r.record.status);
                        format!(" <span class=\"badge badge-{st}\">{st}</span>")
                    })
                    .unwrap_or_default();
                rec_pills.push_str(&format!(
                    "<a class=\"pill\" href=\"{}\">{}{}</a> ",
                    html_escape(n_str),
                    html_escape(lbl),
                    st_badge
                ));
            }
            let topic_pills: String = m
                .topics
                .iter()
                .map(|(lbl, href)| {
                    format!(
                        "<a class=\"pill\" href=\"{}\">{}</a>",
                        html_escape(href),
                        html_escape(lbl)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            let next_pills: String = recommend_for_mission_at_level(m, idx, active_level)
                .into_iter()
                .map(|rec| {
                    format!(
                        "<div style=\"padding:0.6rem 0.2rem;border-bottom:1px solid var(--border);\"><div style=\"display:flex;justify-content:space-between;align-items:center;gap:0.45rem;flex-wrap:wrap;\"><a href=\"{}\"><strong>{}</strong></a><span class=\"badge\">Score {}</span></div><p class=\"muted\" style=\"font-size:0.8rem;margin:0.3rem 0 0;\"><strong>Why?</strong> {}</p></div>",
                        html_escape(&rec.href),
                        html_escape(&rec.label),
                        rec.score,
                        html_escape(&rec.reason),
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            let related_workbenches = workbenches_for_mission(m.id);
            let workbench_links = workbench_links(&related_workbenches, "workbench/", active_level);
            cards.push_str(&format!(
                    "<section id=\"{}\" class=\"panel\"><span class=\"muted\">{}</span><h2>{}</h2><p><strong>Context:</strong> {}</p><p><strong>Records to Explore:</strong></p><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;margin-bottom:0.75rem;\">{rec_pills}</div><p><strong>Topics &amp; Tools:</strong></p><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;margin-bottom:0.75rem;\">{topic_pills}</div><div class=\"challenge-box\"><strong>Challenge</strong><p style=\"margin:0.35rem 0 0.5rem;\">{}</p><details class=\"reveal\"><summary>Reveal Answer</summary><div class=\"reveal-body\"><p style=\"margin:0.45rem 0 0;\">{}</p></div></details></div><div class=\"lesson-complete\"><strong>Recommended Follow-ups:</strong><div style=\"display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:0.6rem;margin-top:0.5rem;\">{next_pills}</div></div><div class=\"lesson-complete\"><strong>Research Workbenches:</strong><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;margin-top:0.5rem;\">{workbench_links}</div></div></section>",
                html_escape(m.id),
                html_escape(m.badge),
                html_escape(m.title),
                html_escape(m.context),
                html_escape(m.challenge),
                html_escape(m.answer),
            ));
        }

        let m127_n = "170141183460469231731687303715884105727";
        let m127_badge = self
            .lookup(m127_n)
            .map(|r| {
                let st = status_label(r.record.status);
                format!("<span class=\"badge badge-{st}\">{st}</span>")
            })
            .unwrap_or_default();
        let m127_workbench_href = format!("workbench/mersenne?level={active_level}");
        let level_form = render_level_form(
            "/factordb/missions",
            active_level,
            "Recommendation difficulty",
        );

        format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Research Missions &amp; Investigations, FactorDB</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap" data-slop-allow="oversized-number">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">&larr; FactorDB Index</a>
      <h1>Research Missions &amp; Guided Investigations</h1>
      <p class="muted">Goal-driven journeys connecting records, topics, algorithm comparisons, and historical essays</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="guides">Guides</a>
      <a class="pill" href="tracks">Tracks</a>
      <a class="pill" href="map">Map</a>
      <a class="pill" href="paths">Paths</a>
      <a class="pill" href="explore/recommend">Recommend</a>
      <a class="pill" href="explore/which-algorithm">Wizard</a>
      <a class="pill" href="compare">Compare</a>
      <a class="pill" href="timeline">Timeline</a>
    </div>
  </header>
  {level_form}
  <section class="stats-grid">
    <div class="card"><span class="label">Missions</span><strong>3</strong></div>
    <div class="card"><span class="label">Investigations</span><strong>1</strong></div>
    <div class="card"><span class="label">Mode</span><strong>Zero-JS Self-Check</strong></div>
  </section>
  <section class="panel">
    <h2>Jump To</h2>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="#mission-1">Mission 1: RSA-140</a>
      <a class="pill" href="#mission-2">Mission 2: ECM vs p - 1</a>
      <a class="pill" href="#mission-3">Mission 3: Euler &rarr; Cunningham</a>
      <a class="pill" href="#investigation-m127">Investigation: M127</a>
    </div>
  </section>
  {cards}
  <section id="investigation-m127" class="panel">
    <span class="muted">Guided Investigation</span>
    <h2>Investigate Why M127 Was So Important {m127_badge}</h2>
    <p>Open-ended investigation: use the Mersenne topic, collection, historical essay, and 1876 timeline milestone to piece together why Édouard Lucas's proof of <code>M127 = 2^127 - 1</code> reshaped computational number theory.</p>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;margin-bottom:0.75rem;">
      <a class="pill" href="topics/mersenne">Topic: Mersenne Primes</a>
      <a class="pill" href="collections/mersenne">Collection: Mersenne</a>
      <a class="pill" href="{m127_n}">Record &amp; Essay: M127</a>
      <a class="pill" href="{m127_workbench_href}">Mersenne Research Workbench</a>
      <a class="pill" href="timeline">Timeline: 1876 Milestone</a>
    </div>
    <div class="challenge-box">
      <strong>Investigation Question</strong>
      <p style="margin:0.35rem 0 0.5rem;">Why is M127 a turning point in both primality-proving methods and the pre-computer prime record?</p>
      <details class="reveal">
        <summary>Reveal Answer</summary>
        <div class="reveal-body">
          <p style="margin:0.45rem 0 0;">Lucas proved M127 prime by hand in 1876 using the sequence test that became the deterministic Lucas-Lehmer test. M127 held the largest-known-prime record for 75 years (until 1951) and remains the largest prime ever proved without electronic computers.</p>
        </div>
      </details>
    </div>
    <div class="lesson-complete">
      <strong>Where Next?</strong>
      <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
        <a class="pill" href="learn">Foundations Track</a>
        <a class="pill" href="learn/advanced">Advanced Track</a>
        <a class="pill" href="paths">Exploration Paths</a>
        <a class="pill" href="highlights">Highlights</a>
      </div>
    </div>
  </section>
</main>
</body>
</html>"##
        )
    }

    pub fn render_paths_html(&self) -> String {
        struct PathStep<'a> {
            label: &'a str,
            href: &'a str,
        }
        struct ExplorationPath<'a> {
            id: &'a str,
            title: &'a str,
            goal: &'a str,
            steps: &'a [PathStep<'a>],
            follow_up: &'a [(&'a str, &'a str)],
        }
        let paths = [
            ExplorationPath {
                id: "path-crypto",
                title: "Path 1: Cryptography",
                goal: "Understand why integer factorization underpins RSA security—from balanced semiprimes to 512-bit GNFS breakthroughs.",
                steps: &[
                    PathStep { label: "1. Semiprimes (Foundations)", href: "learn#step-1" },
                    PathStep { label: "2. RSA Topic", href: "topics/rsa" },
                    PathStep { label: "3. RSA Collection", href: "collections/rsa" },
                    PathStep { label: "4. RSA-100", href: "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139" },
                    PathStep { label: "5. RSA-129", href: "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541" },
                    PathStep { label: "6. GNFS Topic", href: "topics/gnfs" },
                    PathStep { label: "7. RSA-155", href: "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897" },
                ],
                follow_up: &[
                    ("Guide: RSA", "guides/rsa"),
                    ("Mission 1: RSA-140", "missions#mission-1"),
                ],
            },
            ExplorationPath {
                id: "path-factor",
                title: "Path 2: Factorization Algorithms",
                goal: "Learn how factoring methods evolved from O(sqrt(p)) cycle detection to subexponential number-field sieving, and when each applies.",
                steps: &[
                    PathStep { label: "1. Pollard Rho", href: "topics/pollard" },
                    PathStep { label: "2. Pollard p - 1", href: "topics/pollard-p1" },
                    PathStep { label: "3. Lenstra ECM", href: "topics/ecm" },
                    PathStep { label: "4. Quadratic Sieve", href: "topics/qs" },
                    PathStep { label: "5. GNFS", href: "topics/gnfs" },
                ],
                follow_up: &[
                    ("Algorithm Wizard", "explore/which-algorithm"),
                    ("Compare Methods", "compare"),
                    ("Mission 2: ECM vs p - 1", "missions#mission-2"),
                ],
            },
            ExplorationPath {
                id: "path-primes",
                title: "Path 3: Prime Discovery",
                goal: "Understand the search for giant primes, deterministic Lucas-Lehmer certification, and the Euclid-Euler link to perfect numbers.",
                steps: &[
                    PathStep { label: "1. Mersenne Topic", href: "topics/mersenne" },
                    PathStep { label: "2. M127 Record", href: "170141183460469231731687303715884105727" },
                    PathStep { label: "3. Prime Testing & Lucas-Lehmer", href: "learn#step-4" },
                    PathStep { label: "4. Mersenne Collection", href: "collections/mersenne" },
                ],
                follow_up: &[
                    ("Investigation: Why M127 Mattered", "missions#investigation-m127"),
                    ("Timeline", "timeline"),
                ],
            },
            ExplorationPath {
                id: "path-fermat",
                title: "Path 4: Fermat & Cunningham",
                goal: "Follow the three-century evolution of factorization research from Euler's 1732 F5 divisor theorem to modern Cunningham lifecycle tracking.",
                steps: &[
                    PathStep { label: "1. F5 (Euler 1732)", href: "4294967297" },
                    PathStep { label: "2. F6 (Landry 1880)", href: "18446744073709551617" },
                    PathStep { label: "3. F7 (CFRAC 1970)", href: "340282366920938463463374607431768211457" },
                    PathStep { label: "4. Cunningham Collection & Lifecycle Spotlight", href: "collections/cunningham" },
                ],
                follow_up: &[
                    ("Mission 3: Euler -> Cunningham", "missions#mission-3"),
                    ("Fermat Topic", "topics/fermat"),
                ],
            },
        ];

        let mut cards = String::new();
        for (idx, p) in paths.iter().enumerate() {
            let num = idx + 1;
            let step_pills: String = p
                .steps
                .iter()
                .map(|s| {
                    format!(
                        "<a class=\"pill\" href=\"{}\">{}</a>",
                        html_escape(s.href),
                        html_escape(s.label)
                    )
                })
                .collect::<Vec<_>>()
                .join(" &rarr; ");
            let next_pills: String = p
                .follow_up
                .iter()
                .map(|(lbl, href)| {
                    format!(
                        "<a class=\"pill\" href=\"{}\">{}</a>",
                        html_escape(href),
                        html_escape(lbl)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            cards.push_str(&format!(
                "<section id=\"{}\" class=\"panel\"><span class=\"muted\">Path {num} of {}</span><h2>{}</h2><p><strong>Goal:</strong> {}</p><p><strong>Route:</strong></p><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;align-items:center;margin-bottom:0.85rem;\">{step_pills}</div><div class=\"lesson-complete\"><strong>Next Steps:</strong><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;\">{next_pills}</div></div></section>",
                html_escape(p.id),
                paths.len(),
                html_escape(p.title),
                html_escape(p.goal),
            ));
        }

        format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Exploration Paths — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">&larr; FactorDB Index</a>
      <h1>Exploration Paths</h1>
      <p class="muted">Four curated routes through the FactorDB knowledge graph—choose a direction and follow it step by step</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="tracks">Learning Tracks</a>
      <a class="pill" href="missions">Missions</a>
      <a class="pill" href="map">Knowledge Map</a>
      <a class="pill" href="guides">Guides</a>
      <a class="pill" href="explore/recommend">Recommend</a>
      <a class="pill" href="explore/which-algorithm">Wizard</a>
      <a class="pill" href="timeline">Timeline</a>
    </div>
  </header>
  <section class="stats-grid">
    <div class="card"><span class="label">Curated Paths</span><strong>{}</strong></div>
    <div class="card"><span class="label">Mode</span><strong>Zero-JS Guided Routes</strong></div>
  </section>
  <section class="panel">
    <h2>Choose a Direction</h2>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="#path-crypto">1. Cryptography</a>
      <a class="pill" href="#path-factor">2. Factorization Algorithms</a>
      <a class="pill" href="#path-primes">3. Prime Discovery</a>
      <a class="pill" href="#path-fermat">4. Fermat &amp; Cunningham</a>
    </div>
  </section>
  {cards}
</main>
</body>
</html>"##,
            paths.len()
        )
    }

    fn compute_top_connected_nodes(&self) -> TopConnectedNodes {
        let mut rec_deg: HashMap<&'static str, (&'static str, usize)> = HashMap::new();
        let mut bump_rec = |lbl: &'static str, n: &'static str, weight: usize| {
            let entry = rec_deg.entry(n).or_insert((lbl, 0));
            entry.1 += weight;
        };
        for col in COLLECTIONS {
            for (lbl, n, _) in col.entries {
                bump_rec(lbl, n, WEIGHT_SHARED_COLLECTION);
            }
        }
        for t in TOPIC_DEFS {
            for (lbl, n) in t.records {
                bump_rec(lbl, n, WEIGHT_SHARED_TOPIC);
            }
        }
        for g in RESEARCH_GUIDES {
            for (lbl, n, _) in g.records {
                bump_rec(lbl, n, WEIGHT_SHARED_GUIDE);
            }
        }
        for m in MISSIONS {
            for (lbl, n) in m.records {
                bump_rec(lbl, n, WEIGHT_SHARED_MISSION);
            }
        }
        for (n, _, _) in RECORD_ESSAYS {
            if let Some(entry) = rec_deg.get_mut(n) {
                entry.1 += WEIGHT_TIMELINE_PROXIMITY;
            }
        }
        for (n, (lbl, weight)) in rec_deg.iter_mut() {
            if !record_paths(n, lbl).is_empty() {
                *weight += WEIGHT_SAME_PATH;
            }
        }
        let mut top_records: Vec<(String, String, usize)> = rec_deg
            .into_iter()
            .map(|(n, (lbl, deg))| (lbl.to_string(), n.to_string(), deg))
            .collect();
        top_records.sort_by(|a, b| {
            std::cmp::Reverse(a.2)
                .cmp(&std::cmp::Reverse(b.2))
                .then_with(|| a.0.cmp(&b.0))
        });
        top_records.truncate(5);

        let mut top_topics: Vec<(String, String, usize)> = TOPIC_DEFS
            .iter()
            .map(|t| {
                let suffix = format!("/{}", t.slug);
                let guide_refs = RESEARCH_GUIDES
                    .iter()
                    .filter(|g| g.concepts.iter().any(|(_, href)| href.ends_with(&suffix)))
                    .count();
                let mission_refs = MISSIONS
                    .iter()
                    .filter(|m| m.topics.iter().any(|(_, href)| href.ends_with(&suffix)))
                    .count();
                let path_bonus = if topic_paths(t.slug).is_empty() {
                    0
                } else {
                    WEIGHT_SAME_PATH
                };
                let deg = t.collections.len() * WEIGHT_SHARED_COLLECTION
                    + t.methods.len() * WEIGHT_SHARED_METHOD
                    + t.records.len() * 2
                    + guide_refs * WEIGHT_SHARED_GUIDE
                    + mission_refs * WEIGHT_SHARED_MISSION
                    + path_bonus;
                (t.title.to_string(), t.slug.to_string(), deg)
            })
            .collect();
        top_topics.sort_by(|a, b| {
            std::cmp::Reverse(a.2)
                .cmp(&std::cmp::Reverse(b.2))
                .then_with(|| a.0.cmp(&b.0))
        });
        top_topics.truncate(5);

        let mut method_counts: HashMap<String, usize> = HashMap::new();
        for t in TOPIC_DEFS {
            for m in t.methods {
                *method_counts.entry((*m).to_string()).or_insert(0) += WEIGHT_SHARED_METHOD;
            }
        }
        if let Ok(guard) = self.records.read() {
            for rec in guard.values() {
                for ev in &rec.events {
                    if let RecordEvent::FactorDiscovered { method, .. } = ev {
                        *method_counts.entry(method.clone()).or_insert(0) += 1;
                    }
                }
            }
        }
        let mut top_methods: Vec<(String, usize)> = method_counts.into_iter().collect();
        top_methods.sort_by(|a, b| {
            std::cmp::Reverse(a.1)
                .cmp(&std::cmp::Reverse(b.1))
                .then_with(|| a.0.cmp(&b.0))
        });
        top_methods.truncate(6);

        TopConnectedNodes {
            records: top_records,
            topics: top_topics,
            methods: top_methods,
        }
    }

    pub fn render_workspaces_index_html(&self) -> String {
        self.render_workspaces_index_html_at_level(None)
    }

    pub fn render_workspaces_index_html_at_level(&self, level: Option<&str>) -> String {
        let active_level = normalize_track_level(level.unwrap_or("intermediate"));
        let rows = WORKSPACES
            .iter()
            .map(|workspace| {
                let focus = workspace
                    .topics
                    .iter()
                    .filter_map(|slug| TOPIC_DEFS.iter().find(|topic| topic.slug == *slug))
                    .map(|topic| html_escape(topic.title))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let href = format!("workspaces/{}?level={active_level}", workspace.slug);
                let workbench_href = format!("workbench/{}?level={active_level}", workspace.slug);
                format!(
                    "<article class=\"workspace-row\"><div class=\"workspace-row-title\"><span class=\"workspace-code\">{}</span><h2><a href=\"{}\">{}</a></h2></div><div><p>{}</p><p class=\"muted workspace-meta\">{} records · {} topics · {} guides</p><p><a href=\"{}\">Open Research Workbench</a></p></div><a class=\"workspace-open\" href=\"{}\">Open dossier <span aria-hidden=\"true\">&rarr;</span></a><span class=\"workspace-focus\">{focus}</span></article>",
                    html_escape(workspace.code),
                    html_escape(&href),
                    html_escape(workspace.title),
                    html_escape(workspace.summary),
                    workspace.records.len(),
                    workspace.topics.len(),
                    workspace.guides.len(),
                    html_escape(&workbench_href),
                    html_escape(&href),
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let level_form = render_level_form("workspaces", active_level, "Study level");

        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Research Workspaces, FactorDB</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap">
  <header class="top workspace-header">
    <div>
      <a class="muted" href="../factordb">&larr; FactorDB Index</a>
      <h1>Research Workspaces</h1>
      <p class="muted">Curated dossiers for studying a factoring problem across the records, methods, and history connected in the FactorDB graph.</p>
    </div>
    <nav class="workspace-header-links" aria-label="Related FactorDB pages">
      <a class="pill" href="tracks">Learning Tracks</a>
      <a class="pill" href="map">Knowledge Map</a>
      <a class="pill" href="guides">Research Guides</a>
      <a class="pill" href="missions">Missions</a>
    </nav>
  </header>
  <section class="panel">
    <h2>Study level</h2>
    <p class="muted">Choose a level to tune each workspace's starting records and next steps.</p>
    {level_form}
  </section>
  <section class="workspace-directory" aria-label="Available research workspaces">
    {rows}
  </section>
  <p class="muted workspace-footnote">Each dossier links back to the canonical FactorDB records and learning pages. Related nodes are ranked from existing graph connections.</p>
</main>
</body>
</html>"#
        )
    }

    pub fn render_workspace_html(&self, slug: &str) -> Result<String, MathError> {
        self.render_workspace_html_at_level(slug, None)
    }

    pub fn render_workspace_html_at_level(
        &self,
        slug: &str,
        level: Option<&str>,
    ) -> Result<String, MathError> {
        let active_level = normalize_track_level(level.unwrap_or("intermediate"));
        let workspace = WORKSPACES
            .iter()
            .find(|workspace| workspace.slug.eq_ignore_ascii_case(slug.trim()))
            .ok_or(MathError(
                StatusCode::NOT_FOUND,
                "Unknown research workspace",
            ))?;
        let primary_topic = TOPIC_DEFS
            .iter()
            .find(|topic| Some(topic.slug) == workspace.topics.first().copied())
            .ok_or(MathError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Research workspace has no valid primary topic",
            ))?;

        let mut record_rows = String::new();
        let record_labels = workspace_records_for_level(workspace, active_level);
        for label in &record_labels {
            let (record_label, n, detail) = workspace_record_by_label(label).ok_or(MathError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Research workspace references an unknown FactorDB record",
            ))?;
            let record = self.lookup(n)?;
            let status = status_label(record.record.status);
            record_rows.push_str(&format!(
                "<li class=\"workspace-record\"><div><a class=\"workspace-record-name\" href=\"/factordb/{}\">{}</a><p>{}</p></div><span class=\"badge badge-{}\">{}</span></li>",
                html_escape(n),
                html_escape(record_label),
                html_escape(detail),
                status,
                status
            ));
        }

        let topics = workspace_topics_for_level(workspace, active_level);
        let topic_rows = topics
            .iter()
            .map(|slug| {
                let topic =
                    TOPIC_DEFS
                        .iter()
                        .find(|topic| topic.slug == *slug)
                        .ok_or(MathError(
                            StatusCode::INTERNAL_SERVER_ERROR,
                            "Research workspace references an unknown topic",
                        ))?;
                Ok(format!(
                    "<li><a href=\"../topics/{}\">{}</a><p>{}</p></li>",
                    html_escape(topic.slug),
                    html_escape(&topic_pill_label(topic.slug, topic.title)),
                    html_escape(topic.summary)
                ))
            })
            .collect::<Result<Vec<_>, MathError>>()?
            .join("");

        let guide_rows = workspace
            .guides
            .iter()
            .map(|slug| {
                let guide = RESEARCH_GUIDES
                    .iter()
                    .find(|guide| guide.slug == *slug)
                    .ok_or(MathError(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Research workspace references an unknown guide",
                    ))?;
                Ok(format!(
                    "<li><a href=\"../guides/{}\">{}</a><p>{}</p></li>",
                    html_escape(guide.slug),
                    html_escape(guide.title),
                    html_escape(guide.subtitle)
                ))
            })
            .collect::<Result<Vec<_>, MathError>>()?
            .join("");

        let collection_rows = workspace
            .collections
            .iter()
            .map(|slug| {
                let collection = COLLECTIONS
                    .iter()
                    .find(|collection| collection.slug == *slug)
                    .ok_or(MathError(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Research workspace references an unknown collection",
                    ))?;
                Ok(format!(
                    "<li><a href=\"../collections/{}\">{}</a><p>{}</p></li>",
                    html_escape(collection.slug),
                    html_escape(collection.title),
                    html_escape(collection.description)
                ))
            })
            .collect::<Result<Vec<_>, MathError>>()?
            .join("");

        let comparison_rows = workspace
            .comparisons
            .iter()
            .map(|comparison| {
                format!(
                    "<li><a href=\"../compare#{}\">{}</a><p>{}</p></li>",
                    html_escape(comparison.anchor),
                    html_escape(comparison.title),
                    html_escape(comparison.summary)
                )
            })
            .collect::<Vec<_>>()
            .join("");

        let mut milestone_rows = String::new();
        for milestone in workspace
            .milestones
            .iter()
            .take(workspace_milestone_limit(active_level))
        {
            let (record_label, n, _) =
                workspace_record_by_label(milestone.record).ok_or(MathError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Research workspace milestone references an unknown record",
                ))?;
            milestone_rows.push_str(&format!(
                "<li><a href=\"../timeline#milestone-{}\">{}: {}</a><a class=\"pill\" href=\"../{}\">{}</a></li>",
                html_escape(milestone.year),
                html_escape(milestone.year),
                html_escape(milestone.title),
                html_escape(n),
                html_escape(record_label)
            ));
        }

        let mission_rows = workspace
            .missions
            .iter()
            .map(|mission_id| {
                let mission = MISSIONS
                    .iter()
                    .find(|mission| mission.id == *mission_id)
                    .ok_or(MathError(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Research workspace references an unknown mission",
                    ))?;
                Ok(format!(
                    "<li><a href=\"../missions#{}\">{}</a><p>{}</p><p class=\"workspace-challenge\"><strong>Investigation:</strong> {}</p></li>",
                    html_escape(mission.id),
                    html_escape(mission.title),
                    html_escape(mission.context),
                    html_escape(mission.challenge)
                ))
            })
            .collect::<Result<Vec<_>, MathError>>()?
            .join("");

        let recommendations = self.workspace_recommendations(workspace, active_level)?;
        let recommendation_rows = recommendations
            .iter()
            .map(|recommendation| {
                format!(
                    "<li><a href=\"{}\">{}</a><span class=\"workspace-score\">{} pts</span><p>{}</p></li>",
                    html_escape(&recommendation.href),
                    html_escape(&recommendation.label),
                    recommendation.score,
                    html_escape(&recommendation.reason)
                )
            })
            .collect::<Vec<_>>()
            .join("");

        let collection_section = if !collection_rows.is_empty() {
            format!(
                "<section class=\"workspace-section\" id=\"collections\"><h2>Collections</h2><ul class=\"workspace-links\">{collection_rows}</ul></section>"
            )
        } else {
            String::new()
        };

        let guide_section = if !guide_rows.is_empty() {
            format!(
                "<section class=\"workspace-section\" id=\"guides\"><h2>Guides</h2><ul class=\"workspace-links\">{guide_rows}</ul></section>"
            )
        } else {
            String::new()
        };

        let comparison_section = if !comparison_rows.is_empty() {
            format!(
                "<section class=\"workspace-section\" id=\"comparisons\"><h2>Comparisons</h2><ul class=\"workspace-links\">{comparison_rows}</ul></section>"
            )
        } else {
            String::new()
        };

        let mission_section = if !mission_rows.is_empty() {
            format!(
                "<section class=\"workspace-section\" id=\"missions\"><h2>Missions</h2><ul class=\"workspace-links\">{mission_rows}</ul></section>"
            )
        } else {
            String::new()
        };
        let lifecycle_section = if workspace.slug == "cunningham" {
            let (title, description) = if active_level == "advanced" {
                (
                    "State transitions",
                    "Trace how a Cunningham entry moves from an unresolved composite (C) through known factors (CF) to a complete factorization (FF), while probable primes (PRP) can later be proven (P).",
                )
            } else {
                (
                    "Lifecycle spotlight",
                    "Use these FactorDB states to read the Cunningham records: unresolved composites, partial and complete factorizations, and probable or proven primes.",
                )
            };
            format!(
                "<section class=\"workspace-section\" id=\"lifecycle\"><h2>{title}</h2><p>{description}</p><ul class=\"workspace-links\"><li><span class=\"badge badge-C\">C</span><p>Composite; no factors are recorded yet.</p></li><li><span class=\"badge badge-CF\">CF</span><p>Composite; at least one factor is known, with a cofactor remaining.</p></li><li><span class=\"badge badge-FF\">FF</span><p>Fully factored into known factors.</p></li><li><span class=\"badge badge-PRP\">PRP</span><p>Probable prime; primality has not been proven by this service.</p></li><li><span class=\"badge badge-P\">P</span><p>Prime; proven prime status.</p></li></ul></section>"
            )
        } else {
            String::new()
        };
        let level_form = render_level_form(
            &format!("/factordb/workspaces/{}", workspace.slug),
            active_level,
            "Difficulty",
        );

        Ok(format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title} Workspace, FactorDB</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap">
  <header class="top workspace-header">
    <div>
      <a class="muted" href="../workspaces">&larr; All Research Workspaces</a>
      <h1>{title} Workspace</h1>
      <p class="muted">{summary}</p>
    </div>
    <nav class="workspace-header-links" aria-label="Related FactorDB pages">
      <a class="pill" href="../map">Knowledge Map</a>
      <a class="pill" href="../compare">Comparisons</a>
      <a class="pill" href="../timeline">Timeline</a>
      <a class="pill" href="../workbench/{slug}?level={active_level}">Open Research Workbench</a>
    </nav>
  </header>
  <section class="panel workspace-level-panel">
    <div><h2>Adapt this workspace</h2><p class="muted">The selected level changes the starting records, timeline depth, and scored follow-ups.</p></div>
    {level_form}
  </section>
  <nav class="workspace-nav" aria-label="Workspace sections">
    <a href="#overview">Overview</a>
    <a href="#records">Key records</a>
    {collection_nav}
    <a href="#topics">Topics</a>
    {guide_nav}
    {comparison_nav}
    <a href="#milestones">Timeline</a>
    {mission_nav}
    {lifecycle_nav}
    <a href="#related">Recommended next</a>
  </nav>
  <section class="workspace-section" id="overview">
    <h2>Why this area matters</h2>
    <p>{overview}</p>
    <p class="muted">Start with <a href="../topics/{primary_topic_slug}">{primary_topic_title}</a>, then follow the dossier links to the records and methods that shape this area.</p>
  </section>
  <section class="workspace-section" id="records">
    <h2>Key records</h2>
    <ol class="workspace-records">{record_rows}</ol>
  </section>
  {collection_section}
  <section class="workspace-section" id="topics">
    <h2>Topics</h2>
    <ul class="workspace-links">{topic_rows}</ul>
  </section>
  {guide_section}
  {comparison_section}
  <section class="workspace-section" id="milestones">
    <h2>Timeline milestones</h2>
    <ol class="workspace-milestones">{milestone_rows}</ol>
  </section>
  {mission_section}
  {lifecycle_section}
  <section class="workspace-section" id="related">
    <h2>Recommended next</h2>
    <p class="muted">Graph-ranked follow-ups for {level_label}; matching destinations receive a +3 Level Fit bonus.</p>
    <ol class="workspace-recommendations">{recommendation_rows}</ol>
  </section>
</main>
</body>
</html>"##,
            title = html_escape(workspace.title),
            slug = html_escape(workspace.slug),
            summary = html_escape(workspace.summary),
            overview = html_escape(primary_topic.overview),
            primary_topic_slug = html_escape(primary_topic.slug),
            primary_topic_title =
                html_escape(&topic_pill_label(primary_topic.slug, primary_topic.title)),
            record_rows = record_rows,
            collection_nav = if collection_section.is_empty() {
                String::new()
            } else {
                "<a href=\"#collections\">Collections</a>".to_string()
            },
            guide_nav = if guide_section.is_empty() {
                String::new()
            } else {
                "<a href=\"#guides\">Guides</a>".to_string()
            },
            comparison_nav = if comparison_section.is_empty() {
                String::new()
            } else {
                "<a href=\"#comparisons\">Comparisons</a>".to_string()
            },
            mission_nav = if mission_section.is_empty() {
                String::new()
            } else {
                "<a href=\"#missions\">Missions</a>".to_string()
            },
            lifecycle_nav = if lifecycle_section.is_empty() {
                String::new()
            } else {
                "<a href=\"#lifecycle\">Lifecycle</a>".to_string()
            },
            level_label = html_escape(track_level_label(active_level)),
            collection_section = collection_section,
            topic_rows = topic_rows,
            guide_section = guide_section,
            comparison_section = comparison_section,
            milestone_rows = milestone_rows,
            mission_section = mission_section,
            recommendation_rows = recommendation_rows
        ))
    }

    pub fn render_workbench_html(
        &self,
        slug: &str,
        level: Option<&str>,
    ) -> Result<String, MathError> {
        let active_level = normalize_track_level(level.unwrap_or("intermediate"));
        let workspace = WORKSPACES
            .iter()
            .find(|workspace| workspace.slug.eq_ignore_ascii_case(slug.trim()))
            .ok_or(MathError(
                StatusCode::NOT_FOUND,
                "Unknown research workbench",
            ))?;

        let record_labels = workbench_records_for_level(workspace, active_level);
        let mut record_rows = String::new();
        for label in &record_labels {
            let (record_label, n, detail) = workspace_record_by_label(label).ok_or(MathError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Research workbench references an unknown FactorDB record",
            ))?;
            let record = self.lookup(n)?;
            let status = status_label(record.record.status);
            record_rows.push_str(&format!(
                "<li class=\"workspace-record\"><div><a class=\"workspace-record-name\" href=\"../{}\">{}</a><p data-slop-allow=\"oversized-number\">{}</p></div><span class=\"badge badge-{}\">{}</span></li>",
                html_escape(n),
                html_escape(record_label),
                html_escape(detail),
                status,
                status
            ));
        }

        let topic_slugs = workbench_topics_for_level(workspace, active_level);
        let topics = topic_slugs
            .iter()
            .map(|slug| {
                let topic =
                    TOPIC_DEFS
                        .iter()
                        .find(|topic| topic.slug == *slug)
                        .ok_or(MathError(
                            StatusCode::INTERNAL_SERVER_ERROR,
                            "Research workbench references an unknown topic",
                        ))?;
                Ok(format!(
                    "<li><a href=\"../topics/{}\">{}</a><p>{}</p></li>",
                    html_escape(topic.slug),
                    html_escape(&topic_pill_label(topic.slug, topic.title)),
                    html_escape(topic.summary)
                ))
            })
            .collect::<Result<Vec<_>, MathError>>()?
            .join("");

        let guides = workspace
            .guides
            .iter()
            .map(|slug| {
                let guide = RESEARCH_GUIDES
                    .iter()
                    .find(|guide| guide.slug == *slug)
                    .ok_or(MathError(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Research workbench references an unknown guide",
                    ))?;
                Ok(format!(
                    "<li><a href=\"../guides/{}\">{}</a><p>{}</p></li>",
                    html_escape(guide.slug),
                    html_escape(guide.title),
                    html_escape(guide.subtitle)
                ))
            })
            .collect::<Result<Vec<_>, MathError>>()?
            .join("");
        let guide_section = if guides.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"workspace-section\" id=\"guides\"><h2>Research guides</h2><ul class=\"workspace-links\">{guides}</ul></section>"
            )
        };

        let mut milestone_rows = String::new();
        for milestone in workspace
            .milestones
            .iter()
            .take(workspace_milestone_limit(active_level))
        {
            let (record_label, n, _) =
                workspace_record_by_label(milestone.record).ok_or(MathError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Research workbench milestone references an unknown record",
                ))?;
            milestone_rows.push_str(&format!(
                "<li><a href=\"../timeline#milestone-{}\">{}: {}</a><a class=\"pill\" href=\"../{}\">{}</a></li>",
                html_escape(milestone.year),
                html_escape(milestone.year),
                html_escape(milestone.title),
                html_escape(n),
                html_escape(record_label)
            ));
        }

        let missions = workspace
            .missions
            .iter()
            .map(|mission_id| {
                let mission = MISSIONS
                    .iter()
                    .find(|mission| mission.id == *mission_id)
                    .ok_or(MathError(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Research workbench references an unknown mission",
                    ))?;
                Ok(format!(
                    "<li><a href=\"../missions#{}\">{}</a><p>{}</p><p><strong>Investigation:</strong> {}</p></li>",
                    html_escape(mission.id),
                    html_escape(mission.title),
                    html_escape(mission.context),
                    html_escape(mission.challenge)
                ))
            })
            .collect::<Result<Vec<_>, MathError>>()?
            .join("");
        let mission_section = if missions.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"workspace-section\" id=\"missions\"><h2>Research missions</h2><ul class=\"workspace-links\">{missions}</ul></section>"
            )
        };

        let comparisons = workspace
            .comparisons
            .iter()
            .map(|comparison| {
                format!(
                    "<li><a href=\"../compare#{}\">{}</a><p>{}</p></li>",
                    html_escape(comparison.anchor),
                    html_escape(comparison.title),
                    html_escape(comparison.summary)
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let collections = workspace
            .collections
            .iter()
            .map(|slug| {
                let collection = COLLECTIONS
                    .iter()
                    .find(|collection| collection.slug == *slug)
                    .ok_or(MathError(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Research workbench references an unknown collection",
                    ))?;
                Ok(format!(
                    "<li><a href=\"../collections/{}\">{}</a><p>{}</p></li>",
                    html_escape(collection.slug),
                    html_escape(collection.title),
                    html_escape(collection.description)
                ))
            })
            .collect::<Result<Vec<_>, MathError>>()?
            .join("");
        let collection_section = if collections.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"workspace-section\" id=\"collections\"><h2>Collections</h2><ul class=\"workspace-links\">{collections}</ul></section>"
            )
        };

        let recommendations =
            self.workbench_recommendations(workspace, active_level, &record_labels, &topic_slugs)?;
        let recommendation_rows = recommendations
            .iter()
            .map(|recommendation| {
                format!(
                    "<li><a href=\"{}\">{}</a><span class=\"workspace-score\">{} pts</span><p>{}</p></li>",
                    html_escape(&recommendation.href),
                    html_escape(&recommendation.label),
                    recommendation.score,
                    html_escape(&recommendation.reason)
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let network = build_workbench_network();
        let workspace_index = WORKSPACES
            .iter()
            .position(|candidate| candidate.slug == workspace.slug)
            .expect("selected workbench is registered");
        let related_workbench_rows =
            render_related_workbench_rows(&network[workspace_index], "../workbench/", active_level);

        let active_workspace_link = format!(
            "../workspaces/{}?level={active_level}",
            html_escape(workspace.slug)
        );
        let slug_esc = html_escape(workspace.slug);
        let primary_topic = topic_slugs
            .first()
            .and_then(|slug| TOPIC_DEFS.iter().find(|topic| topic.slug == *slug))
            .ok_or(MathError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Research workbench has no valid primary topic",
            ))?;

        Ok(format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title} Research Workbench, FactorDB</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap">
  <header class="top workspace-header">
    <div>
      <a class="muted" href="../map">&larr; Knowledge Map</a>
      <h1>{title} Research Workbench</h1>
      <p class="muted">{summary}</p>
    </div>
    <nav class="workspace-header-links" aria-label="Related FactorDB pages">
      <a class="pill" href="{workspace_link}">Adaptive workspace</a>
      <a class="pill" href="../graph?node=workbench:{slug}&amp;level={active_level}">Graph navigator</a>
      <a class="pill" href="../tracks?level={active_level}">Learning tracks</a>
      <a class="pill" href="../explore/recommend?level={active_level}">Recommendations</a>
    </nav>
  </header>
  <section class="panel workspace-level-panel">
    <div><h2>Research focus</h2><p class="muted">This dossier brings connected FactorDB records, topics, guides, milestones, and investigations together. Choose a level to adapt its entry points and scored follow-ups.</p></div>
    {level_form}
  </section>
  <nav class="workspace-nav" aria-label="Workbench sections">
    <a href="#overview">Overview</a>
    <a href="#records">Key records</a>
    <a href="#topics">Topics</a>
    {guide_nav}
    {collection_nav}
    <a href="#milestones">Timeline</a>
    {mission_nav}
    <a href="#comparisons">Comparisons</a>
    <a href="#related-workbenches">Related workbenches</a>
    <a href="#recommended">Recommended next</a>
  </nav>
  <section class="workspace-section" id="overview">
    <h2>Overview</h2>
    <p data-slop-allow="oversized-number">{overview}</p>
    <p class="muted">Start with <a href="../topics/{primary_topic_slug}">{primary_topic_title}</a>, then follow the dossier through its benchmark records and linked research.</p>
  </section>
  <section class="workspace-section" id="records">
    <h2>Key records</h2>
    <ol class="workspace-records">{record_rows}</ol>
  </section>
  <section class="workspace-section" id="topics">
    <h2>Topics</h2>
    <ul class="workspace-links">{topics}</ul>
  </section>
  {guide_section}
  {collection_section}
  <section class="workspace-section" id="milestones">
    <h2>Timeline milestones</h2>
    <ol class="workspace-milestones">{milestone_rows}</ol>
  </section>
  {mission_section}
  <section class="workspace-section" id="comparisons">
    <h2>Comparisons</h2>
    <ul class="workspace-links">{comparisons}</ul>
  </section>
  <section class="workspace-section" id="related-workbenches">
    <h2>Related Research Workbenches</h2>
    <p class="muted">Graph-ranked dossiers for {level_label}. Follow a related domain to continue the research trail; its difficulty setting is preserved.</p>
    <ol class="workspace-recommendations">{related_workbench_rows}</ol>
  </section>
  <section class="workspace-section" id="recommended">
    <h2>Recommended next</h2>
    <p class="muted">Graph-ranked follow-ups for {level_label}. Scores explain shared records, topics, and missions; level-matched destinations receive a +3 Level Fit bonus.</p>
    <ol class="workspace-recommendations">{recommendation_rows}</ol>
  </section>
</main>
</body>
</html>"##,
            title = html_escape(workspace.title),
            summary = html_escape(workspace.summary),
            workspace_link = active_workspace_link,
            level_form = render_level_form(
                &format!("../workbench/{}", workspace.slug),
                active_level,
                "Difficulty",
            ),
            guide_nav = if guide_section.is_empty() {
                String::new()
            } else {
                "<a href=\"#guides\">Guides</a>".to_string()
            },
            mission_nav = if mission_section.is_empty() {
                String::new()
            } else {
                "<a href=\"#missions\">Missions</a>".to_string()
            },
            collection_nav = if collection_section.is_empty() {
                String::new()
            } else {
                "<a href=\"#collections\">Collections</a>".to_string()
            },
            overview = html_escape(primary_topic.overview),
            primary_topic_slug = html_escape(primary_topic.slug),
            primary_topic_title =
                html_escape(&topic_pill_label(primary_topic.slug, primary_topic.title)),
            record_rows = record_rows,
            topics = topics,
            guide_section = guide_section,
            collection_section = collection_section,
            milestone_rows = milestone_rows,
            mission_section = mission_section,
            comparisons = comparisons,
            level_label = html_escape(track_level_label(active_level)),
            active_level = html_escape(active_level),
            slug = slug_esc,
            related_workbench_rows = related_workbench_rows,
            recommendation_rows = recommendation_rows
        ))
    }

    fn workspace_recommendations(
        &self,
        workspace: &ResearchWorkspaceDef,
        level: &str,
    ) -> Result<Vec<GraphRec>, MathError> {
        let records = workspace_records_for_level(workspace, level);
        let topics = workspace_topics_for_level(workspace, level);
        self.graph_recommendations(workspace, level, &records, &topics)
    }

    fn workbench_recommendations(
        &self,
        workspace: &ResearchWorkspaceDef,
        level: &str,
        records: &[&str],
        topics: &[&str],
    ) -> Result<Vec<GraphRec>, MathError> {
        self.graph_recommendations(workspace, level, records, topics)
    }

    fn graph_recommendations(
        &self,
        workspace: &ResearchWorkspaceDef,
        level: &str,
        records: &[&str],
        topics: &[&str],
    ) -> Result<Vec<GraphRec>, MathError> {
        let mut recommendations = Vec::new();
        for label in records {
            let (_, n, _) = workspace_record_by_label(label).ok_or(MathError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Research workspace references an unknown FactorDB record",
            ))?;
            let record = self.lookup(n)?;
            for mut recommendation in recommend_for_record_at_level(&record, level) {
                if strip_level_fit_contribution(&mut recommendation, level) {
                    continue;
                }
                push_workspace_rec(&mut recommendations, recommendation);
            }
        }
        for slug in topics {
            if let Some(topic) = TOPIC_DEFS.iter().find(|topic| topic.slug == *slug) {
                for mut recommendation in recommend_for_topic_at_level(topic, level) {
                    if strip_level_fit_contribution(&mut recommendation, level) {
                        continue;
                    }
                    push_workspace_rec(&mut recommendations, recommendation);
                }
            }
        }
        for mission_id in workspace.missions {
            if let Some((idx, mission)) = MISSIONS
                .iter()
                .enumerate()
                .find(|(_, mission)| mission.id == *mission_id)
            {
                for mut recommendation in recommend_for_mission_at_level(mission, idx, level) {
                    if strip_level_fit_contribution(&mut recommendation, level) {
                        continue;
                    }
                    push_workspace_rec(&mut recommendations, recommendation);
                }
            }
        }

        recommendations.retain(|recommendation| {
            !workspace_contains_href(workspace, &recommendation.href)
                && !records.iter().any(|label| {
                    workspace_record_by_label(label)
                        .is_some_and(|(_, n, _)| recommendation.href == format!("../{n}"))
                })
                && !topics
                    .iter()
                    .any(|slug| recommendation.href == format!("../topics/{slug}"))
        });
        apply_level_fit(&mut recommendations, level, "../");
        recommendations.sort_by(|a, b| {
            std::cmp::Reverse(a.score)
                .cmp(&std::cmp::Reverse(b.score))
                .then_with(|| a.label.cmp(&b.label))
        });
        Ok(select_level_fit_recommendations(&recommendations, 6))
    }

    pub fn render_tracks_index_html(&self, level: Option<&str>) -> String {
        let selected_level = level.map(normalize_track_level);
        let cards = TRACKS
            .iter()
            .map(|track| {
                let effective_level = selected_level.unwrap_or(track.default_level);
                let prereq_summary = track.prerequisites.join(" · ");
                let href = format!("tracks/{}?level={}", track.slug, effective_level);
                format!(
                    "<article class=\"workspace-row\"><div class=\"workspace-row-title\"><span class=\"workspace-code\">{}</span><h2><a href=\"{}\">{}</a></h2></div><div><p>{}</p><p class=\"muted workspace-meta\">Default: {} · Selected: {} · {} topics · {} records · {} prereqs</p><p class=\"muted\" style=\"margin:0.25rem 0 0;font-size:0.86rem;\"><strong>Prerequisites:</strong> {}</p></div><a class=\"workspace-open\" href=\"{}\">Open track <span aria-hidden=\"true\">&rarr;</span></a><span class=\"workspace-focus\">{}</span></article>",
                    html_escape(track.code),
                    html_escape(&href),
                    html_escape(track.title),
                    html_escape(track.summary),
                    html_escape(track_level_label(track.default_level)),
                    html_escape(track_level_label(effective_level)),
                    track.topics.len(),
                    track.records.len(),
                    track.prerequisites.len(),
                    html_escape(&prereq_summary),
                    html_escape(&href),
                    html_escape(track.audience),
                )
            })
            .collect::<Vec<_>>()
            .join("");

        let sel = |expected: &str| -> &'static str {
            if selected_level == Some(expected) {
                " selected"
            } else {
                ""
            }
        };

        format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Adaptive Learning Tracks — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">&larr; FactorDB Index</a>
      <h1>Adaptive Learning Tracks</h1>
      <p class="muted">Prerequisite-driven Foundations, Factorization, and RSA/GNFS tracks that adapt next recommendations to your experience level.</p>
    </div>
    <nav class="workspace-header-links" aria-label="Related FactorDB pages">
      <a class="pill" href="map">Knowledge Map</a>
      <a class="pill" href="workspaces">Research Workspaces</a>
      <a class="pill" href="map#workbenches">Research Workbenches</a>
      <a class="pill" href="explore/recommend">Recommend</a>
      <a class="pill" href="missions">Missions</a>
    </nav>
  </header>
  <section class="panel">
    <h2>Experience Level</h2>
    <p class="muted" style="margin-top:0;">Select an experience level to tailor each track&rsquo;s curriculum order and next recommended nodes (stateless, no account required):</p>
    <form class="wizard-form" method="get" action="tracks" style="display:flex;gap:0.65rem;align-items:center;flex-wrap:wrap;">
      <label>
        <span class="label">Level</span>
        <select name="level">
          <option value="beginner"{}>Beginner</option>
          <option value="intermediate"{}>Intermediate</option>
          <option value="advanced"{}>Advanced</option>
        </select>
      </label>
      <button type="submit">Apply Level</button>
      <a class="pill" href="tracks">Track Defaults</a>
    </form>
  </section>
  <section class="workspace-directory" aria-label="Available learning tracks">
    {cards}
  </section>
</main>
</body>
</html>"##,
            sel("beginner"),
            sel("intermediate"),
            sel("advanced"),
        )
    }

    pub fn render_track_html(&self, slug: &str, level: Option<&str>) -> Result<String, MathError> {
        let track = TRACKS
            .iter()
            .find(|track| track.slug.eq_ignore_ascii_case(slug.trim()))
            .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown learning track"))?;
        let active_level = level
            .map(normalize_track_level)
            .unwrap_or(track.default_level);

        let prereq_items: String = track
            .prerequisites
            .iter()
            .map(|p| format!("<li>{}</li>", html_escape(p)))
            .collect::<Vec<_>>()
            .join("");

        let prereq_track_links: String = track
            .prereq_tracks
            .iter()
            .filter_map(|slug| TRACKS.iter().find(|t| t.slug == *slug))
            .map(|t| {
                format!(
                    "<a class=\"pill\" href=\"{}?level={}\">&larr; Prerequisite: {}</a>",
                    html_escape(t.slug),
                    html_escape(active_level),
                    html_escape(t.title),
                )
            })
            .collect::<Vec<_>>()
            .join(" ");

        let mut topic_order: Vec<&'static str> = track.topics.to_vec();
        if active_level == "beginner" {
            topic_order.sort_by_key(|slug| topic_difficulty_rank(slug));
        } else if active_level == "advanced" {
            topic_order.sort_by_key(|slug| std::cmp::Reverse(topic_difficulty_rank(slug)));
        }
        let topic_rows: String = topic_order
            .iter()
            .filter_map(|tslug| TOPIC_DEFS.iter().find(|t| t.slug == *tslug))
            .map(|t| {
                format!(
                    "<div style=\"padding:0.55rem 0.2rem;border-bottom:1px solid var(--border);\"><a href=\"../topics/{}\"><strong>{}</strong></a><p class=\"muted\" style=\"margin:0.3rem 0 0;font-size:0.86rem;\">{}</p></div>",
                    html_escape(t.slug),
                    html_escape(t.title),
                    html_escape(t.summary),
                )
            })
            .collect::<Vec<_>>()
            .join("");

        let mut record_order: Vec<&'static str> = track.records.to_vec();
        if active_level == "beginner" {
            record_order.sort_by_key(|label| record_difficulty_rank(label));
        } else if active_level == "advanced" {
            record_order.sort_by_key(|label| std::cmp::Reverse(record_difficulty_rank(label)));
        }
        let mut record_rows = String::new();
        for label in &record_order {
            if let Some((record_label, n, detail)) = workspace_record_by_label(label) {
                let status = self
                    .lookup(n)
                    .map(|r| status_label(r.record.status))
                    .unwrap_or("U");
                record_rows.push_str(&format!(
                    "<tr><td><a href=\"../{}\"><strong>{}</strong></a></td><td><span class=\"badge badge-{}\">{}</span></td><td class=\"muted\">{}</td></tr>",
                    html_escape(n),
                    html_escape(record_label),
                    status,
                    status,
                    html_escape(detail),
                ));
            }
        }

        let recommendations = self.track_recommendations(track, active_level)?;
        let rec_cards: String = recommendations
            .iter()
            .map(|rec| {
                format!(
                    "<div style=\"padding:0.65rem 0.2rem;border-bottom:1px solid var(--border);\"><div style=\"display:flex;justify-content:space-between;align-items:center;gap:0.45rem;flex-wrap:wrap;\"><a href=\"{}\"><strong>{}</strong></a><span class=\"badge\">Score {}</span></div><p class=\"muted\" style=\"font-size:0.8rem;margin:0.25rem 0 0;\"><strong>Why?</strong> {}</p></div>",
                    html_escape(&rec.href),
                    html_escape(&rec.label),
                    rec.score,
                    html_escape(&rec.reason),
                )
            })
            .collect::<Vec<_>>()
            .join("");

        let level_pills: String = ["beginner", "intermediate", "advanced"]
            .iter()
            .map(|lvl| {
                let active_style = if *lvl == active_level {
                    " style=\"border-color:var(--accent);font-weight:700;\""
                } else {
                    ""
                };
                format!(
                    "<a class=\"pill\" href=\"{}?level={lvl}\"{active_style}>{}</a>",
                    html_escape(track.slug),
                    html_escape(track_level_label(lvl)),
                )
            })
            .collect::<Vec<_>>()
            .join(" ");

        let sel = |expected: &str| -> &'static str {
            if active_level == expected {
                " selected"
            } else {
                ""
            }
        };

        let next_track_link = track
            .next_track
            .and_then(|ns| TRACKS.iter().find(|t| t.slug == ns))
            .map(|t| {
                format!(
                    "<a class=\"pill\" href=\"{}?level={}\">Next Track: {} &rarr;</a>",
                    html_escape(t.slug),
                    html_escape(active_level),
                    html_escape(t.title),
                )
            })
            .unwrap_or_default();

        let level_note = match active_level {
            "beginner" => "Beginner mode prioritizes conceptual foundations, smaller milestone records, and interactive entry tools.",
            "advanced" => "Advanced mode prioritizes asymptotic crossovers, GNFS/ECM research dossiers, and landmark Challenge records.",
            _ => "Intermediate mode balances algorithm mechanics, comparative trade-offs, and guided research missions.",
        };
        let related_workbenches = workbenches_for_track(track);
        let workbench_panel = if related_workbenches.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"panel\"><h2>Research workbenches</h2><p class=\"muted\">Explore the dossiers connected to this track's topics, with your selected difficulty carried forward:</p><div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;\">{}</div></section>",
                workbench_links(&related_workbenches, "../workbench/", active_level)
            )
        };

        Ok(format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{}, Adaptive Learning Track</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../tracks?level={}">&larr; All Learning Tracks</a>
      <h1>{}</h1>
      <p class="muted">{}</p>
    </div>
    <nav class="workspace-header-links" aria-label="Related FactorDB pages">
      <a class="pill" href="../map">Knowledge Map</a>
      <a class="pill" href="../workspaces">Workspaces</a>
      <a class="pill" href="../explore/recommend?interest={}&amp;level={}">Recommend</a>
    </nav>
  </header>

  <section class="panel">
    <h2>1. Select Experience Level</h2>
    <p class="muted" style="margin-top:0;">{level_note}</p>
    <div style="display:flex;gap:0.5rem;flex-wrap:wrap;align-items:center;margin-bottom:0.75rem;">
      {level_pills}
    </div>
    <form class="wizard-form" method="get" action="{}" style="display:flex;gap:0.55rem;align-items:center;flex-wrap:wrap;">
      <select name="level">
        <option value="beginner"{}>Beginner</option>
        <option value="intermediate"{}>Intermediate</option>
        <option value="advanced"{}>Advanced</option>
      </select>
      <button type="submit">Update Recommendations</button>
    </form>
  </section>

  <section class="panel">
    <h2>2. Prerequisites</h2>
    <ul>{prereq_items}</ul>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">{prereq_track_links} {next_track_link}</div>
  </section>
  {workbench_panel}

  <section class="panel">
    <h2>3. Track Topics ({} Order)</h2>
    <div class="stats-grid">{topic_rows}</div>
  </section>

  <section class="panel">
    <h2>4. Benchmark Records</h2>
    <table>
      <thead><tr><th>Record</th><th>Status</th><th>Context</th></tr></thead>
      <tbody>{record_rows}</tbody>
    </table>
  </section>

  <section class="panel">
    <h2>5. Next Recommended Content ({})</h2>
    <p class="muted" style="margin-top:0;">Graph-scored next steps combining track topics, records, missions, and your selected experience level:</p>
    <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(230px,1fr));gap:0.6rem;">
      {rec_cards}
    </div>
  </section>
</main>
</body>
</html>"##,
            html_escape(track.title),
            html_escape(active_level),
            html_escape(track.title),
            html_escape(track.summary),
            html_escape(track.recommend_interest),
            html_escape(active_level),
            html_escape(track.slug),
            sel("beginner"),
            sel("intermediate"),
            sel("advanced"),
            html_escape(track_level_label(active_level)),
            html_escape(track_level_label(active_level)),
        ))
    }

    fn track_recommendations(
        &self,
        track: &TrackDef,
        level: &str,
    ) -> Result<Vec<GraphRec>, MathError> {
        let mut recommendations = Vec::new();
        for label in track.records {
            if let Some((_, n, _)) = workspace_record_by_label(label) {
                let record = self.lookup(n)?;
                for mut rec in recommend_for_record_at_level(&record, level) {
                    if strip_level_fit_contribution(&mut rec, level) {
                        continue;
                    }
                    rec.href = format!("../{}", rec.href);
                    push_workspace_rec(&mut recommendations, rec);
                }
            }
        }
        for slug in track.topics {
            if let Some(topic) = TOPIC_DEFS.iter().find(|t| t.slug == *slug) {
                for mut rec in recommend_for_topic_at_level(topic, level) {
                    if strip_level_fit_contribution(&mut rec, level) {
                        continue;
                    }
                    push_workspace_rec(&mut recommendations, rec);
                }
            }
        }
        for mission_id in track.missions {
            if let Some((idx, mission)) = MISSIONS
                .iter()
                .enumerate()
                .find(|(_, m)| m.id == *mission_id)
            {
                for mut rec in recommend_for_mission_at_level(mission, idx, level) {
                    if strip_level_fit_contribution(&mut rec, level) {
                        continue;
                    }
                    if !rec.href.starts_with('#') {
                        rec.href = format!("../{}", rec.href);
                    } else {
                        rec.href = format!("../missions{}", rec.href);
                    }
                    push_workspace_rec(&mut recommendations, rec);
                }
            }
        }
        for wslug in track.workspaces {
            if let Some(w) = WORKSPACES.iter().find(|w| w.slug == *wslug) {
                let bonus = if level == "advanced" {
                    WEIGHT_LEVEL_FIT
                } else {
                    0
                };
                push_workspace_rec(
                    &mut recommendations,
                    GraphRec {
                        score: WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_TOPIC + bonus,
                        label: format!("Workspace: {}", w.title),
                        href: format!("../workspaces/{}", w.slug),
                        reason: if level == "advanced" {
                            format!(
                                "Shared Research Workspace • Level Fit (Advanced, +{})",
                                WEIGHT_LEVEL_FIT
                            )
                        } else {
                            "Shared Research Workspace".to_string()
                        },
                    },
                );
            }
        }

        let base = recommendations.iter().map(|r| r.score).max().unwrap_or(15);
        apply_level_fit(&mut recommendations, level, "../");

        push_workspace_rec(
            &mut recommendations,
            GraphRec {
                score: base + 1,
                label: format!("Recommendation Engine ({})", track_level_label(level)),
                href: format!(
                    "../explore/recommend?interest={}&level={}",
                    track.recommend_interest, level
                ),
                reason: format!("Adaptive Intent Route ({})", track_level_label(level)),
            },
        );

        recommendations.retain(|rec| !rec.href.starts_with("../tracks/"));
        recommendations.sort_by(|a, b| {
            std::cmp::Reverse(a.score)
                .cmp(&std::cmp::Reverse(b.score))
                .then_with(|| a.label.cmp(&b.label))
        });
        Ok(select_level_fit_recommendations(&recommendations, 6))
    }

    pub fn render_map_html(&self) -> String {
        self.render_map_html_at_level(None)
    }

    pub fn render_map_html_at_level(&self, level: Option<&str>) -> String {
        let active_level = normalize_track_level(level.unwrap_or("intermediate"));
        let stats = self.stats();
        let col_pills: String = COLLECTIONS
            .iter()
            .map(|c| {
                format!(
                    "<a class=\"pill\" href=\"collections/{}\">{} ({})</a>",
                    html_escape(c.slug),
                    html_escape(c.title),
                    c.entries.len()
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let topic_pills: String = TOPIC_DEFS
            .iter()
            .map(|t| {
                format!(
                    "<a class=\"pill\" href=\"topics/{}\">{}</a>",
                    html_escape(t.slug),
                    html_escape(t.title)
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let guide_pills: String = RESEARCH_GUIDES
            .iter()
            .map(|g| {
                format!(
                    "<a class=\"pill\" href=\"guides/{}\">{}</a>",
                    html_escape(g.slug),
                    html_escape(g.slug.to_uppercase().as_str())
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let all_workbenches: Vec<_> = WORKSPACES.iter().collect();
        let workbench_pills = workbench_links(&all_workbenches, "workbench/", active_level);
        let workbench_network = build_workbench_network();
        let connected_workbench_rows =
            render_top_connected_workbench_rows(&workbench_network, active_level);

        let mut rel_rows = String::new();
        for t in TOPIC_DEFS {
            let mut rec_links = String::new();
            for (lbl, n_str) in t.records.iter().take(4) {
                let st_badge = self
                    .lookup(n_str)
                    .map(|r| {
                        let st = status_label(r.record.status);
                        format!(" <span class=\"badge badge-{st}\">{st}</span>")
                    })
                    .unwrap_or_default();
                rec_links.push_str(&format!(
                    "<a class=\"pill\" href=\"{}\">{}{}</a> ",
                    html_escape(n_str),
                    html_escape(lbl),
                    st_badge
                ));
            }
            let methods_str: String = t
                .methods
                .iter()
                .map(|m| {
                    let m_esc = html_escape(m);
                    format!("<a href=\"method/{m_esc}\"><code>{m_esc}</code></a>")
                })
                .collect::<Vec<_>>()
                .join(", ");
            rel_rows.push_str(&format!(
                "<tr><td><strong><a href=\"topics/{}\">{}</a></strong></td><td>{methods_str}</td><td><div style=\"display:flex;gap:0.35rem;flex-wrap:wrap;\">{rec_links}</div></td></tr>",
                html_escape(t.slug),
                html_escape(t.title),
            ));
        }

        let TopConnectedNodes {
            records: top_records,
            topics: top_topics,
            methods: top_methods,
        } = self.compute_top_connected_nodes();
        let mut dynamic_rec_rows = String::new();
        for (lbl, n_str, _deg) in top_records.iter().take(4) {
            if let Ok(res) = self.lookup(n_str) {
                let recommendations = recommend_for_record_at_level(&res, active_level);
                let pills: String = select_level_fit_recommendations(&recommendations, 5)
                    .into_iter()
                    .map(|rec| {
                        format!(
                            "<div style=\"padding:0.55rem 0.2rem;border-bottom:1px solid var(--border);\"><div style=\"display:flex;justify-content:space-between;align-items:center;gap:0.4rem;flex-wrap:wrap;\"><a href=\"{}\"><strong>{}</strong></a><span class=\"badge\">Score {}</span></div><p class=\"muted\" style=\"font-size:0.78rem;margin:0.25rem 0 0;\">{}</p></div>",
                            html_escape(&rec.href),
                            html_escape(&rec.label),
                            rec.score,
                            html_escape(&rec.reason),
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("");
                dynamic_rec_rows.push_str(&format!(
                    "<tr><td><a href=\"{}\">{}</a></td><td>{pills}</td></tr>",
                    html_escape(n_str),
                    html_escape(lbl)
                ));
            }
        }
        let top_rec_rows: String = top_records
            .iter()
            .map(|(lbl, n_str, deg)| {
                format!(
                    "<tr><td><a href=\"{}\">{}</a></td><td>{deg} pts</td></tr>",
                    html_escape(n_str),
                    html_escape(lbl)
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let top_topic_rows: String = top_topics
            .iter()
            .map(|(title, slug, deg)| {
                format!(
                    "<tr><td><a href=\"topics/{}\">{}</a></td><td>{deg} pts</td></tr>",
                    html_escape(slug),
                    html_escape(title)
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let top_method_rows: String = top_methods
            .iter()
            .map(|(method, deg)| {
                let m_esc = html_escape(method);
                format!(
                    "<tr><td><a href=\"method/{m_esc}\"><code>{m_esc}</code></a></td><td>{deg} pts</td></tr>"
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let level_form =
            render_level_form("/factordb/map", active_level, "Recommendation difficulty");

        format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Knowledge Map, FactorDB</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">&larr; FactorDB Index</a>
      <h1>Knowledge Map</h1>
      <p class="muted">Central navigation hub across collections, topics, methods, records, guides, missions, and exploration paths</p>
    </div>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="graph?level={active_level}">Graph Navigator</a>
      <a class="pill" href="graph/path?level={active_level}">Path Finder</a>
      <a class="pill" href="paths">Paths</a>
      <a class="pill" href="missions">Missions</a>
      <a class="pill" href="workspaces">Workspaces</a>
      <a class="pill" href="#workbenches">Research Workbenches</a>
      <a class="pill" href="#workbench-network">Research Network</a>
      <a class="pill" href="explore/recommend">Recommend</a>
      <a class="pill" href="explore/which-algorithm">Wizard</a>
      <a class="pill" href="timeline">Timeline</a>
    </div>
  </header>
  {level_form}
  <section class="stats-grid">
    <div class="card"><span class="label">Collections</span><strong>{}</strong></div>
    <div class="card"><span class="label">Topics</span><strong>{}</strong></div>
    <div class="card"><span class="label">Research Guides</span><strong>{}</strong></div>
    <div class="card"><span class="label">Stored Records</span><strong>{}</strong></div>
  </section>
  <section class="panel">
    <h2>1. Collections</h2>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">{col_pills}</div>
  </section>
  <section class="panel">
    <h2>2. Topics &amp; Algorithms</h2>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">{topic_pills}</div>
  </section>
  <section class="panel">
    <h2>3. Learning &amp; Guided Journeys</h2>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="learn">Foundations Learn (7 Lessons)</a>
      <a class="pill" href="learn/advanced">Advanced Factoring Track + Case Studies</a>
      <a class="pill" href="tracks">Adaptive Learning Tracks</a>
      <a class="pill" href="explore/journey">Personalized Journeys</a>
      <a class="pill" href="missions">Research Missions &amp; M127 Investigation</a>
      <a class="pill" href="paths">Exploration Paths (4 Routes)</a>
      <a class="pill" href="workspaces">Research Workspaces</a>
    </div>
  </section>
  <section class="panel" id="workbenches">
    <h2>Research Workbenches</h2>
    <p class="muted">Open a level-aware dossier assembled from the topics, records, guides, missions, and history connected to each domain:</p>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">{workbench_pills}</div>
  </section>
  <section class="panel" id="workbench-network">
    <h2>Top Connected Workbenches</h2>
    <p class="muted">RSA, GNFS, and ECM hubs ranked by their aggregate graph scores. Strongest links and the selected difficulty are shown for each workbench.</p>
    <ol class="workspace-recommendations">{connected_workbench_rows}</ol>
  </section>
  <section class="panel">
    <h2>4. Tools, Research Guides &amp; Analytics</h2>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="timeline">Historical Breakthroughs Timeline</a>
      <a class="pill" href="compare">Side-by-Side Comparisons</a>
      <a class="pill" href="explore/which-algorithm">Algorithm Selection Wizard</a>
      <a class="pill" href="guides">All Research Guides</a>
      {guide_pills}
      <a class="pill" href="dashboard">Dashboard</a>
      <a class="pill" href="highlights">Highlights</a>
      <a class="pill" href="methods">Method Leaderboard</a>
    </div>
  </section>
  <section class="panel">
    <h2>5. Path Overlay</h2>
    <p class="muted">Jump straight into a curated path across the map:</p>
    <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
      <a class="pill" href="paths#path-crypto">Cryptography Path (Semiprimes &rarr; RSA-155)</a>
      <a class="pill" href="paths#path-factor">Factorization Path (Rho &rarr; GNFS)</a>
      <a class="pill" href="paths#path-primes">Prime Discovery Path (Mersenne &rarr; M127)</a>
      <a class="pill" href="paths#path-fermat">Fermat &amp; Cunningham Path (F5 &rarr; Lifecycle)</a>
    </div>
  </section>
  <section class="panel">
    <h2>6. Topic &rarr; Method &rarr; Record Relationships</h2>
    <table>
      <thead><tr><th>Topic</th><th>Methods</th><th>Representative Records</th></tr></thead>
      <tbody>{rel_rows}</tbody>
    </table>
  </section>
  <section class="panel">
    <h2>7. Recommended Next Nodes</h2>
    <p class="muted">Difficulty-aware, graph-ranked next stops for the most connected anchor records. Scores include an explainable +3 Level Fit bonus where applicable:</p>
    <table>
      <thead><tr><th>Anchor Node</th><th>Recommended Next</th></tr></thead>
      <tbody>{dynamic_rec_rows}</tbody>
    </table>
  </section>
  <section class="panel">
    <h2>8. Top Connected Nodes</h2>
    <p class="muted">Graph centrality computed live across collections, topics, methods, guides, missions, and stored records:</p>
    <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:1rem;">
      <div>
        <h3>Most Important Records</h3>
        <table><thead><tr><th>Record</th><th>Degree</th></tr></thead><tbody>{top_rec_rows}</tbody></table>
      </div>
      <div>
        <h3>Most Linked Topics</h3>
        <table><thead><tr><th>Topic</th><th>Degree</th></tr></thead><tbody>{top_topic_rows}</tbody></table>
      </div>
      <div>
        <h3>Most Referenced Methods</h3>
        <table><thead><tr><th>Method</th><th>References</th></tr></thead><tbody>{top_method_rows}</tbody></table>
      </div>
    </div>
  </section>
</main>
</body>
</html>"##,
            COLLECTIONS.len(),
            TOPIC_DEFS.len(),
            RESEARCH_GUIDES.len(),
            stats.records,
            connected_workbench_rows = connected_workbench_rows,
            active_level = html_escape(active_level)
        )
    }

    pub fn render_graph_navigator_html(
        &self,
        node: Option<&str>,
        level: Option<&str>,
    ) -> Result<String, MathError> {
        let active_level = normalize_track_level(level.unwrap_or("intermediate"));
        let active_level_label = track_level_label(active_level);
        let active_node = self.resolve_graph_node(node)?;
        let active_id = active_node.id();
        let active_meta = active_node.meta(self);
        let connections = self.graph_connections_for_node(&active_node, active_level)?;
        let trails = self.build_graph_research_trails(&active_node, &connections, active_level)?;

        let catalog_records = self.collect_graph_records();
        let catalog_methods = self.collect_known_methods();
        let node_options = self.render_graph_node_select_options(&active_id);
        let level_options = render_level_select_options(active_level);

        let browse_pills = |items: Vec<(String, String)>| -> String {
            items
                .into_iter()
                .map(|(node_id, label)| {
                    let is_active = node_id == active_id;
                    let cls = if is_active {
                        "pill graph-pill-active"
                    } else {
                        "pill"
                    };
                    format!(
                        "<a class=\"{cls}\" href=\"graph?node={}&amp;level={}\">{}</a>",
                        html_escape(&node_id),
                        html_escape(active_level),
                        html_escape(&label)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ")
        };

        let workbench_pills = browse_pills(
            WORKSPACES
                .iter()
                .map(|w| (format!("workbench:{}", w.slug), w.code.to_string()))
                .collect(),
        );
        let topic_pills = browse_pills(
            TOPIC_DEFS
                .iter()
                .map(|t| (format!("topic:{}", t.slug), t.title.to_string()))
                .collect(),
        );
        let method_pills = browse_pills(
            catalog_methods
                .iter()
                .take(10)
                .map(|m| (format!("method:{m}"), m.clone()))
                .collect(),
        );
        let record_pills = browse_pills(
            catalog_records
                .iter()
                .take(10)
                .map(|(lbl, n, _)| (format!("record:{n}"), lbl.clone()))
                .collect(),
        );
        let guide_pills = browse_pills(
            RESEARCH_GUIDES
                .iter()
                .map(|g| {
                    (
                        format!("guide:{}", g.slug),
                        guide_pill_label(g.slug, g.title),
                    )
                })
                .collect(),
        );
        let mission_pills = browse_pills(
            MISSIONS
                .iter()
                .map(|m| (format!("mission:{}", m.id), mission_short_label(m)))
                .collect(),
        );
        let track_pills = browse_pills(
            TRACKS
                .iter()
                .map(|tr| (format!("track:{}", tr.slug), tr.title.to_string()))
                .collect(),
        );

        let connection_rows: String = connections
            .iter()
            .take(12)
            .map(|conn| {
                let inspect_link = conn.target_node_id.as_ref().map_or_else(String::new, |id| {
                    format!(
                        " <a class=\"pill\" href=\"graph?node={}&amp;level={}\">Inspect in Graph &rarr;</a>",
                        html_escape(id),
                        html_escape(active_level)
                    )
                });
                format!(
                    "<li class=\"graph-connection-row\"><div class=\"graph-connection-top\"><div class=\"graph-connection-title\"><span class=\"badge\">{}</span> <a href=\"{}\"><strong>{}</strong></a></div><div class=\"graph-connection-actions\"><span class=\"badge\">Score {} pts</span>{}</div></div><p class=\"muted graph-reason\" data-slop-allow=\"oversized-number\"><strong>Why?</strong> {}</p></li>",
                    html_escape(conn.kind),
                    html_escape(&conn.href),
                    html_escape(&conn.label),
                    conn.score,
                    inspect_link,
                    html_escape(&conn.reason),
                )
            })
            .collect::<Vec<_>>()
            .join("");

        let trail_cards: String = trails
            .into_iter()
            .map(|trail| {
                let steps_html: String = trail
                    .steps
                    .into_iter()
                    .enumerate()
                    .map(|(idx, step)| {
                        let inspect = step.node_id.as_ref().map_or_else(String::new, |id| {
                            format!(
                                "<a class=\"pill\" href=\"graph?node={}&amp;level={}\">Focus node</a>",
                                html_escape(id),
                                html_escape(active_level)
                            )
                        });
                        format!(
                            "<li class=\"graph-trail-step\"><span class=\"graph-step-num\">{}</span><div class=\"graph-trail-body\"><div class=\"graph-trail-head\"><span class=\"badge\">{}</span> <a href=\"{}\"><strong>{}</strong></a></div><p class=\"muted graph-reason\">{}</p></div><div class=\"graph-trail-links\">{}</div></li>",
                            idx + 1,
                            html_escape(step.kind),
                            html_escape(&step.href),
                            html_escape(&step.label),
                            html_escape(&step.note),
                            inspect
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("");
                format!(
                    "<article class=\"panel graph-trail-card\"><h3>{}</h3><p class=\"muted\" style=\"margin-top:0;\">{}</p><ol class=\"graph-trail-list\">{}</ol><div style=\"margin-top:0.75rem;\"><a class=\"pill\" href=\"{}\">{}</a></div></article>",
                    html_escape(&trail.title),
                    html_escape(&trail.summary),
                    steps_html,
                    html_escape(&trail.cta_href),
                    html_escape(&trail.cta_label),
                )
            })
            .collect::<Vec<_>>()
            .join("");

        let active_facts_html: String = active_meta
            .facts
            .iter()
            .map(|f| format!("<span class=\"badge\">{}</span>", html_escape(f)))
            .collect::<Vec<_>>()
            .join(" ");
        let neighborhood_svg = render_graph_neighborhood_svg(
            active_node.kind_label(),
            &active_meta.title,
            &connections,
            active_level,
        );

        Ok(format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Research Graph Navigator — FactorDB</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap">
  <header class="top workspace-header">
    <div>
      <a class="muted" href="map?level={active_level}">&larr; Knowledge Map</a>
      <h1>Research Graph Navigator</h1>
      <p class="muted">Zero-JS graph explorer across FactorDB workbenches, topics, methods, records, guides, missions, and tracks with explainable relationship scores.</p>
    </div>
    <nav class="workspace-header-links" aria-label="Related FactorDB pages">
      <a class="pill" href="graph/path?from={active_id_esc}&amp;level={active_level}">Path Finder</a>
      <a class="pill" href="map?level={active_level}">Knowledge Map</a>
      <a class="pill" href="workspaces?level={active_level}">Workspaces</a>
      <a class="pill" href="tracks?level={active_level}">Tracks</a>
      <a class="pill" href="explore/recommend?level={active_level}">Recommend</a>
      <a class="pill" href="explore/journey?difficulty={active_level}">Journeys</a>
      <a class="pill" href="missions?level={active_level}">Missions</a>
      <a class="pill" href="paths">Paths</a>
    </nav>
  </header>

  <section class="panel">
    <h2>1. Node Explorer</h2>
    <p class="muted" style="margin-top:0;">Select any graph node and difficulty level to inspect its neighborhood, relationship scores, and suggested research trails:</p>
    <form class="wizard-form graph-explorer-form" method="get" action="graph">
      <label>
        <span class="label">Graph Node</span>
        <select name="node">{node_options}</select>
      </label>
      <label>
        <span class="label">Difficulty Level</span>
        <select name="level">{level_options}</select>
      </label>
      <button type="submit">Inspect Node</button>
    </form>
    <div class="graph-browse-grid" aria-label="Quick node browser">
      <div class="graph-browse-row"><strong>Workbenches:</strong> {workbench_pills}</div>
      <div class="graph-browse-row"><strong>Topics:</strong> {topic_pills}</div>
      <div class="graph-browse-row"><strong>Methods:</strong> {method_pills}</div>
      <div class="graph-browse-row"><strong>Records:</strong> {record_pills}</div>
      <div class="graph-browse-row"><strong>Guides:</strong> {guide_pills}</div>
      <div class="graph-browse-row"><strong>Missions:</strong> {mission_pills}</div>
      <div class="graph-browse-row"><strong>Tracks:</strong> {track_pills}</div>
    </div>
  </section>

  <section class="panel" id="active-node">
    <div style="display:flex;justify-content:space-between;align-items:flex-start;gap:1rem;flex-wrap:wrap;">
      <div>
        <div style="display:flex;gap:0.45rem;align-items:center;flex-wrap:wrap;margin-bottom:0.35rem;">
          <span class="badge">{kind_label}</span>
          <span class="badge">Difficulty: {active_level_label}</span>
          {active_facts_html}
        </div>
        <h2 style="margin:0 0 0.35rem;">{node_title}</h2>
        <p class="muted" style="margin:0;" data-slop-allow="oversized-number">{node_summary}</p>
      </div>
      <div style="display:flex;gap:0.45rem;flex-wrap:wrap;">
        <a class="pill" href="{node_page_href}">Open {kind_label} page &rarr;</a>
        <a class="pill" href="graph/path?from={active_id_esc}&amp;level={active_level}">Find Path from Here &rarr;</a>
        <a class="pill" href="graph?node=workbench:rsa&amp;level={active_level}">Reset to RSA Hub</a>
      </div>
    </div>
  </section>

  <section class="panel" id="neighborhood-map">
    <div class="graph-path-header" style="margin-bottom:0.6rem;">
      <div>
        <h2 style="margin-bottom:0.2rem;">Neighborhood Diagram</h2>
        <p class="muted" style="margin:0;">Server-rendered SVG view of <strong>{node_title}</strong> and its highest-scoring adjacent nodes. Click any node to focus it.</p>
      </div>
      <a class="pill" href="../v1/factordb/graph?node={active_id_esc}&amp;level={active_level}">JSON API</a>
    </div>
    <div class="graph-svg-wrap">{neighborhood_svg}</div>
  </section>

  <section class="panel" id="connections">
    <h2>2. Explainable Connections ({conn_count})</h2>
    <p class="muted" style="margin-top:0;">Ranked using the existing FactorDB graph weights (shared topic, collection, method, mission, guide, path, centrality, and +{level_fit_weight} Level Fit for {active_level_label}).</p>
    <ul class="graph-connection-list">{connection_rows}</ul>
  </section>

  <section id="trails">
    <h2>3. Suggested Research Trails</h2>
    <p class="muted" style="margin-top:0;">Connected multi-hop routes seeded from <strong>{node_title}</strong> and tailored to {active_level_label} study.</p>
    <div class="graph-trails-grid">{trail_cards}</div>
  </section>
</main>
</body>
</html>"##,
            active_level = html_escape(active_level),
            active_level_label = html_escape(active_level_label),
            active_id_esc = html_escape(&active_id),
            kind_label = html_escape(active_node.kind_label()),
            node_title = html_escape(&active_meta.title),
            node_summary = html_escape(&active_meta.summary),
            node_page_href = html_escape(&graph_page_href(&active_meta.page_href, active_level)),
            conn_count = connections.len().min(12),
            level_fit_weight = WEIGHT_LEVEL_FIT,
        ))
    }

    pub fn render_graph_path_html(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        level: Option<&str>,
    ) -> Result<String, MathError> {
        let active_level = normalize_track_level(level.unwrap_or("intermediate"));
        let active_level_label = track_level_label(active_level);

        let raw_from = from
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("record:18446744073709551617");
        let raw_to = to
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("topic:ecm");

        let start_node = self.resolve_graph_node(Some(raw_from))?;
        let target_node = self.resolve_graph_node(Some(raw_to))?;
        let start_id = start_node.id();
        let target_id = target_node.id();
        let start_meta = start_node.meta(self);
        let target_meta = target_node.meta(self);

        let from_options = self.render_graph_node_select_options(&start_id);
        let to_options = self.render_graph_node_select_options(&target_id);
        let level_options = render_level_select_options(active_level);

        let solution = self.find_best_graph_path(&start_node, &target_node, active_level)?;

        let preset_pairs = [
            (
                "F6 -> ECM",
                "record:18446744073709551617",
                "topic:ecm",
            ),
            (
                "Foundations Track -> RSA-155",
                "track:foundations",
                "record:10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897",
            ),
            (
                "Pollard p - 1 -> Cunningham Workbench",
                "method:pm1",
                "workbench:cunningham",
            ),
            (
                "M127 -> RSA Challenge",
                "record:170141183460469231731687303715884105727",
                "workbench:rsa",
            ),
        ];
        let preset_pills: String = preset_pairs
            .into_iter()
            .map(|(label, pf, pt)| {
                let active = pf == start_id && pt == target_id;
                let cls = if active {
                    "pill graph-pill-active"
                } else {
                    "pill"
                };
                format!(
                    "<a class=\"{cls}\" href=\"path?from={}&amp;to={}&amp;level={}\">{}</a>",
                    html_escape(pf),
                    html_escape(pt),
                    html_escape(active_level),
                    html_escape(label),
                )
            })
            .collect::<Vec<_>>()
            .join(" ");

        let start_page_href =
            graph_page_href_with_prefix(&start_meta.page_href, active_level, "../");
        let target_page_href =
            graph_page_href_with_prefix(&target_meta.page_href, active_level, "../");

        let route_section = match solution {
            Some(sol) if sol.hops.is_empty() => {
                let path_svg = render_graph_path_svg(
                    &start_id,
                    start_node.kind_label(),
                    &start_meta.title,
                    &[],
                    active_level,
                    0,
                );
                format!(
                    "<section class=\"panel\" id=\"path-result\">\
<div class=\"graph-path-header\">\
<div>\
<h2>2. Route Summary (0 hops)</h2>\
<p class=\"muted\" style=\"margin:0;\">Start and target resolve to the same graph node: <strong>{}</strong>.</p>\
</div>\
<a class=\"pill\" href=\"../../v1/factordb/graph?from={}&amp;to={}&amp;level={}\">JSON API</a>\
</div>\
<div class=\"graph-svg-wrap\">{path_svg}</div>\
<div class=\"graph-path-summary\">\
<span class=\"badge\">{}</span>\
<a href=\"{}\"><strong>{}</strong></a>\
<span class=\"badge\">0 hops</span>\
<span class=\"badge\">Difficulty: {}</span>\
<a class=\"pill\" href=\"../graph?node={}&amp;level={}\">Inspect in Graph &rarr;</a>\
</div>\
</section>",
                    html_escape(&start_meta.title),
                    html_escape(&start_id),
                    html_escape(&target_id),
                    html_escape(active_level),
                    html_escape(start_node.kind_label()),
                    html_escape(&start_page_href),
                    html_escape(&start_meta.title),
                    html_escape(active_level_label),
                    html_escape(&start_id),
                    html_escape(active_level),
                )
            }
            Some(sol) => {
                let hop_count = sol.hops.len();
                let path_svg = render_graph_path_svg(
                    &start_id,
                    start_node.kind_label(),
                    &start_meta.title,
                    &sol.hops,
                    active_level,
                    sol.total_score,
                );
                let mut steps_html = String::new();
                steps_html.push_str(&format!(
                    "<li class=\"graph-path-node\">\
<div class=\"graph-path-node-head\">\
<span class=\"graph-step-num\">1</span>\
<span class=\"badge\">{}</span>\
<a href=\"{}\"><strong>{}</strong></a>\
<a class=\"pill\" href=\"../graph?node={}&amp;level={}\">Inspect in Graph &rarr;</a>\
</div>\
<p class=\"muted graph-reason\" data-slop-allow=\"oversized-number\">{}</p>\
</li>",
                    html_escape(start_node.kind_label()),
                    html_escape(&start_page_href),
                    html_escape(&start_meta.title),
                    html_escape(&start_id),
                    html_escape(active_level),
                    html_escape(&start_meta.summary),
                ));

                for (idx, hop) in sol.hops.iter().enumerate() {
                    let next_page_href =
                        graph_page_href_with_prefix(&hop.to_href, active_level, "../");
                    steps_html.push_str(&format!(
                        "<li class=\"graph-path-edge\">\
<span class=\"badge\">Hop {}: Score {} pts</span>\
<p class=\"muted graph-reason\" data-slop-allow=\"oversized-number\"><strong>Why?</strong> {}</p>\
</li>\
<li class=\"graph-path-node\">\
<div class=\"graph-path-node-head\">\
<span class=\"graph-step-num\">{}</span>\
<span class=\"badge\">{}</span>\
<a href=\"{}\"><strong>{}</strong></a>\
<a class=\"pill\" href=\"../graph?node={}&amp;level={}\">Inspect in Graph &rarr;</a>\
</div>\
</li>",
                        idx + 1,
                        hop.score,
                        html_escape(&hop.reason),
                        idx + 2,
                        html_escape(hop.to_kind),
                        html_escape(&next_page_href),
                        html_escape(&hop.to_label),
                        html_escape(&hop.to_id),
                        html_escape(active_level),
                    ));
                }

                format!(
                    "<section class=\"panel\" id=\"path-result\">\
<div class=\"graph-path-header\">\
<div>\
<h2>2. Route Summary ({hop_count} {hop_word})</h2>\
<p class=\"muted\" style=\"margin:0;\" data-slop-allow=\"oversized-number\">Shortest highest-weighted path from <strong>{}</strong> to <strong>{}</strong>.</p>\
</div>\
<div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;align-items:center;\">\
<span class=\"badge\">{hop_count} {hop_word}</span>\
<span class=\"badge\">Total score: {} pts</span>\
<span class=\"badge\">Difficulty: {}</span>\
<a class=\"pill\" href=\"../../v1/factordb/graph?from={}&amp;to={}&amp;level={}\">JSON API</a>\
</div>\
</div>\
<div class=\"graph-svg-wrap\" style=\"margin-bottom:0.85rem;\">{path_svg}</div>\
<ol class=\"graph-path-steps\">{steps_html}</ol>\
</section>",
                    html_escape(&start_meta.title),
                    html_escape(&target_meta.title),
                    sol.total_score,
                    html_escape(active_level_label),
                    html_escape(&start_id),
                    html_escape(&target_id),
                    html_escape(active_level),
                    hop_word = if hop_count == 1 { "hop" } else { "hops" },
                )
            }
            None => {
                format!(
                    "<section class=\"panel\" id=\"path-result\">\
<h2>2. No Direct Route Found (within 6 hops)</h2>\
<p class=\"muted\" data-slop-allow=\"oversized-number\">No connected path was found from <strong>{}</strong> to <strong>{}</strong> within 6 graph hops.</p>\
<div style=\"display:flex;gap:0.45rem;flex-wrap:wrap;\">\
<a class=\"pill\" href=\"../graph?node={}&amp;level={}\">Inspect {} in Graph &rarr;</a>\
<a class=\"pill\" href=\"../graph?node={}&amp;level={}\">Inspect {} in Graph &rarr;</a>\
<a class=\"pill\" href=\"path?level={}\">Reset to F6 &rarr; ECM</a>\
</div>\
</section>",
                    html_escape(&start_meta.title),
                    html_escape(&target_meta.title),
                    html_escape(&start_id),
                    html_escape(active_level),
                    html_escape(&start_meta.title),
                    html_escape(&target_id),
                    html_escape(active_level),
                    html_escape(&target_meta.title),
                    html_escape(active_level),
                )
            }
        };

        Ok(format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Research Graph Path Finder — FactorDB</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap">
  <header class="top workspace-header">
    <div>
      <a class="muted" href="../graph?node={start_id_esc}&amp;level={active_level}">&larr; Graph Navigator</a>
      <h1>Research Graph Path Finder</h1>
      <p class="muted">Zero-JS shortest and highest-weighted path solver connecting any two FactorDB concepts, methods, records, guides, missions, tracks, or workbenches.</p>
    </div>
    <nav class="workspace-header-links" aria-label="Related FactorDB pages">
      <a class="pill" href="../graph?node={start_id_esc}&amp;level={active_level}">Graph Navigator</a>
      <a class="pill" href="../map?level={active_level}">Knowledge Map</a>
      <a class="pill" href="../workspaces?level={active_level}">Workspaces</a>
      <a class="pill" href="../tracks?level={active_level}">Tracks</a>
      <a class="pill" href="../explore/recommend?level={active_level}">Recommend</a>
      <a class="pill" href="../explore/journey?difficulty={active_level}">Journeys</a>
    </nav>
  </header>

  <section class="panel">
    <h2>1. Choose Endpoints</h2>
    <p class="muted" style="margin-top:0;">Pick any start node, target node, and difficulty level to trace the weighted path connecting them:</p>
    <form class="wizard-form graph-path-form" method="get" action="path">
      <label>
        <span class="label">From Node</span>
        <select name="from">{from_options}</select>
      </label>
      <label>
        <span class="label">To Node</span>
        <select name="to">{to_options}</select>
      </label>
      <label>
        <span class="label">Difficulty Level</span>
        <select name="level">{level_options}</select>
      </label>
      <button type="submit">Find Path</button>
    </form>
    <div class="graph-browse-grid" aria-label="Example graph routes">
      <div class="graph-browse-row"><strong>Example paths:</strong> {preset_pills}</div>
      <div class="graph-browse-row"><strong>Endpoints:</strong> <a class="pill" href="{start_page_href}">From: {start_title}</a> <a class="pill" href="{target_page_href}">To: {target_title}</a> <a class="pill" href="path?from={target_id_esc}&amp;to={start_id_esc}&amp;level={active_level}">Swap endpoints</a></div>
    </div>
  </section>

  {route_section}
</main>
</body>
</html>"##,
            active_level = html_escape(active_level),
            start_id_esc = html_escape(&start_id),
            target_id_esc = html_escape(&target_id),
            start_title = html_escape(&start_meta.title),
            target_title = html_escape(&target_meta.title),
            start_page_href = html_escape(&start_page_href),
            target_page_href = html_escape(&target_page_href),
        ))
    }

    fn render_graph_node_select_options(&self, selected_id: &str) -> String {
        let catalog_records = self.collect_graph_records();
        let catalog_methods = self.collect_known_methods();

        let render_option = |value: &str, label: &str| {
            let sel = if value == selected_id {
                " selected"
            } else {
                ""
            };
            format!(
                "<option value=\"{}\"{}>{}</option>",
                html_escape(value),
                sel,
                html_escape(label)
            )
        };

        let workbench_opts: String = WORKSPACES
            .iter()
            .map(|w| {
                render_option(
                    &format!("workbench:{}", w.slug),
                    &format!("{} ({})", w.title, w.code),
                )
            })
            .collect();
        let topic_opts: String = TOPIC_DEFS
            .iter()
            .map(|t| render_option(&format!("topic:{}", t.slug), t.title))
            .collect();
        let method_opts: String = catalog_methods
            .iter()
            .map(|m| render_option(&format!("method:{m}"), m))
            .collect();
        let record_opts: String = catalog_records
            .iter()
            .map(|(lbl, n, _)| {
                let value = format!("record:{n}");
                let display = if lbl == n {
                    format!("{n} ({}d)", n.len())
                } else {
                    format!("{lbl} ({}d)", n.len())
                };
                render_option(&value, &display)
            })
            .collect();
        let guide_opts: String = RESEARCH_GUIDES
            .iter()
            .map(|g| render_option(&format!("guide:{}", g.slug), g.title))
            .collect();
        let mission_opts: String = MISSIONS
            .iter()
            .map(|m| render_option(&format!("mission:{}", m.id), &mission_short_label(m)))
            .collect();
        let track_opts: String = TRACKS
            .iter()
            .map(|tr| render_option(&format!("track:{}", tr.slug), tr.title))
            .collect();

        format!(
            "<optgroup label=\"Research Workbenches\">{workbench_opts}</optgroup>\
<optgroup label=\"Topics\">{topic_opts}</optgroup>\
<optgroup label=\"Factoring Methods\">{method_opts}</optgroup>\
<optgroup label=\"Benchmark Records\">{record_opts}</optgroup>\
<optgroup label=\"Research Guides\">{guide_opts}</optgroup>\
<optgroup label=\"Research Missions\">{mission_opts}</optgroup>\
<optgroup label=\"Learning Tracks\">{track_opts}</optgroup>"
        )
    }

    fn find_best_graph_path(
        &self,
        start: &ResolvedGraphNode,
        target: &ResolvedGraphNode,
        active_level: &str,
    ) -> Result<Option<GraphPathSolution>, MathError> {
        let start_id = start.id();
        let target_id = target.id();
        if start_id == target_id {
            return Ok(Some(GraphPathSolution {
                total_score: 0,
                hops: Vec::new(),
            }));
        }

        const MAX_HOPS: usize = 6;
        let mut visited: std::collections::HashSet<String> =
            std::collections::HashSet::from([start_id.clone()]);
        let mut layer: std::collections::HashMap<String, (usize, Vec<GraphPathHop>)> =
            std::collections::HashMap::from([(start_id, (0usize, Vec::new()))]);
        let mut conn_cache: std::collections::HashMap<String, Vec<GraphConnection>> =
            std::collections::HashMap::new();

        for _depth in 0..MAX_HOPS {
            let mut next_layer: std::collections::HashMap<String, (usize, Vec<GraphPathHop>)> =
                std::collections::HashMap::new();

            let mut ordered_frontier: Vec<(String, usize, Vec<GraphPathHop>)> = layer
                .into_iter()
                .map(|(id, (score, hops))| (id, score, hops))
                .collect();
            ordered_frontier.sort_by(|a, b| {
                std::cmp::Reverse(a.1)
                    .cmp(&std::cmp::Reverse(b.1))
                    .then_with(|| a.0.cmp(&b.0))
            });

            for (curr_id, curr_score, curr_hops) in ordered_frontier {
                let neighbors = if let Some(cached) = conn_cache.get(&curr_id) {
                    cached.clone()
                } else {
                    let resolved = self.resolve_graph_node(Some(&curr_id))?;
                    let conns = self.graph_connections_for_node(&resolved, active_level)?;
                    conn_cache.insert(curr_id.clone(), conns.clone());
                    conns
                };

                for conn in neighbors {
                    let Some(next_id) = conn.target_node_id.clone() else {
                        continue;
                    };
                    if visited.contains(&next_id) {
                        continue;
                    }
                    let cand_score = curr_score.saturating_add(conn.score);
                    let mut cand_hops = curr_hops.clone();
                    cand_hops.push(GraphPathHop {
                        to_id: next_id.clone(),
                        to_kind: conn.kind,
                        to_label: conn.label.clone(),
                        to_href: conn.href.clone(),
                        score: conn.score,
                        reason: conn.reason.clone(),
                    });

                    let replace = match next_layer.get(&next_id) {
                        None => true,
                        Some((best_score, best_hops)) => {
                            cand_score > *best_score
                                || (cand_score == *best_score
                                    && hop_tie_key(&cand_hops) < hop_tie_key(best_hops))
                        }
                    };
                    if replace {
                        next_layer.insert(next_id, (cand_score, cand_hops));
                    }
                }
            }

            if next_layer.is_empty() {
                break;
            }
            if let Some((total_score, hops)) = next_layer.remove(&target_id) {
                return Ok(Some(GraphPathSolution { total_score, hops }));
            }
            for id in next_layer.keys() {
                visited.insert(id.clone());
            }
            layer = next_layer;
        }

        Ok(None)
    }

    pub fn graph_json(
        &self,
        node: Option<&str>,
        from: Option<&str>,
        to: Option<&str>,
        category: Option<&str>,
        level: Option<&str>,
        limit: Option<usize>,
    ) -> Result<GraphApiResponse, MathError> {
        let active_level = normalize_track_level(level.unwrap_or("intermediate")).to_string();
        let category_filter = normalize_graph_category_filter(category)?;
        let edge_limit = limit.map(|l| l.clamp(1, 500));

        let all_ids = self.collect_all_catalog_node_ids();
        let mut category_counts: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for id in &all_ids {
            *category_counts
                .entry(graph_category_from_id(id).to_string())
                .or_insert(0) += 1;
        }
        let total_catalog_nodes = all_ids.len();

        let from_trimmed = from.map(str::trim).filter(|s| !s.is_empty());
        let to_trimmed = to.map(str::trim).filter(|s| !s.is_empty());
        let node_trimmed = node.map(str::trim).filter(|s| !s.is_empty());

        if from_trimmed.is_some() || to_trimmed.is_some() {
            let (Some(raw_from), Some(raw_to)) = (from_trimmed, to_trimmed) else {
                return Err(MathError(
                    StatusCode::BAD_REQUEST,
                    "Both from and to parameters are required for graph path queries",
                ));
            };
            let start_node = self.resolve_graph_node(Some(raw_from))?;
            let target_node = self.resolve_graph_node(Some(raw_to))?;
            let start_id = start_node.id();
            let target_id = target_node.id();
            let solution = self.find_best_graph_path(&start_node, &target_node, &active_level)?;

            let mut nodes = vec![self.build_graph_json_node(&start_node, &active_level)];
            let mut seen_nodes: std::collections::HashSet<String> =
                std::collections::HashSet::from([start_id.clone()]);
            let mut edges = Vec::new();
            let mut path_hops = Vec::new();

            let (found, total_score) = match solution {
                Some(sol) => {
                    let mut prev_id = start_id.clone();
                    for hop in &sol.hops {
                        let hop_href =
                            format!("/factordb/{}", graph_page_href(&hop.to_href, &active_level));
                        if seen_nodes.insert(hop.to_id.clone()) {
                            if let Ok(resolved) = self.resolve_graph_node(Some(&hop.to_id)) {
                                nodes.push(self.build_graph_json_node(&resolved, &active_level));
                            }
                        }
                        edges.push(GraphJsonEdge {
                            from: prev_id.clone(),
                            to: Some(hop.to_id.clone()),
                            to_kind: hop.to_kind.to_string(),
                            label: hop.to_label.clone(),
                            href: hop_href.clone(),
                            score: hop.score,
                            reason: hop.reason.clone(),
                        });
                        path_hops.push(GraphJsonPathHop {
                            from: prev_id,
                            to: hop.to_id.clone(),
                            to_kind: hop.to_kind.to_string(),
                            to_label: hop.to_label.clone(),
                            to_href: hop_href,
                            score: hop.score,
                            reason: hop.reason.clone(),
                        });
                        prev_id = hop.to_id.clone();
                    }
                    (true, sol.total_score)
                }
                None => (false, 0),
            };

            if seen_nodes.insert(target_id.clone()) {
                nodes.push(self.build_graph_json_node(&target_node, &active_level));
            }
            if let Some(cat) = &category_filter {
                nodes.retain(|n| n.category == *cat);
                edges.retain(|e| {
                    e.to.as_deref().map(graph_category_from_id).unwrap_or("") == cat.as_str()
                });
            }
            if let Some(lim) = edge_limit {
                edges.truncate(lim);
            }

            let summary = GraphJsonSummary {
                total_catalog_nodes,
                returned_nodes: nodes.len(),
                returned_edges: edges.len(),
                category_counts,
            };
            return Ok(GraphApiResponse {
                mode: "path".to_string(),
                level: active_level,
                category_filter,
                summary,
                active_node: None,
                nodes,
                edges,
                trails: Vec::new(),
                path: Some(GraphJsonPath {
                    from: start_id,
                    to: target_id,
                    found,
                    hop_count: path_hops.len(),
                    total_score,
                    hops: path_hops,
                }),
            });
        }

        if let Some(raw_node) = node_trimmed {
            let resolved = self.resolve_graph_node(Some(raw_node))?;
            let active_id = resolved.id();
            let active_json = self.build_graph_json_node(&resolved, &active_level);
            let connections = self.graph_connections_for_node(&resolved, &active_level)?;
            let trails =
                self.build_graph_research_trails(&resolved, &connections, &active_level)?;

            let mut edges: Vec<GraphJsonEdge> = connections
                .iter()
                .filter(|conn| {
                    category_filter.as_ref().is_none_or(|cat| {
                        conn.target_node_id
                            .as_deref()
                            .is_some_and(|tid| graph_category_from_id(tid) == cat.as_str())
                            || conn.kind.eq_ignore_ascii_case(cat)
                    })
                })
                .map(|conn| GraphJsonEdge {
                    from: active_id.clone(),
                    to: conn.target_node_id.clone(),
                    to_kind: conn.kind.to_string(),
                    label: conn.label.clone(),
                    href: format!("/factordb/{}", conn.href),
                    score: conn.score,
                    reason: conn.reason.clone(),
                })
                .collect();

            edges.sort_by(|a, b| {
                std::cmp::Reverse(a.score)
                    .cmp(&std::cmp::Reverse(b.score))
                    .then_with(|| a.label.cmp(&b.label))
                    .then_with(|| a.href.cmp(&b.href))
            });
            if let Some(lim) = edge_limit {
                edges.truncate(lim);
            }

            let mut nodes = vec![active_json.clone()];
            let mut seen_nodes: std::collections::HashSet<String> =
                std::collections::HashSet::from([active_id]);
            for edge in &edges {
                if let Some(to_id) = &edge.to {
                    if seen_nodes.insert(to_id.clone()) {
                        if let Ok(target) = self.resolve_graph_node(Some(to_id)) {
                            nodes.push(self.build_graph_json_node(&target, &active_level));
                        }
                    }
                }
            }

            let json_trails = trails
                .into_iter()
                .map(|trail| GraphJsonTrail {
                    title: trail.title,
                    summary: trail.summary,
                    steps: trail
                        .steps
                        .into_iter()
                        .map(|s| GraphJsonTrailStep {
                            node_id: s.node_id,
                            kind: s.kind.to_string(),
                            label: s.label,
                            href: format!("/factordb/{}", s.href),
                            note: s.note,
                        })
                        .collect(),
                    cta_href: format!("/factordb/{}", trail.cta_href),
                    cta_label: trail.cta_label,
                })
                .collect();

            let summary = GraphJsonSummary {
                total_catalog_nodes,
                returned_nodes: nodes.len(),
                returned_edges: edges.len(),
                category_counts,
            };
            return Ok(GraphApiResponse {
                mode: "node".to_string(),
                level: active_level,
                category_filter,
                summary,
                active_node: Some(active_json),
                nodes,
                edges,
                trails: json_trails,
                path: None,
            });
        }

        // Catalog mode: deterministic ordered nodes & edges, optionally filtered by category
        let mut nodes = Vec::new();
        let mut edges = Vec::new();

        for id in &all_ids {
            if category_filter
                .as_ref()
                .is_some_and(|cat| graph_category_from_id(id) != cat.as_str())
            {
                continue;
            }
            let resolved = self.resolve_graph_node(Some(id))?;
            nodes.push(self.build_graph_json_node(&resolved, &active_level));
            for conn in self.graph_connections_for_node(&resolved, &active_level)? {
                let Some(to_id) = conn.target_node_id else {
                    continue;
                };
                edges.push(GraphJsonEdge {
                    from: id.clone(),
                    to: Some(to_id),
                    to_kind: conn.kind.to_string(),
                    label: conn.label,
                    href: format!("/factordb/{}", conn.href),
                    score: conn.score,
                    reason: conn.reason,
                });
            }
        }

        nodes.sort_by(|a, b| {
            graph_category_rank(&a.category)
                .cmp(&graph_category_rank(&b.category))
                .then_with(|| a.id.cmp(&b.id))
        });
        edges.sort_by(|a, b| {
            a.from
                .cmp(&b.from)
                .then_with(|| std::cmp::Reverse(a.score).cmp(&std::cmp::Reverse(b.score)))
                .then_with(|| a.to.cmp(&b.to))
                .then_with(|| a.href.cmp(&b.href))
        });
        if let Some(lim) = edge_limit {
            edges.truncate(lim);
        }

        let summary = GraphJsonSummary {
            total_catalog_nodes,
            returned_nodes: nodes.len(),
            returned_edges: edges.len(),
            category_counts,
        };
        Ok(GraphApiResponse {
            mode: "catalog".to_string(),
            level: active_level,
            category_filter,
            summary,
            active_node: None,
            nodes,
            edges,
            trails: Vec::new(),
            path: None,
        })
    }

    fn collect_all_catalog_node_ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut push_id = |id: String| {
            if seen.insert(id.clone()) {
                ids.push(id);
            }
        };
        for w in WORKSPACES {
            push_id(format!("workbench:{}", w.slug));
        }
        for t in TOPIC_DEFS {
            push_id(format!("topic:{}", t.slug));
        }
        for m in self.collect_known_methods() {
            push_id(format!("method:{m}"));
        }
        for (_, n, _) in self.collect_graph_records() {
            push_id(format!("record:{n}"));
        }
        for g in RESEARCH_GUIDES {
            push_id(format!("guide:{}", g.slug));
        }
        for m in MISSIONS {
            push_id(format!("mission:{}", m.id));
        }
        for tr in TRACKS {
            push_id(format!("track:{}", tr.slug));
        }
        ids
    }

    fn build_graph_json_node(&self, node: &ResolvedGraphNode, active_level: &str) -> GraphJsonNode {
        let id = node.id();
        let meta = node.meta(self);
        let category = graph_category_from_id(&id).to_string();
        let page_rel = graph_page_href(&meta.page_href, active_level);
        GraphJsonNode {
            id: id.clone(),
            category,
            kind: node.kind_label().to_string(),
            title: meta.title,
            summary: meta.summary,
            page_path: format!("/factordb/{page_rel}"),
            graph_path: format!("/factordb/graph?node={id}&level={active_level}"),
            facts: meta.facts,
        }
    }

    fn collect_known_methods(&self) -> Vec<String> {
        let mut set: std::collections::BTreeSet<String> = [
            "trial",
            "pollard_rho",
            "pm1",
            "ecm",
            "qs",
            "mpqs",
            "gnfs",
            "snfs",
            "cfrac",
            "dixon",
            "squfof",
            "fermat",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        for t in TOPIC_DEFS {
            for m in t.methods {
                set.insert((*m).to_string());
            }
        }
        if let Ok(guard) = self.records.read() {
            for rec in guard.values() {
                for ev in &rec.events {
                    if let RecordEvent::FactorDiscovered { method, .. } = ev {
                        if !method.trim().is_empty() {
                            set.insert(method.trim().to_ascii_lowercase());
                        }
                    }
                }
                for h in &rec.history {
                    if !h.method.trim().is_empty() {
                        set.insert(h.method.trim().to_ascii_lowercase());
                    }
                }
            }
        }
        set.into_iter().collect()
    }

    fn collect_graph_records(&self) -> Vec<(String, String, String)> {
        let mut out: Vec<(String, String, String)> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut push_rec = |label: &str, n: &str, detail: &str| {
            if seen.insert(n.to_string()) {
                out.push((label.to_string(), n.to_string(), detail.to_string()));
            }
        };
        for col in COLLECTIONS {
            for (lbl, n, detail) in col.entries {
                push_rec(lbl, n, detail);
            }
        }
        for g in RESEARCH_GUIDES {
            for (lbl, n, detail) in g.records {
                push_rec(lbl, n, detail);
            }
        }
        for m in MISSIONS {
            for (lbl, n) in m.records {
                push_rec(lbl, n, m.context);
            }
        }
        for t in TOPIC_DEFS {
            for (lbl, n) in t.records {
                push_rec(lbl, n, t.summary);
            }
        }
        out
    }

    fn resolve_graph_node(&self, raw_node: Option<&str>) -> Result<ResolvedGraphNode, MathError> {
        let raw = raw_node.unwrap_or("").trim();
        if raw.is_empty() {
            let default_wb = WORKSPACES
                .iter()
                .find(|w| w.slug == "rsa")
                .unwrap_or(&WORKSPACES[0]);
            return Ok(ResolvedGraphNode::Workbench(default_wb));
        }

        let catalog_records = self.collect_graph_records();
        let known_methods = self.collect_known_methods();

        if let Some((prefix, rest)) = raw.split_once(':') {
            let prefix_l = prefix.trim().to_ascii_lowercase();
            let val = rest.trim();
            if val.is_empty() {
                return Err(MathError(StatusCode::NOT_FOUND, "Unknown graph node"));
            }
            return match prefix_l.as_str() {
                "workbench" | "workspace" => WORKSPACES
                    .iter()
                    .find(|w| w.slug.eq_ignore_ascii_case(val))
                    .map(ResolvedGraphNode::Workbench)
                    .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown graph node")),
                "topic" => TOPIC_DEFS
                    .iter()
                    .find(|t| t.slug.eq_ignore_ascii_case(val))
                    .map(ResolvedGraphNode::Topic)
                    .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown graph node")),
                "method" => known_methods
                    .into_iter()
                    .find(|m| m.eq_ignore_ascii_case(val))
                    .map(ResolvedGraphNode::Method)
                    .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown graph node")),
                "record" => self.resolve_graph_record(val, &catalog_records),
                "guide" => RESEARCH_GUIDES
                    .iter()
                    .find(|g| g.slug.eq_ignore_ascii_case(val))
                    .map(ResolvedGraphNode::Guide)
                    .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown graph node")),
                "mission" => MISSIONS
                    .iter()
                    .enumerate()
                    .find(|(_, m)| m.id.eq_ignore_ascii_case(val))
                    .map(|(index, mission)| ResolvedGraphNode::Mission { index, mission })
                    .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown graph node")),
                "track" => TRACKS
                    .iter()
                    .find(|tr| tr.slug.eq_ignore_ascii_case(val))
                    .map(ResolvedGraphNode::Track)
                    .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown graph node")),
                _ => Err(MathError(StatusCode::NOT_FOUND, "Unknown graph node")),
            };
        }

        if let Some(wb) = WORKSPACES.iter().find(|w| w.slug.eq_ignore_ascii_case(raw)) {
            return Ok(ResolvedGraphNode::Workbench(wb));
        }
        if let Some(tr) = TRACKS.iter().find(|tr| tr.slug.eq_ignore_ascii_case(raw)) {
            return Ok(ResolvedGraphNode::Track(tr));
        }
        if let Some((index, mission)) = MISSIONS
            .iter()
            .enumerate()
            .find(|(_, m)| m.id.eq_ignore_ascii_case(raw))
        {
            return Ok(ResolvedGraphNode::Mission { index, mission });
        }
        if let Ok(rec) = self.resolve_graph_record(raw, &catalog_records) {
            return Ok(rec);
        }
        if let Some(t) = TOPIC_DEFS.iter().find(|t| t.slug.eq_ignore_ascii_case(raw)) {
            return Ok(ResolvedGraphNode::Topic(t));
        }
        if let Some(g) = RESEARCH_GUIDES
            .iter()
            .find(|g| g.slug.eq_ignore_ascii_case(raw))
        {
            return Ok(ResolvedGraphNode::Guide(g));
        }
        if let Some(m) = known_methods
            .into_iter()
            .find(|m| m.eq_ignore_ascii_case(raw))
        {
            return Ok(ResolvedGraphNode::Method(m));
        }

        Err(MathError(StatusCode::NOT_FOUND, "Unknown graph node"))
    }

    fn resolve_graph_record(
        &self,
        raw: &str,
        catalog_records: &[(String, String, String)],
    ) -> Result<ResolvedGraphNode, MathError> {
        let needle = raw.trim();
        if let Some((lbl, n, detail)) = catalog_records
            .iter()
            .find(|(lbl, n, _)| lbl.eq_ignore_ascii_case(needle) || n == needle)
        {
            let lookup = self.lookup(n)?;
            return Ok(ResolvedGraphNode::Record {
                label: lbl.clone(),
                lookup: Box::new(lookup),
                detail: detail.clone(),
            });
        }
        if !needle.is_empty() && needle.bytes().all(|b| b.is_ascii_digit()) {
            let lookup = self
                .lookup(needle)
                .map_err(|_| MathError(StatusCode::NOT_FOUND, "Unknown graph node"))?;
            let mut label = lookup.record.n.clone();
            let mut detail = format!(
                "{}-digit {} record in FactorDB",
                lookup.record.digits,
                status_label(lookup.record.status)
            );
            if let Some((lbl, _, d)) = catalog_records
                .iter()
                .find(|(_, n, _)| n == &lookup.record.n)
            {
                label = lbl.clone();
                detail = d.clone();
            }
            return Ok(ResolvedGraphNode::Record {
                label,
                lookup: Box::new(lookup),
                detail,
            });
        }
        Err(MathError(StatusCode::NOT_FOUND, "Unknown graph node"))
    }

    fn graph_connections_for_node(
        &self,
        node: &ResolvedGraphNode,
        level: &str,
    ) -> Result<Vec<GraphConnection>, MathError> {
        let active_level = normalize_track_level(level);
        let self_id = node.id();
        let mut connections: Vec<GraphConnection> = Vec::new();
        let level_fit_reason = format!(
            "Level Fit ({}, +{})",
            track_level_label(active_level),
            WEIGHT_LEVEL_FIT
        );

        let push_from_rec = |out: &mut Vec<GraphConnection>, rec: GraphRec| {
            let href = graph_page_href(&rec.href, active_level);
            let target_node_id = graph_node_id_from_href(&href);
            if target_node_id.as_deref() == Some(self_id.as_str()) {
                return;
            }
            let kind = target_node_id
                .as_deref()
                .map(graph_kind_from_node_id)
                .unwrap_or_else(|| graph_kind_from_href(&href));
            push_graph_connection(
                out,
                GraphConnection {
                    score: rec.score,
                    label: rec.label,
                    kind,
                    target_node_id,
                    href,
                    reason: rec.reason,
                },
            );
        };

        match node {
            ResolvedGraphNode::Workbench(w) => {
                let records = workbench_records_for_level(w, active_level);
                let topics = workbench_topics_for_level(w, active_level);
                for rec in self.workbench_recommendations(w, active_level, &records, &topics)? {
                    push_from_rec(&mut connections, rec);
                }
                let network = build_workbench_network();
                if let Some(idx) = WORKSPACES.iter().position(|cand| cand.slug == w.slug) {
                    for rel in &network[idx] {
                        push_from_rec(
                            &mut connections,
                            GraphRec {
                                score: rel.score,
                                label: format!("Workbench: {}", rel.workspace.title),
                                href: format!(
                                    "workbench/{}?level={active_level}",
                                    rel.workspace.slug
                                ),
                                reason: rel.reason.clone(),
                            },
                        );
                    }
                }
                for tr in TRACKS.iter().filter(|tr| tr.workspaces.contains(&w.slug)) {
                    let bonus = if tr.default_level == active_level {
                        WEIGHT_LEVEL_FIT
                    } else {
                        0
                    };
                    let mut reason = format!(
                        "Shared Research Workbench (+{})",
                        WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_TOPIC
                    );
                    if bonus > 0 {
                        reason.push_str(&format!(" • {level_fit_reason}"));
                    }
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score: WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_TOPIC + bonus,
                            label: tr.title.to_string(),
                            href: format!("tracks/{}?level={active_level}", tr.slug),
                            reason,
                        },
                    );
                }
                for label in w.records {
                    if let Some((_, n, _)) = workspace_record_by_label(label) {
                        push_from_rec(
                            &mut connections,
                            GraphRec {
                                score: WEIGHT_SHARED_RECORD + WEIGHT_SHARED_COLLECTION,
                                label: (*label).to_string(),
                                href: n.to_string(),
                                reason: format!(
                                    "Workbench Benchmark Record (+{})",
                                    WEIGHT_SHARED_RECORD + WEIGHT_SHARED_COLLECTION
                                ),
                            },
                        );
                    }
                }
                for tslug in w.topics {
                    if let Some(t) = TOPIC_DEFS.iter().find(|cand| cand.slug == *tslug) {
                        push_from_rec(
                            &mut connections,
                            GraphRec {
                                score: WEIGHT_SHARED_TOPIC + WEIGHT_SHARED_COLLECTION,
                                label: topic_pill_label(t.slug, t.title),
                                href: format!("topics/{}", t.slug),
                                reason: format!(
                                    "Workbench Core Topic (+{})",
                                    WEIGHT_SHARED_TOPIC + WEIGHT_SHARED_COLLECTION
                                ),
                            },
                        );
                    }
                }
            }
            ResolvedGraphNode::Topic(t) => {
                for rec in recommend_for_topic_at_level(t, active_level) {
                    push_from_rec(&mut connections, rec);
                }
                for m in t.methods {
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score: WEIGHT_SHARED_METHOD + WEIGHT_SHARED_TOPIC,
                            label: format!("Method: {m}"),
                            href: format!("method/{m}"),
                            reason: format!(
                                "Topic Method Link (+{}) • Shared Topic (+{})",
                                WEIGHT_SHARED_METHOD, WEIGHT_SHARED_TOPIC
                            ),
                        },
                    );
                }
                for (lbl, n) in t.records {
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score: WEIGHT_SHARED_TOPIC + WEIGHT_SHARED_RECORD,
                            label: (*lbl).to_string(),
                            href: (*n).to_string(),
                            reason: format!(
                                "Topic Benchmark Record (+{})",
                                WEIGHT_SHARED_TOPIC + WEIGHT_SHARED_RECORD
                            ),
                        },
                    );
                }
                for w in WORKSPACES.iter().filter(|w| w.topics.contains(&t.slug)) {
                    let mut score = WEIGHT_SHARED_TOPIC + WEIGHT_SHARED_COLLECTION;
                    let mut reason = format!(
                        "Shared Topic (+{WEIGHT_SHARED_TOPIC}) • Workbench Dossier (+{WEIGHT_SHARED_COLLECTION})"
                    );
                    if active_level == "advanced" {
                        score += WEIGHT_LEVEL_FIT;
                        reason.push_str(&format!(" • {level_fit_reason}"));
                    }
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score,
                            label: format!("Workbench: {}", w.title),
                            href: format!("workbench/{}?level={active_level}", w.slug),
                            reason,
                        },
                    );
                }
                for tr in TRACKS.iter().filter(|tr| tr.topics.contains(&t.slug)) {
                    let bonus = if tr.default_level == active_level {
                        WEIGHT_LEVEL_FIT
                    } else {
                        0
                    };
                    let mut reason = format!("Shared Topic (+{WEIGHT_SHARED_TOPIC})");
                    if bonus > 0 {
                        reason.push_str(&format!(" • {level_fit_reason}"));
                    }
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score: WEIGHT_SHARED_TOPIC + WEIGHT_SAME_PATH + bonus,
                            label: tr.title.to_string(),
                            href: format!("tracks/{}?level={active_level}", tr.slug),
                            reason,
                        },
                    );
                }
            }
            ResolvedGraphNode::Method(m) => {
                let mut base_recs: Vec<GraphRec> = Vec::new();
                for t in TOPIC_DEFS
                    .iter()
                    .filter(|t| t.methods.iter().any(|tm| tm.eq_ignore_ascii_case(m)))
                {
                    push_unique_rec(
                        &mut base_recs,
                        GraphRec {
                            score: WEIGHT_SHARED_METHOD + WEIGHT_SHARED_TOPIC + WEIGHT_CENTRALITY,
                            label: topic_pill_label(t.slug, t.title),
                            href: format!("topics/{}", t.slug),
                            reason: format!(
                                "Shared Method (+{WEIGHT_SHARED_METHOD}) • Shared Topic (+{WEIGHT_SHARED_TOPIC})"
                            ),
                        },
                    );
                    for mut rec in recommend_for_topic_at_level(t, active_level) {
                        if strip_level_fit_contribution(&mut rec, active_level) {
                            continue;
                        }
                        rec.score = rec.score.saturating_add(WEIGHT_SHARED_METHOD);
                        if !rec.reason.contains("Shared Method") {
                            rec.reason =
                                format!("{} • Shared Method (+{WEIGHT_SHARED_METHOD})", rec.reason);
                        }
                        push_unique_rec(&mut base_recs, rec);
                    }
                    for w in WORKSPACES.iter().filter(|w| w.topics.contains(&t.slug)) {
                        push_unique_rec(
                            &mut base_recs,
                            GraphRec {
                                score: WEIGHT_SHARED_METHOD + WEIGHT_SHARED_TOPIC + WEIGHT_SHARED_GUIDE,
                                label: format!("Workbench: {}", w.title),
                                href: format!("workbench/{}?level={active_level}", w.slug),
                                reason: format!(
                                    "Shared Method (+{WEIGHT_SHARED_METHOD}) • Shared Topic (+{WEIGHT_SHARED_TOPIC})"
                                ),
                            },
                        );
                    }
                }
                if let Ok(guard) = self.records.read() {
                    let mut matched_ns: Vec<String> = guard
                        .values()
                        .filter(|rec| {
                            rec.events.iter().any(|e| match e {
                                RecordEvent::FactorDiscovered { method, .. } => {
                                    method.eq_ignore_ascii_case(m)
                                }
                                _ => false,
                            }) || rec.history.iter().any(|h| h.method.eq_ignore_ascii_case(m))
                        })
                        .map(|rec| rec.n.clone())
                        .collect();
                    matched_ns.sort();
                    for n in matched_ns.into_iter().take(4) {
                        let display = WORKSPACES
                            .iter()
                            .flat_map(|w| w.records.iter())
                            .find(|lbl| {
                                workspace_record_by_label(lbl).is_some_and(|(_, wn, _)| wn == n)
                            })
                            .map(|lbl| (*lbl).to_string())
                            .unwrap_or_else(|| format!("Record {n}"));
                        push_unique_rec(
                            &mut base_recs,
                            GraphRec {
                                score: WEIGHT_SHARED_METHOD + WEIGHT_SHARED_RECORD,
                                label: display,
                                href: n,
                                reason: format!(
                                    "Discovered with {m} (+{WEIGHT_SHARED_METHOD}) • Stored Record (+{WEIGHT_SHARED_RECORD})"
                                ),
                            },
                        );
                    }
                }
                apply_level_fit(&mut base_recs, active_level, "");
                for rec in base_recs {
                    push_from_rec(&mut connections, rec);
                }
            }
            ResolvedGraphNode::Record { lookup, .. } => {
                for rec in recommend_for_record_at_level(lookup, active_level) {
                    push_from_rec(&mut connections, rec);
                }
                let rec_n = lookup.record.n.as_str();
                for w in WORKSPACES.iter().filter(|w| {
                    w.records.iter().any(|lbl| {
                        workspace_record_by_label(lbl).is_some_and(|(_, wn, _)| wn == rec_n)
                    }) || w
                        .collections
                        .iter()
                        .any(|c| lookup.collections.iter().any(|lc| lc == c))
                }) {
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score: WEIGHT_SHARED_RECORD + WEIGHT_SHARED_COLLECTION,
                            label: format!("Workbench: {}", w.title),
                            href: format!("workbench/{}?level={active_level}", w.slug),
                            reason: format!(
                                "Shared Record/Collection (+{})",
                                WEIGHT_SHARED_RECORD + WEIGHT_SHARED_COLLECTION
                            ),
                        },
                    );
                }
                let mut seen_methods: std::collections::BTreeSet<String> =
                    std::collections::BTreeSet::new();
                for ev in &lookup.record.events {
                    if let RecordEvent::FactorDiscovered { method, .. } = ev {
                        seen_methods.insert(method.to_ascii_lowercase());
                    }
                }
                for h in &lookup.record.history {
                    seen_methods.insert(h.method.to_ascii_lowercase());
                }
                for m in seen_methods {
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score: WEIGHT_SHARED_METHOD + WEIGHT_CENTRALITY,
                            label: format!("Method: {m}"),
                            href: format!("method/{m}"),
                            reason: format!(
                                "Record Discovery Method (+{WEIGHT_SHARED_METHOD}) • Graph Centrality (+{WEIGHT_CENTRALITY})"
                            ),
                        },
                    );
                }
            }
            ResolvedGraphNode::Guide(g) => {
                let mut base_recs: Vec<GraphRec> = Vec::new();
                for (lbl, href) in g.concepts {
                    base_recs.push(GraphRec {
                        score: WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_TOPIC,
                        label: (*lbl).to_string(),
                        href: (*href).to_string(),
                        reason: format!(
                            "Guide Core Concept (+{})",
                            WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_TOPIC
                        ),
                    });
                }
                for (lbl, n, _) in g.records {
                    if let Ok(lookup) = self.lookup(n) {
                        base_recs.push(GraphRec {
                            score: WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_RECORD,
                            label: (*lbl).to_string(),
                            href: (*n).to_string(),
                            reason: format!(
                                "Guide Benchmark Record (+{})",
                                WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_RECORD
                            ),
                        });
                        for mut rec in recommend_for_record_at_level(&lookup, active_level) {
                            if strip_level_fit_contribution(&mut rec, active_level) {
                                continue;
                            }
                            push_unique_rec(&mut base_recs, rec);
                        }
                    }
                }
                for w in workbenches_for_guide(g.slug) {
                    push_unique_rec(
                        &mut base_recs,
                        GraphRec {
                            score: WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_COLLECTION,
                            label: format!("Workbench: {}", w.title),
                            href: format!("workbench/{}?level={active_level}", w.slug),
                            reason: format!(
                                "Shared Research Guide (+{WEIGHT_SHARED_GUIDE}) • Workbench (+{WEIGHT_SHARED_COLLECTION})"
                            ),
                        },
                    );
                }
                apply_level_fit(&mut base_recs, active_level, "");
                for rec in base_recs {
                    push_from_rec(&mut connections, rec);
                }
            }
            ResolvedGraphNode::Mission { index, mission } => {
                for rec in recommend_for_mission_at_level(mission, *index, active_level) {
                    push_from_rec(&mut connections, rec);
                }
                for (lbl, n) in mission.records {
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score: WEIGHT_SHARED_MISSION + WEIGHT_SHARED_RECORD,
                            label: (*lbl).to_string(),
                            href: (*n).to_string(),
                            reason: format!(
                                "Mission Target Record (+{})",
                                WEIGHT_SHARED_MISSION + WEIGHT_SHARED_RECORD
                            ),
                        },
                    );
                }
                for w in WORKSPACES
                    .iter()
                    .filter(|w| w.missions.contains(&mission.id))
                {
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score: WEIGHT_SHARED_MISSION + WEIGHT_SHARED_TOPIC,
                            label: format!("Workbench: {}", w.title),
                            href: format!("workbench/{}?level={active_level}", w.slug),
                            reason: format!(
                                "Shared Mission (+{WEIGHT_SHARED_MISSION}) • Workbench (+{WEIGHT_SHARED_TOPIC})"
                            ),
                        },
                    );
                }
                for tr in TRACKS.iter().filter(|tr| tr.missions.contains(&mission.id)) {
                    let bonus = if tr.default_level == active_level {
                        WEIGHT_LEVEL_FIT
                    } else {
                        0
                    };
                    push_from_rec(
                        &mut connections,
                        GraphRec {
                            score: WEIGHT_SHARED_MISSION + WEIGHT_SAME_PATH + bonus,
                            label: tr.title.to_string(),
                            href: format!("tracks/{}?level={active_level}", tr.slug),
                            reason: if bonus > 0 {
                                format!(
                                    "Shared Mission (+{WEIGHT_SHARED_MISSION}) • {level_fit_reason}"
                                )
                            } else {
                                format!("Shared Mission (+{WEIGHT_SHARED_MISSION})")
                            },
                        },
                    );
                }
            }
            ResolvedGraphNode::Track(tr) => {
                for rec in self.track_recommendations(tr, active_level)? {
                    push_from_rec(&mut connections, rec);
                }
                for prereq in tr.prereq_tracks {
                    if let Some(p_track) = TRACKS.iter().find(|cand| cand.slug == *prereq) {
                        push_from_rec(
                            &mut connections,
                            GraphRec {
                                score: WEIGHT_SHARED_TOPIC + WEIGHT_SAME_PATH,
                                label: format!("Prerequisite: {}", p_track.title),
                                href: format!("tracks/{}?level={active_level}", p_track.slug),
                                reason: "Track Prerequisite (+7)".to_string(),
                            },
                        );
                    }
                }
                if let Some(next_slug) = tr.next_track {
                    if let Some(n_track) = TRACKS.iter().find(|cand| cand.slug == next_slug) {
                        push_from_rec(
                            &mut connections,
                            GraphRec {
                                score: WEIGHT_SHARED_TOPIC + WEIGHT_SAME_PATH,
                                label: format!("Next Track: {}", n_track.title),
                                href: format!("tracks/{}?level={active_level}", n_track.slug),
                                reason: "Track Progression (+7)".to_string(),
                            },
                        );
                    }
                }
                for wslug in tr.workspaces {
                    if let Some(w) = WORKSPACES.iter().find(|cand| cand.slug == *wslug) {
                        push_from_rec(
                            &mut connections,
                            GraphRec {
                                score: WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_TOPIC,
                                label: format!("Workbench: {}", w.title),
                                href: format!("workbench/{}?level={active_level}", w.slug),
                                reason: format!(
                                    "Track Workbench (+{})",
                                    WEIGHT_SHARED_GUIDE + WEIGHT_SHARED_TOPIC
                                ),
                            },
                        );
                    }
                }
                for tslug in tr.topics {
                    if let Some(t) = TOPIC_DEFS.iter().find(|cand| cand.slug == *tslug) {
                        push_from_rec(
                            &mut connections,
                            GraphRec {
                                score: WEIGHT_SHARED_TOPIC + WEIGHT_SAME_PATH,
                                label: topic_pill_label(t.slug, t.title),
                                href: format!("topics/{}", t.slug),
                                reason: format!(
                                    "Track Topic (+{})",
                                    WEIGHT_SHARED_TOPIC + WEIGHT_SAME_PATH
                                ),
                            },
                        );
                    }
                }
                for label in tr.records {
                    if let Some((_, n, _)) = workspace_record_by_label(label) {
                        push_from_rec(
                            &mut connections,
                            GraphRec {
                                score: WEIGHT_SHARED_RECORD + WEIGHT_SAME_PATH,
                                label: (*label).to_string(),
                                href: n.to_string(),
                                reason: format!(
                                    "Track Benchmark Record (+{})",
                                    WEIGHT_SHARED_RECORD + WEIGHT_SAME_PATH
                                ),
                            },
                        );
                    }
                }
            }
        }

        connections.sort_by(|a, b| {
            std::cmp::Reverse(a.score)
                .cmp(&std::cmp::Reverse(b.score))
                .then_with(|| a.label.cmp(&b.label))
                .then_with(|| a.href.cmp(&b.href))
        });
        Ok(connections)
    }

    fn build_graph_research_trails(
        &self,
        active_node: &ResolvedGraphNode,
        connections: &[GraphConnection],
        active_level: &str,
    ) -> Result<Vec<GraphResearchTrail>, MathError> {
        let active_meta = active_node.meta(self);
        let active_id = active_node.id();
        let active_level_label = track_level_label(active_level);

        // Trail 1: Multi-hop weighted graph walk prioritizing level-appropriate nodes
        let mut walk_steps = vec![GraphTrailStep {
            node_id: Some(active_id.clone()),
            kind: active_node.kind_label(),
            label: active_meta.title.clone(),
            href: graph_page_href(&active_meta.page_href, active_level),
            note: format!("Starting node ({active_level_label} focus)."),
        }];
        let mut visited: std::collections::HashSet<String> =
            std::collections::HashSet::from([active_id.clone()]);
        let mut frontier: Vec<GraphConnection> = connections.to_vec();

        for _hop in 0..4 {
            let pick = frontier
                .iter()
                .filter(|c| {
                    c.target_node_id
                        .as_ref()
                        .is_some_and(|id| !visited.contains(id))
                })
                .max_by_key(|c| {
                    let level_bias = match active_level {
                        "beginner" => match c.kind {
                            "Topic" | "Guide" | "Track" | "Record" => 4usize,
                            _ => 0,
                        },
                        "advanced" => match c.kind {
                            "Workbench" | "Mission" | "Method" => 4usize,
                            _ => 1,
                        },
                        _ => 2,
                    };
                    let fit_bonus = if c.reason.contains("Level Fit") { 3 } else { 0 };
                    (
                        c.score + level_bias + fit_bonus,
                        std::cmp::Reverse(c.label.clone()),
                        std::cmp::Reverse(c.href.clone()),
                    )
                })
                .cloned();

            let Some(chosen) = pick else {
                break;
            };
            let Some(next_id) = chosen.target_node_id.clone() else {
                break;
            };
            visited.insert(next_id.clone());
            walk_steps.push(GraphTrailStep {
                node_id: Some(next_id.clone()),
                kind: chosen.kind,
                label: chosen.label.clone(),
                href: chosen.href.clone(),
                note: format!("Score {} pts — {}", chosen.score, chosen.reason),
            });
            if let Ok(next_node) = self.resolve_graph_node(Some(&next_id)) {
                if let Ok(next_conns) = self.graph_connections_for_node(&next_node, active_level) {
                    frontier = next_conns;
                }
            }
        }

        // Trail 2: Curriculum & Guided Investigation Arc tailored by level
        let mut arc_steps: Vec<GraphTrailStep> = Vec::new();
        let mut push_first_kind = |wanted: &[&str], role_note: &str| {
            if let Some(c) = connections.iter().find(|c| {
                wanted.contains(&c.kind)
                    && !arc_steps.iter().any(|s| {
                        s.href == c.href
                            || (c.target_node_id.is_some() && s.node_id == c.target_node_id)
                    })
            }) {
                arc_steps.push(GraphTrailStep {
                    node_id: c.target_node_id.clone(),
                    kind: c.kind,
                    label: c.label.clone(),
                    href: c.href.clone(),
                    note: format!("{role_note} (Score {} pts)", c.score),
                });
            }
        };

        if active_level == "beginner" {
            push_first_kind(&["Topic", "Guide"], "Concept foundation");
            push_first_kind(&["Record"], "Concrete integer example");
            push_first_kind(&["Track"], "Structured beginner track");
        } else if active_level == "advanced" {
            push_first_kind(&["Workbench"], "Deep research dossier");
            push_first_kind(&["Mission", "Compare"], "Algorithmic investigation");
            push_first_kind(&["Method", "Record"], "Applied factoring benchmark");
        } else {
            push_first_kind(&["Topic", "Workbench"], "Core mathematical context");
            push_first_kind(&["Record", "Method"], "Hands-on benchmark & method");
            push_first_kind(&["Mission", "Guide", "Track"], "Guided follow-up study");
        }
        if arc_steps.is_empty() {
            arc_steps.push(GraphTrailStep {
                node_id: Some(active_id.clone()),
                kind: active_node.kind_label(),
                label: active_meta.title.clone(),
                href: graph_page_href(&active_meta.page_href, active_level),
                note: "Primary focus node".to_string(),
            });
        }
        let journey_interest = match active_id.as_str() {
            id if id.contains("rsa") || id.contains("gnfs") || id.contains("mission-1") => {
                "cryptography"
            }
            id if id.contains("mersenne")
                || id.contains("127")
                || id.contains("147573952589676412927") =>
            {
                "primes"
            }
            id if id.contains("fermat")
                || id.contains("cunningham")
                || id.contains("mission-3") =>
            {
                "number_theory"
            }
            _ => "factorization",
        };
        let journey_depth = match active_level {
            "beginner" => "quick",
            "advanced" => "deep",
            _ => "standard",
        };
        let journey_href = format!(
            "explore/journey?interest={journey_interest}&depth={journey_depth}&difficulty={active_level}"
        );
        arc_steps.push(GraphTrailStep {
            node_id: None,
            kind: "Journey",
            label: format!("Personalized {active_level_label} Journey"),
            href: journey_href.clone(),
            note: format!("Continue in a full {journey_depth} curated journey at {active_level_label} difficulty."),
        });

        Ok(vec![
            GraphResearchTrail {
                title: format!("Trail 1: Graph Walk from {} ({active_level_label})", active_meta.title),
                summary: "Multi-hop exploration following the highest-scoring adjacent nodes in the FactorDB graph.".to_string(),
                steps: walk_steps,
                cta_href: format!("map?level={active_level}"),
                cta_label: "View Full Knowledge Map".to_string(),
            },
            GraphResearchTrail {
                title: format!("Trail 2: {active_level_label} Curriculum & Investigation Route"),
                summary: "Bridges concepts, benchmark numbers, and guided journeys tailored to your selected difficulty.".to_string(),
                steps: arc_steps,
                cta_href: journey_href,
                cta_label: format!("Launch {active_level_label} Journey"),
            },
        ])
    }

    pub fn render_topic_html(&self, slug: &str) -> Result<String, MathError> {
        self.render_topic_html_at_level(slug, None)
    }

    pub fn render_topic_html_at_level(
        &self,
        slug: &str,
        level: Option<&str>,
    ) -> Result<String, MathError> {
        let active_level = normalize_track_level(level.unwrap_or("intermediate"));
        let topic = TOPIC_DEFS
            .iter()
            .find(|t| t.slug.eq_ignore_ascii_case(slug.trim()))
            .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown topic"))?;

        let mut col_links = String::new();
        for c_slug in topic.collections {
            if let Some(col) = COLLECTIONS.iter().find(|c| c.slug == *c_slug) {
                col_links.push_str(&format!(
                    "<a class=\"pill\" href=\"../collections/{}\">{}</a> ",
                    html_escape(col.slug),
                    html_escape(col.title)
                ));
            }
        }
        let mut method_links = String::new();
        for m in topic.methods {
            let m_esc = html_escape(m);
            method_links.push_str(&format!(
                "<a class=\"pill\" href=\"../method/{m_esc}\"><code>{m_esc}</code></a> "
            ));
        }

        let mut rec_rows = String::new();
        for (label, n_str) in topic.records {
            if let Ok(res) = self.lookup(n_str) {
                let st = status_label(res.record.status);
                let n_esc = html_escape(&res.record.n);
                rec_rows.push_str(&format!(
                    "<tr><td><strong>{}</strong></td><td><a href=\"../{n_esc}\">{}d</a></td><td><span class=\"badge badge-{st}\">{st}</span></td><td>{}</td></tr>",
                    html_escape(label),
                    res.record.digits,
                    if res.cached { "stored" } else { "unstored" }
                ));
            }
        }

        let mut method_stats_rows = String::new();
        let all_methods = self.methods();
        for m in topic.methods {
            if let Some(ms) = all_methods
                .iter()
                .find(|x| x.method.eq_ignore_ascii_case(m))
            {
                let m_esc = html_escape(&ms.method);
                method_stats_rows.push_str(&format!(
                    "<tr><td><a href=\"../method/{m_esc}\"><code>{m_esc}</code></a></td><td>{}</td><td>{}</td><td>{}d</td><td>{}d</td></tr>",
                    ms.factors_found,
                    ms.ff_completions,
                    ms.largest_factor_digits,
                    ms.largest_record_digits
                ));
            }
        }
        let method_stats_panel = if method_stats_rows.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"panel\"><h2>Method Leaderboard Statistics</h2><table><thead><tr><th>Method</th><th>Factors</th><th>FF Completions</th><th>Largest Factor</th><th>Largest Record</th></tr></thead><tbody>{method_stats_rows}</tbody></table></section>"
            )
        };

        let mut essay_links = Vec::new();
        for (_, n_str) in topic.records {
            if let Some((_, e_title, _)) = RECORD_ESSAYS.iter().find(|(n, _, _)| n == n_str) {
                essay_links.push(format!(
                    "<li><a href=\"../{}\">{}</a></li>",
                    html_escape(n_str),
                    html_escape(e_title)
                ));
            }
        }
        let essays_panel = if essay_links.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"panel\"><h2>Featured Essays</h2><ul>{}</ul></section>",
                essay_links.join("")
            )
        };

        let continue_pills: String = recommend_for_topic_at_level(topic, active_level)
            .into_iter()
            .map(|rec| {
                format!(
                    "<div style=\"padding:0.6rem 0.2rem;border-bottom:1px solid var(--border);\"><div style=\"display:flex;justify-content:space-between;align-items:center;gap:0.45rem;flex-wrap:wrap;\"><a href=\"{}\"><strong>{}</strong></a><span class=\"badge\">Score {}</span></div><p class=\"muted\" style=\"font-size:0.8rem;margin:0.2rem 0 0;\"><strong>Why?</strong> {}</p></div>",
                    html_escape(&rec.href),
                    html_escape(&rec.label),
                    rec.score,
                    html_escape(&rec.reason)
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let continue_exploring_panel = format!(
            "<section class=\"panel\"><h2>Continue Exploring</h2><p class=\"muted\" style=\"margin-top:0;\">Difficulty-aware graph recommendations. Matching destinations receive an explainable +3 Level Fit bonus:</p><div style=\"display:grid;grid-template-columns:repeat(auto-fit,minmax(230px,1fr));gap:0.6rem;\">{continue_pills}</div></section>"
        );
        let level_form = render_level_form(
            &format!("/factordb/topics/{}", topic.slug),
            active_level,
            "Recommendation difficulty",
        );
        let title = html_escape(topic.title);
        let summary = html_escape(topic.summary);
        let overview = html_escape(topic.overview);
        let history = html_escape(topic.history);
        let mechanics_panel = if topic.why_it_works.is_empty()
            && topic.when_succeeds.is_empty()
            && topic.when_fails.is_empty()
        {
            String::new()
        } else {
            let extra = if topic.complexity.is_empty() && topic.tradeoffs.is_empty() {
                String::new()
            } else {
                format!(
                    "<h3>Complexity Intuition</h3><p>{}</p><h3>Method Trade-offs</h3><p>{}</p>",
                    html_escape(topic.complexity),
                    html_escape(topic.tradeoffs)
                )
            };
            format!(
                "<section class=\"panel\"><h2>Algorithm Mechanics</h2><p><strong>Why It Works:</strong> {}</p><p><strong>When It Succeeds:</strong> {}</p><p><strong>When It Fails:</strong> {}</p>{extra}</section>",
                html_escape(topic.why_it_works),
                html_escape(topic.when_succeeds),
                html_escape(topic.when_fails)
            )
        };

        let deep_dive_panel = if topic.milestones.is_empty() && topic.further_reading.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"panel\"><h2>Milestones &amp; Evolution</h2><p>{}</p><h2>Further Reading</h2><p>{}</p></section>",
                html_escape(topic.milestones),
                html_escape(topic.further_reading)
            )
        };

        Ok(format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}, FactorDB</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../topics">← All Topics</a>
      <h1>{title}</h1>
      <p class="muted">{summary}</p>
    </div>
    <a class="pill" href="../../factordb">Index</a>
  </header>
  {level_form}
  <section class="panel">
    <h2>Overview</h2>
    <p>{overview}</p>
  </section>
  {mechanics_panel}
  {deep_dive_panel}
  <section class="panel">
    <h2>Historical Context</h2>
    <p>{history}</p>
  </section>
  <section class="panel">
    <h2>Related Collections &amp; Methods</h2>
    <p><strong>Collections:</strong> {col_links}</p>
    <p><strong>Methods:</strong> {method_links}</p>
  </section>
  <section class="panel">
    <h2>Related Records</h2>
    <table>
      <thead><tr><th>Label</th><th>Size</th><th>Status</th><th>State</th></tr></thead>
      <tbody>{rec_rows}</tbody>
    </table>
  </section>
  {method_stats_panel}
  {essays_panel}
  {continue_exploring_panel}
</main>
</body>
</html>"#
        ))
    }

    pub fn render_collections_index_html(&self) -> String {
        let mut cards = String::new();
        for col in COLLECTIONS {
            let slug = html_escape(col.slug);
            let title = html_escape(col.title);
            let desc = html_escape(col.description);
            cards.push_str(&format!(
                "<section class=\"panel\"><h2><a href=\"collections/{slug}\">{title}</a></h2><p class=\"muted\">{desc} ({} entries)</p></section>",
                col.entries.len()
            ));
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Collections — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Curated Collections</h1>
    </div>
    <a class="pill" href="completions">Completions</a>
  </header>
  {cards}
</main>
</body>
</html>"#
        )
    }

    pub fn render_collection_html(&self, slug: &str) -> Result<String, MathError> {
        let col = COLLECTIONS
            .iter()
            .find(|c| c.slug.eq_ignore_ascii_case(slug.trim()))
            .ok_or(MathError(StatusCode::NOT_FOUND, "Unknown collection"))?;

        let mut rows = String::new();
        let total_entries = col.entries.len();
        let mut stored_count = 0usize;
        let mut ff_count = 0usize;
        let mut largest_label = String::new();
        let mut largest_digits = 0usize;
        let mut methods_used: Vec<String> = Vec::new();
        for (label, n_str, note) in col.entries {
            let res = self.lookup(n_str)?;
            if res.cached {
                stored_count += 1;
            }
            if res.record.status == Status::FullyFactored {
                ff_count += 1;
            }
            if res.record.digits > largest_digits {
                largest_digits = res.record.digits;
                largest_label = (*label).to_string();
            }
            for h in &res.record.history {
                if !methods_used.contains(&h.method) {
                    methods_used.push(h.method.clone());
                }
            }
            let st = status_label(res.record.status);
            let n_esc = html_escape(&res.record.n);
            let n_short = if res.record.n.len() > 36 {
                format!(
                    "{}…{}",
                    &res.record.n[..16],
                    &res.record.n[res.record.n.len() - 14..]
                )
            } else {
                res.record.n.clone()
            };
            let stored = if res.cached { "yes" } else { "no" };
            rows.push_str(&format!(
                "<tr><td><strong>{}</strong></td><td><a href=\"../{n_esc}\">{}</a></td><td>{}d</td><td><span class=\"badge badge-{st}\">{st}</span></td><td>{stored}</td><td class=\"muted\">{}</td></tr>",
                html_escape(label),
                html_escape(&n_short),
                res.record.digits,
                html_escape(note)
            ));
        }

        let title = html_escape(col.title);
        let desc = html_escape(col.description);
        let essay = html_escape(col.essay);
        let methods_html = if methods_used.is_empty() {
            "<span class=\"muted\">none recorded yet</span>".to_string()
        } else {
            methods_used
                .iter()
                .map(|m| {
                    let m_esc = html_escape(m);
                    format!("<a href=\"../method/{m_esc}\"><code>{m_esc}</code></a>")
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let lifecycle_panel = if col.slug == "cunningham" {
            r#"<section class="panel">
    <h2>Lifecycle Spotlight</h2>
    <p class="muted">Every FactorDB classification state appears inside the Cunningham tables:</p>
    <ul>
      <li><span class="badge badge-P">P</span> <strong>Prime Example (P):</strong> <a href="../2305843009213693951">2^61 - 1</a> — 19-digit Mersenne prime proved deterministically below 3.3e24.</li>
      <li><span class="badge badge-PRP">PRP</span> <strong>Probable Prime Example (PRP):</strong> <a href="../618970019642690137449562111">2^89 - 1</a> — 27-digit probable prime above the deterministic 64-bit threshold.</li>
      <li><span class="badge badge-CF">CF</span> <strong>Partially Factored Example (CF):</strong> <a href="../1000000000001">10^12 + 1</a> — small prime factor <code>73</code> found while an 11-digit cofactor remains.</li>
      <li><span class="badge badge-FF">FF</span> <strong>Fully Factored Example (FF):</strong> <a href="../18446744073709551617">2^64 + 1 (F6)</a> — completely split into <code>274177 × 67280421310721</code>.</li>
    </ul>
    <p><strong>State Transitions:</strong> <span class="badge badge-C">C</span> &rarr; <span class="badge badge-CF">CF</span> occurs when a first factor (such as <code>73 | 10^12 + 1</code>) leaves a composite cofactor; <span class="badge badge-CF">CF</span> &rarr; <span class="badge badge-FF">FF</span> completes once all remaining cofactors are factored or proven prime; and <span class="badge badge-PRP">PRP</span> &rarr; <span class="badge badge-P">P</span> requires deterministic primality certification (automatic below 3.3e24).</p>
  </section>"#
        } else {
            ""
        };
        Ok(format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title} — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../collections">← All Collections</a>
      <h1>{title}</h1>
      <p class="muted">{desc}</p>
    </div>
    <a class="pill" href="../../factordb">Index</a>
  </header>
  <section class="panel">
    <h2>About This Collection</h2>
    <p>{essay}</p>
  </section>
  {lifecycle_panel}
  <section class="stats-grid">
    <div class="card"><span class="label">Entries</span><strong>{total_entries}</strong></div>
    <div class="card"><span class="label">Stored</span><strong>{stored_count}</strong></div>
    <div class="card"><span class="label">Fully Factored</span><strong>{ff_count}</strong></div>
    <div class="card"><span class="label">Largest</span><strong>{} ({largest_digits}d)</strong></div>
  </section>
  <section class="panel">
    <p><strong>Methods Used:</strong> {methods_html}</p>
    <table>
      <thead><tr><th>Label</th><th>Number</th><th>Digits</th><th>Status</th><th>Cached</th><th>Note</th></tr></thead>
      <tbody>{rows}</tbody>
    </table>
  </section>
</main>
</body>
</html>"#,
            html_escape(&largest_label)
        ))
    }

    pub fn render_methods_html(&self) -> String {
        let stats = self.methods();
        let mut rows = String::new();
        if stats.is_empty() {
            rows.push_str(
                "<tr><td colspan=\"6\" class=\"muted\">No discovery methods recorded yet.</td></tr>",
            );
        } else {
            for m in stats {
                let m_esc = html_escape(&m.method);
                let rec_esc = html_escape(&m.largest_record);
                let rec_short = if m.largest_record.len() > 28 {
                    format!(
                        "{}…{}",
                        &m.largest_record[..12],
                        &m.largest_record[m.largest_record.len() - 10..]
                    )
                } else {
                    m.largest_record.clone()
                };
                rows.push_str(&format!(
                    "<tr><td><a href=\"method/{m_esc}\"><code>{m_esc}</code></a></td><td>{}</td><td>{}</td><td>{}d</td><td><a href=\"{rec_esc}\">{}</a> ({}d)</td><td>{}</td></tr>",
                    m.factors_found,
                    m.records_touched,
                    m.largest_factor_digits,
                    html_escape(&rec_short),
                    m.largest_record_digits,
                    m.ff_completions
                ));
            }
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Method Leaderboard — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Method Leaderboard</h1>
    </div>
    <a class="pill" href="../v1/factordb/methods">JSON</a>
  </header>
  <section class="panel">
    <table>
      <thead><tr><th>Method</th><th>Factors Found</th><th>Records</th><th>Largest Factor</th><th>Largest Record</th><th>FF Completions</th></tr></thead>
      <tbody>{rows}</tbody>
    </table>
  </section>
</main>
</body>
</html>"#
        )
    }

    pub fn render_history_html(&self, raw_n: &str) -> Result<String, MathError> {
        let res = self.lookup(raw_n)?;
        let rec = &res.record;
        let n_esc = html_escape(&rec.n);
        let st = status_label(rec.status);
        let rows = render_timeline_rows(rec);
        Ok(format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>History: {n_esc} — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../{n_esc}">← Record {n_esc}</a>
      <h1 class="mono-wrap">Timeline <span class="badge badge-{st}">{st}</span></h1>
    </div>
    <a class="pill" href="../../v1/factordb/history?n={n_esc}">JSON</a>
  </header>
  <section class="panel">
    <table>
      <thead><tr><th>Date (UTC)</th><th>Event</th></tr></thead>
      <tbody>{rows}</tbody>
    </table>
  </section>
</main>
</body>
</html>"#
        ))
    }

    pub fn render_recent_html(&self, limit: usize) -> String {
        let recent = self.recent(limit);
        let mut rows = String::new();
        if recent.is_empty() {
            rows.push_str("<tr><td colspan=\"4\" class=\"muted\">No stored records yet.</td></tr>");
        } else {
            for entry in recent {
                let n_esc = html_escape(&entry.n);
                let n_short = if entry.n.len() > 48 {
                    format!("{}…{}", &entry.n[..22], &entry.n[entry.n.len() - 18..])
                } else {
                    entry.n.clone()
                };
                let n_short_esc = html_escape(&n_short);
                let st = status_label(entry.status);
                let updated = format_utc_date(entry.updated_at);
                rows.push_str(&format!(
                    "<tr><td><a href=\"{n_esc}\">{n_short_esc}</a></td><td>{}</td><td><span class=\"badge badge-{st}\">{st}</span></td><td>{updated}</td></tr>",
                    entry.digits
                ));
            }
        }
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Recent Discoveries — FactorDB</title>
<style>{FACTORDB_CSS}</style>
</head>
<body>
<main class="wrap">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1>Recent Discoveries</h1>
    </div>
    <a class="pill" href="../v1/factordb/recent?limit=50">JSON</a>
  </header>
  <section class="panel">
    <table>
      <thead><tr><th>Number</th><th>Digits</th><th>Status</th><th>Updated (UTC)</th></tr></thead>
      <tbody>{rows}</tbody>
    </table>
  </section>
</main>
</body>
</html>"#
        )
    }

    pub fn render_record_html(&self, raw_n: &str) -> Result<String, MathError> {
        self.render_record_html_at_level(raw_n, None)
    }

    pub fn render_record_html_at_level(
        &self,
        raw_n: &str,
        level: Option<&str>,
    ) -> Result<String, MathError> {
        let active_level = normalize_track_level(level.unwrap_or("intermediate"));
        let res = self.lookup(raw_n)?;
        let rec = &res.record;
        let n_esc = html_escape(&rec.n);
        let st = status_label(rec.status);
        let tree = html_escape(&format_factor_tree(rec));

        let mut factor_rows = String::new();
        if rec.known_factors.is_empty() {
            factor_rows.push_str(
                "<tr><td colspan=\"3\" class=\"muted\">No factors recorded yet.</td></tr>",
            );
        } else {
            for fp in &rec.known_factors {
                let f_esc = html_escape(&fp.factor);
                factor_rows.push_str(&format!(
                    "<tr><td><a href=\"{f_esc}\">{f_esc}</a></td><td>{}</td><td>{}</td></tr>",
                    fp.exponent,
                    fp.factor.len()
                ));
            }
        }

        let remaining_html = match &rec.remaining {
            Some(rem) => format!(
                "<p><strong>Remaining cofactor ({} digits):</strong> <a href=\"{1}\">{1}</a></p>",
                rem.len(),
                html_escape(rem)
            ),
            None => "<p class=\"muted\">No unresolved cofactor remaining.</p>".to_string(),
        };

        let history_rows = render_timeline_rows(rec);

        let mut badges_html = String::new();
        for slug in &res.collections {
            let s_esc = html_escape(slug);
            badges_html.push_str(&format!(
                "<a class=\"pill\" href=\"collections/{s_esc}\">{s_esc}</a> "
            ));
        }
        let badges_block = if badges_html.is_empty() {
            String::new()
        } else {
            format!("<div style=\"display:flex;gap:0.4rem;flex-wrap:wrap;margin-top:0.5rem;\">{badges_html}</div>")
        };

        let mut related_rows = String::new();
        for col in COLLECTIONS {
            if col.entries.iter().any(|(_, n, _)| *n == rec.n) {
                let peers: Vec<String> = col
                    .entries
                    .iter()
                    .filter(|(_, n, _)| *n != rec.n)
                    .map(|(lbl, n, _)| {
                        format!("<a href=\"{}\">{}</a>", html_escape(n), html_escape(lbl))
                    })
                    .collect();
                if !peers.is_empty() {
                    related_rows.push_str(&format!(
                        "<tr><th>{}</th><td>{}</td></tr>",
                        html_escape(col.title),
                        peers.join(", ")
                    ));
                }
            }
        }
        let similar: Vec<String> = {
            let map = self.records.read().unwrap();
            let mut sims: Vec<&NumberRecord> = map
                .values()
                .filter(|other| other.n != rec.n && other.digits.abs_diff(rec.digits) <= 5)
                .collect();
            sims.sort_by(|a, b| {
                a.digits
                    .abs_diff(rec.digits)
                    .cmp(&b.digits.abs_diff(rec.digits))
                    .then_with(|| a.n.cmp(&b.n))
            });
            sims.into_iter()
                .take(4)
                .map(|other| {
                    let st_o = status_label(other.status);
                    format!(
                        "<a href=\"{}\">{}d ({})</a>",
                        html_escape(&other.n),
                        other.digits,
                        st_o
                    )
                })
                .collect()
        };
        if !similar.is_empty() {
            related_rows.push_str(&format!(
                "<tr><th>Similar Size</th><td>{}</td></tr>",
                similar.join(", ")
            ));
        }
        let mut method_links: Vec<String> = Vec::new();
        for h in &rec.history {
            let m_esc = html_escape(&h.method);
            let link = format!("<a href=\"method/{m_esc}\"><code>{m_esc}</code></a>");
            if !method_links.contains(&link) {
                method_links.push(link);
            }
        }
        if !method_links.is_empty() {
            related_rows.push_str(&format!(
                "<tr><th>Discovered By</th><td>{}</td></tr>",
                method_links.join(", ")
            ));
        }
        let mut topic_links: Vec<String> = Vec::new();
        for t in TOPIC_DEFS {
            let matches_col = t
                .collections
                .iter()
                .any(|c| res.collections.iter().any(|rc| rc == c));
            let matches_method = t
                .methods
                .iter()
                .any(|m| rec.history.iter().any(|h| h.method.eq_ignore_ascii_case(m)));
            let matches_rec = t.records.iter().any(|(_, n_str)| *n_str == rec.n);
            if matches_col || matches_method || matches_rec {
                topic_links.push(format!(
                    "<a class=\"pill\" href=\"topics/{}\">{}</a>",
                    html_escape(t.slug),
                    html_escape(t.title)
                ));
            }
        }
        if !topic_links.is_empty() {
            related_rows.push_str(&format!(
                "<tr><th>Related Topics</th><td><div style=\"display:flex;gap:0.4rem;flex-wrap:wrap;\">{}</div></td></tr>",
                topic_links.join(" ")
            ));
        }
        let related_panel = if related_rows.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"panel\"><h2>Related Records</h2><table><tbody>{related_rows}</tbody></table></section>"
            )
        };

        let mut note_items = String::new();
        for col in COLLECTIONS {
            for (label, n_str, note) in col.entries {
                if *n_str == rec.n {
                    note_items.push_str(&format!(
                        "<p><strong>{}</strong> (<a href=\"collections/{}\">{}</a>): {}</p>",
                        html_escape(label),
                        html_escape(col.slug),
                        html_escape(col.title),
                        html_escape(note)
                    ));
                }
            }
        }
        if let Some((_, essay_title, essay_body)) =
            RECORD_ESSAYS.iter().find(|(n, _, _)| *n == rec.n)
        {
            note_items.push_str(&format!("<h3>{}</h3>", html_escape(essay_title)));
            for para in essay_body.split("\n\n") {
                note_items.push_str(&format!("<p>{}</p>", html_escape(para)));
            }
        }
        let notes_panel = if note_items.is_empty() {
            String::new()
        } else {
            format!("<section class=\"panel\"><h2>Historical Notes</h2>{note_items}</section>")
        };

        let story_steps: Vec<String> = rec
            .events
            .iter()
            .map(|ev| match ev {
                RecordEvent::Created { status, .. } => {
                    format!("Created ({})", status_label(*status))
                }
                RecordEvent::FactorDiscovered { factor, method, .. } => {
                    let f_short = if factor.len() > 24 {
                        format!("{}…{}", &factor[..10], &factor[factor.len() - 8..])
                    } else {
                        factor.clone()
                    };
                    format!("{} found {}", html_escape(method), html_escape(&f_short))
                }
                RecordEvent::StatusChanged { from, to, .. } => {
                    format!(
                        "Status {} &rarr; {}",
                        status_label(*from),
                        status_label(*to)
                    )
                }
            })
            .collect();
        let story_panel = if story_steps.is_empty() {
            String::new()
        } else {
            format!(
                "<section class=\"panel\"><h2>Record Story</h2><p class=\"mono-wrap\">{}</p></section>",
                story_steps.join(" &rarr; ")
            )
        };

        let next_nodes = recommend_for_record_at_level(&res, active_level);
        let next_cards: String = next_nodes
            .iter()
            .map(|rec| {
                format!(
                    "<div style=\"padding:0.6rem 0.2rem;border-bottom:1px solid var(--border);\"><div style=\"display:flex;justify-content:space-between;align-items:center;gap:0.45rem;flex-wrap:wrap;\"><a href=\"{}\"><strong>{}</strong></a><span class=\"badge\">Score {}</span></div><p class=\"muted\" style=\"font-size:0.8rem;margin:0.2rem 0 0;\"><strong>Why?</strong> {}</p></div>",
                    html_escape(&rec.href),
                    html_escape(&rec.label),
                    rec.score,
                    html_escape(&rec.reason)
                )
            })
            .collect::<Vec<_>>()
            .join("");
        let recommended_next_panel = format!(
            "<section class=\"panel\"><h2>Recommended Next</h2><p class=\"muted\" style=\"margin-top:0;\">Difficulty-aware graph recommendations. Matching destinations receive an explainable +3 Level Fit bonus:</p><div style=\"display:grid;grid-template-columns:repeat(auto-fit,minmax(230px,1fr));gap:0.6rem;\">{next_cards}</div></section>"
        );
        let level_form = render_level_form(
            &format!("/factordb/{}", rec.n),
            active_level,
            "Recommendation difficulty",
        );

        Ok(format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{n_esc}, FactorDB</title>
<style>{FACTORDB_CSS}</style>
{FACTORDB_BASE_POLISH_HTML}
</head>
<body>
<main class="wrap" data-slop-allow="oversized-number">
  <header class="top">
    <div>
      <a class="muted" href="../factordb">← FactorDB Index</a>
      <h1 class="mono-wrap">{n_esc}</h1>
      {badges_block}
    </div>
    <a class="pill" href="../v1/factordb/lookup?n={n_esc}">JSON</a>
  </header>
  {level_form}
  <section class="stats-grid">
    <div class="card"><span class="label">Status</span><strong><span class="badge badge-{st}">{st}</span></strong></div>
    <div class="card"><span class="label">Digits</span><strong>{}</strong></div>
    <div class="card"><span class="label">Distinct Factors (&omega;)</span><strong>{}</strong></div>
    <div class="card"><span class="label">Total Factors (&Omega;)</span><strong>{}</strong></div>
    <div class="card"><span class="label">Cached</span><strong>{}</strong></div>
    <div class="card"><span class="label">Updated (UTC)</span><strong>{}</strong></div>
  </section>
  <section class="panel">
    <h2>Factor Tree</h2>
    <pre class="tree" data-slop-allow="decorative-divider">{tree}</pre>
    {remaining_html}
  </section>
  <section class="panel">
    <h2>Known Factors</h2>
    <table>
      <thead><tr><th>Factor</th><th>Exponent</th><th>Digits</th></tr></thead>
      <tbody>{factor_rows}</tbody>
    </table>
  </section>
  {notes_panel}
  {story_panel}
  <section class="panel">
    <h2>Discovery Timeline <a class="pill" style="float:right;font-weight:400" href="history/{n_esc}">Full Timeline →</a></h2>
    <table>
      <thead><tr><th>Date (UTC)</th><th>Event</th></tr></thead>
      <tbody>{history_rows}</tbody>
    </table>
  </section>
  {related_panel}
  {recommended_next_panel}
</main>
</body>
</html>"#,
            rec.digits,
            res.omega,
            res.big_omega,
            if res.cached { "yes" } else { "no" },
            format_utc_date(rec.updated_at)
        ))
    }

    pub fn submit(
        &self,
        raw_n: &str,
        raw_factors: &[String],
        method: &str,
    ) -> Result<NumberRecord, MathError> {
        if raw_factors.is_empty() {
            return Err(MathError(
                StatusCode::BAD_REQUEST,
                "At least one factor must be provided",
            ));
        }
        let method_clean = method.trim();
        let method_label = if method_clean.is_empty() {
            "user"
        } else {
            method_clean
        };
        let (n_str, n_val) = parse_positive_biguint(raw_n)?;
        let mut parsed_factors = Vec::with_capacity(raw_factors.len());
        for rf in raw_factors {
            let (_, f_val) = parse_positive_biguint(rf)?;
            if f_val.is_one() || f_val >= n_val {
                return Err(MathError(
                    StatusCode::BAD_REQUEST,
                    "Each submitted factor must satisfy 1 < factor < n",
                ));
            }
            parsed_factors.push(f_val);
        }

        let mut map = self.records.write().unwrap();
        let mut record = map
            .get(&n_str)
            .cloned()
            .unwrap_or_else(|| classify_initial(&n_str, &n_val));

        let ts = now_unix();
        for f_val in &parsed_factors {
            apply_factor(&mut record, f_val, method_label, ts)?;
        }

        self.insert_bounded(&mut map, record.clone());
        Ok(record)
    }

    pub fn improve(&self, raw_n: &str, method: &str) -> Result<NumberRecord, MathError> {
        let (n_str, n_val) = parse_positive_biguint(raw_n)?;
        let mut record = self
            .records
            .read()
            .unwrap()
            .get(&n_str)
            .cloned()
            .unwrap_or_else(|| classify_initial(&n_str, &n_val));

        let Some(rem_str) = record.remaining.clone() else {
            // Already Unit, Prime, PRP, or FullyFactored.
            let mut map = self.records.write().unwrap();
            self.insert_bounded(&mut map, record.clone());
            return Ok(record);
        };

        let rem_val = BigUint::from_dec_str(&rem_str)
            .map_err(|_| MathError(StatusCode::INTERNAL_SERVER_ERROR, "Corrupt cofactor"))?;
        let ts = now_unix();
        let mode = method.trim().to_ascii_lowercase();

        if let Some(rem_i64) = rem_val.to_i64() {
            improve_i64(&mut record, rem_i64, &mode, ts)?;
        } else {
            improve_biguint(&mut record, &rem_val, ts)?;
        }

        let mut map = self.records.write().unwrap();
        self.insert_bounded(&mut map, record.clone());
        Ok(record)
    }
}

fn improve_i64(
    record: &mut NumberRecord,
    rem_i64: i64,
    mode: &str,
    ts: u64,
) -> Result<(), MathError> {
    match mode {
        "" | "auto" | "trial" | "rho" => {
            if let Ok(factors) = factorize(rem_i64) {
                for fp in factors {
                    let _ = apply_factor(
                        record,
                        &BigUint::from_u64(fp.prime as u64),
                        "pollard_rho",
                        ts,
                    );
                }
            }
        }
        "squfof" => {
            if let Ok(res) = squfof_factor(rem_i64, None) {
                if let Some(f) = res.factor {
                    let _ = apply_factor(record, &BigUint::from_u64(f as u64), "squfof", ts);
                }
            }
        }
        "pm1" => {
            if let Ok(res) = pollard_p_minus_1(rem_i64, None, None, None) {
                if let Some(f) = res.factor {
                    let _ = apply_factor(record, &BigUint::from_u64(f as u64), "pm1", ts);
                }
            }
        }
        "ecm" => {
            if let Ok(res) = lenstra_ecm(rem_i64, None, None, None, None) {
                if let Some(f) = res.factor {
                    let _ = apply_factor(record, &BigUint::from_u64(f as u64), "ecm", ts);
                }
            }
        }
        "qs" => {
            if let Ok(res) = qs_factor(rem_i64, None, None) {
                if let Some(f) = res.factor {
                    let _ = apply_factor(record, &BigUint::from_u64(f as u64), "qs", ts);
                }
            }
        }
        _ => {
            return Err(MathError(
                StatusCode::BAD_REQUEST,
                "Unsupported improve method (use auto, trial, squfof, pm1, ecm, or qs)",
            ));
        }
    }
    Ok(())
}

fn improve_biguint(record: &mut NumberRecord, rem: &BigUint, ts: u64) -> Result<(), MathError> {
    let small_primes = math::sieve_primes(10_000);
    let mut cur = rem.clone();
    for p in small_primes {
        let p_big = BigUint::from_u64(p as u64);
        if p_big >= cur {
            break;
        }
        if cur.div_rem(&p_big).unwrap().1.is_zero() {
            let _ = apply_factor(record, &p_big, "trial_division", ts);
            if let Some(ref next_rem) = record.remaining {
                cur = BigUint::from_dec_str(next_rem).unwrap_or_else(|_| BigUint::one());
            } else {
                return Ok(());
            }
        }
    }
    if let Some(cur_i64) = cur.to_i64() {
        improve_i64(record, cur_i64, "auto", ts)?;
    }
    Ok(())
}

fn format_utc_month(unix_secs: u64) -> String {
    let date = format_utc_date(unix_secs);
    date.chars().take(7).collect()
}

fn format_utc_date(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let secs_of_day = unix_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;

    // Howard Hinnant's civil-from-days algorithm (UTC)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02} UTC")
}

fn status_label(status: Status) -> &'static str {
    match status {
        Status::Unit => "U",
        Status::Prime => "P",
        Status::ProbablePrime => "PRP",
        Status::Composite => "C",
        Status::CompositeFactored => "CF",
        Status::FullyFactored => "FF",
    }
}

pub fn format_factor_tree(record: &NumberRecord) -> String {
    let mut children: Vec<String> = record
        .known_factors
        .iter()
        .map(|fp| {
            if fp.exponent > 1 {
                format!("{}^{}", fp.factor, fp.exponent)
            } else {
                fp.factor.clone()
            }
        })
        .collect();
    if let Some(ref rem) = record.remaining {
        children.push(format!("{} (c{})", rem, rem.len()));
    }
    if children.is_empty() {
        return record.n.clone();
    }
    let mut lines = vec![record.n.clone()];
    let last_idx = children.len() - 1;
    for (idx, child) in children.into_iter().enumerate() {
        let branch = if idx == last_idx {
            "└── "
        } else {
            "├── "
        };
        lines.push(format!("{branch}{child}"));
    }
    lines.join("\n")
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

const FACTORDB_BASE_POLISH_HTML: &str = r#"<style id="gesso-text-wrap">h1,h2,h3{text-wrap:balance}p,li,figcaption,blockquote{text-wrap:pretty}</style>
<style id="gesso-font-smoothing">html{-webkit-font-smoothing:antialiased;-moz-osx-font-smoothing:grayscale}</style>"#;

const FACTORDB_CSS: &str = r#"
:root { color-scheme: dark light; --bg: #0f1419; --panel: #171e26; --border: #283340; --text: #e6edf3; --muted: #8b949e; --accent: #58a6ff; }
@media (prefers-color-scheme: light) { :root { --bg: #f6f8fa; --panel: #ffffff; --border: #d0d7de; --text: #1f2328; --muted: #656d76; --accent: #0969da; } }
body { margin: 0; font-family: ui-sans-serif, system-ui, -apple-system, sans-serif; background: var(--bg); color: var(--text); line-height: 1.5; }
.wrap { max-width: 920px; margin: 0 auto; padding: 2rem 1.25rem 4rem; }
.top { display: flex; justify-content: space-between; align-items: flex-start; gap: 1rem; margin-bottom: 1.5rem; }
h1 { margin: 0.25rem 0; font-size: 1.75rem; }
h2 { margin: 0 0 0.75rem; font-size: 1.1rem; }
.mono-wrap { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; word-break: break-all; }
.muted { color: var(--muted); text-decoration: none; }
a { color: var(--accent); text-decoration: none; }
a:hover { text-decoration: none; }
.pill { padding: 0.4rem 0.75rem; border: 1px solid var(--border); border-radius: 999px; font-size: 0.85rem; white-space: nowrap; }
.lookup-form { display: flex; gap: 0.5rem; margin-bottom: 1.5rem; }
.lookup-form input { flex: 1; padding: 0.65rem 0.85rem; border: 1px solid var(--border); border-radius: 8px; background: var(--panel); color: var(--text); font-family: ui-monospace, monospace; }
.lookup-form button { padding: 0.65rem 1.1rem; border: 0; border-radius: 8px; background: var(--accent); color: #fff; font-weight: 600; cursor: pointer; }
.stats-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(130px, 1fr)); gap: 0.75rem; margin-bottom: 1.5rem; }
.card { background: var(--panel); border-radius: 10px; padding: 0.85rem 1rem; display: flex; flex-direction: column; gap: 0.25rem; }
.card .label { font-size: 0.78rem; color: var(--muted); }
.panel { background: var(--panel); border-radius: 10px; padding: 1.1rem 1.25rem; margin-bottom: 1.25rem; overflow-x: auto; }
.tree { margin: 0; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.95rem; overflow-x: auto; }
table { width: 100%; border-collapse: collapse; font-size: 0.92rem; }
th, td { text-align: left; padding: 0.5rem 0.6rem; border-bottom: 1px solid var(--border); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
th { color: var(--muted); font-family: ui-sans-serif, system-ui, sans-serif; font-weight: 600; font-size: 0.82rem; }
.badge { display: inline-block; padding: 0.1rem 0.45rem; border-radius: 6px; font-size: 0.8rem; font-weight: 700; border: 1px solid var(--border); }
.difficulty-badge { color: var(--muted); font-weight: 600; }
.challenge-box { padding: 0.85rem 0; margin: 0.85rem 0; border-top: 1px solid var(--border); }
details.reveal { margin-top: 0.5rem; }
details.reveal summary { cursor: pointer; font-weight: 600; color: var(--accent); user-select: none; }
details.reveal .reveal-body { margin-top: 0.45rem; padding-top: 0.45rem; border-top: 1px dashed var(--border); }
.lesson-complete { display: flex; justify-content: space-between; align-items: center; gap: 0.65rem; flex-wrap: wrap; border-top: 1px solid var(--border); padding-top: 0.75rem; margin-top: 0.9rem; font-size: 0.92rem; }
.wizard-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 0.85rem; }
.wizard-form label { display: flex; flex-direction: column; gap: 0.35rem; }
.wizard-form .label { font-size: 0.82rem; font-weight: 600; color: var(--muted); }
.wizard-form select { padding: 0.55rem 0.7rem; border: 1px solid var(--border); border-radius: 8px; background: var(--bg); color: var(--text); font-size: 0.92rem; }
.wizard-form button { padding: 0.55rem 1.05rem; border: 0; border-radius: 8px; background: var(--accent); color: #fff; font-weight: 600; cursor: pointer; }
.workspace-directory { border-top: 1px solid var(--border); }
.workspace-row { display: grid; grid-template-columns: minmax(150px, 0.8fr) minmax(0, 2fr) auto; align-items: center; gap: 0.25rem 1.25rem; padding: 1.2rem 0; border-bottom: 1px solid var(--border); }
.workspace-row-title h2 { margin: 0.2rem 0 0; }
.workspace-row-title a, .workspace-record-name { color: var(--text); }
.workspace-code { color: var(--accent); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.8rem; letter-spacing: 0.06em; }
.workspace-row p { margin: 0; }
.workspace-meta, .workspace-focus, .workspace-footnote { font-size: 0.84rem; }
.workspace-meta { margin-top: 0.4rem !important; }
.workspace-focus { grid-column: 2 / 4; color: var(--muted); }
.workspace-open { white-space: nowrap; font-weight: 600; }
.workspace-header-links, .workspace-nav { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
.workspace-nav { position: sticky; top: 0; z-index: 1; padding: 0.55rem 0; margin-bottom: 0.6rem; background: var(--bg); }
.workspace-nav a { padding: 0.25rem 0.35rem; font-size: 0.86rem; }
.workspace-section { padding: 1.1rem 0 1.25rem; border-top: 1px solid var(--border); scroll-margin-top: 3.5rem; }
.workspace-section h2 { margin-bottom: 0.5rem; }
.workspace-links, .workspace-recommendations { display: grid; gap: 0; margin: 0; padding: 0; list-style: none; }
.workspace-links li, .workspace-recommendations li { padding: 0.75rem 0; border-bottom: 1px solid var(--border); }
.workspace-links li:last-child, .workspace-recommendations li:last-child { border-bottom: 0; }
.workspace-links p, .workspace-recommendations p, .workspace-record p { margin: 0.25rem 0 0; color: var(--muted); font-size: 0.9rem; }
.workspace-records { display: grid; margin: 0; padding: 0; list-style: none; }
.workspace-record { display: flex; justify-content: space-between; align-items: flex-start; gap: 1rem; padding: 0.72rem 0; border-bottom: 1px solid var(--border); }
.workspace-record:last-child { border-bottom: 0; }
.workspace-record-name { font-weight: 650; }
.workspace-milestones { display: grid; gap: 0; margin: 0; padding-left: 1.35rem; }
.workspace-milestones li { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem; padding: 0.55rem 0; border-bottom: 1px solid var(--border); }
.workspace-milestones li:last-child { border-bottom: 0; }
.workspace-challenge { padding-top: 0.25rem; }
.workspace-score { float: right; color: var(--muted); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.8rem; }
.workspace-nav a:focus-visible, .workspace-row a:focus-visible, .workspace-section a:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; border-radius: 2px; }
@media (max-width: 640px) {
  .workspace-row { grid-template-columns: minmax(0, 1fr) auto; align-items: start; gap: 0.5rem 0.75rem; }
  .workspace-row-title { grid-column: 1 / -1; }
  .workspace-focus { grid-column: 1 / -1; }
  .workspace-open { grid-column: 2; grid-row: 2; }
  .workspace-milestones li { align-items: flex-start; flex-direction: column; }
  .workspace-header-links { max-width: 100%; }
  .workspace-header { display: block; }
  .workspace-header-links { margin-top: 0.75rem; }
}
.graph-browse-grid { display: grid; gap: 0.65rem; margin-top: 1rem; padding-top: 0.85rem; border-top: 1px solid var(--border); font-size: 0.86rem; }
.graph-browse-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem 0.45rem; }
.graph-pill-active { border-color: var(--accent); background: rgba(88, 166, 255, 0.16); font-weight: 600; }
.graph-connection-list { list-style: none; margin: 0; padding: 0; }
.graph-connection-row { padding: 0.75rem 0; border-bottom: 1px solid var(--border); }
.graph-connection-row:last-child { border-bottom: 0; }
.graph-connection-top { display: flex; justify-content: space-between; align-items: center; gap: 0.65rem; flex-wrap: wrap; }
.graph-connection-title, .graph-connection-actions { display: flex; align-items: center; gap: 0.45rem; flex-wrap: wrap; }
.graph-reason { margin: 0.3rem 0 0; font-size: 0.85rem; }
.graph-trails-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(290px, 1fr)); gap: 1rem; }
.graph-trail-card h3 { margin: 0 0 0.35rem; font-size: 1.05rem; }
.graph-trail-list { list-style: none; margin: 0; padding: 0; }
.graph-trail-step { display: grid; grid-template-columns: 1.65rem minmax(0, 1fr) auto; align-items: start; gap: 0.6rem; padding: 0.55rem 0; border-top: 1px solid var(--border); }
.graph-step-num { display: inline-flex; align-items: center; justify-content: center; width: 1.5rem; height: 1.5rem; border-radius: 999px; background: var(--panel); border: 1px solid var(--border); font-size: 0.78rem; font-weight: 600; color: var(--muted); }
.graph-trail-head { display: flex; align-items: center; gap: 0.4rem; flex-wrap: wrap; }
.graph-explorer-form { display: grid; grid-template-columns: minmax(220px, 2fr) minmax(150px, 1fr) auto; gap: 0.75rem; align-items: end; }
.graph-path-form { display: grid; grid-template-columns: minmax(190px, 1.4fr) minmax(190px, 1.4fr) minmax(140px, 1fr) auto; gap: 0.75rem; align-items: end; }
.graph-path-header { display: flex; justify-content: space-between; align-items: flex-start; gap: 0.75rem; flex-wrap: wrap; margin-bottom: 0.9rem; }
.graph-path-summary { display: flex; align-items: center; gap: 0.55rem; flex-wrap: wrap; }
.graph-path-steps { list-style: none; margin: 0; padding: 0; }
.graph-path-node { padding: 0.75rem 0; border-top: 1px solid var(--border); }
.graph-path-node-head { display: flex; align-items: center; gap: 0.5rem; flex-wrap: wrap; }
.graph-path-edge { margin: 0 0 0 0.85rem; padding: 0.45rem 0 0.65rem 1rem; border-left: 2px solid var(--border); }
.graph-svg-wrap { box-sizing: border-box; width: 100%; overflow-x: auto; border: 1px solid var(--border); border-radius: 10px; background: var(--bg); padding: 0.5rem; }
.graph-svg { width: 100%; min-width: 560px; height: auto; display: block; font-family: ui-sans-serif, system-ui, -apple-system, sans-serif; }
.graph-svg-node { fill: var(--panel); stroke: var(--border); stroke-width: 1.5; transition: stroke 0.15s ease; }
.graph-svg-node-center { fill: var(--panel); stroke: var(--accent); stroke-width: 2.5; }
.graph-svg-node-highlight { fill: var(--panel); stroke: var(--accent); stroke-width: 2; }
.graph-svg-link:hover .graph-svg-node, .graph-svg-link:focus-visible .graph-svg-node { stroke: var(--accent); stroke-width: 2.25; }
.graph-svg-link:focus-visible { outline: none; }
.graph-svg-title { fill: var(--text); font-size: 12.5px; font-weight: 600; }
.graph-svg-meta { fill: var(--muted); font-size: 10.5px; font-weight: 500; }
.graph-svg-score-pill { fill: var(--panel); stroke: var(--border); stroke-width: 1; }
.graph-svg-score-text { fill: var(--accent); font-size: 10.5px; font-weight: 600; }
.graph-svg-path-edge { stroke: var(--accent); stroke-width: 2.5; }
@media (max-width: 780px) {
  .graph-explorer-form, .graph-path-form { grid-template-columns: minmax(0, 1fr); }
}
@media (max-width: 640px) {
  .graph-trail-step { grid-template-columns: 1.65rem minmax(0, 1fr); }
  .graph-trail-links { grid-column: 2; }
}
"#;

fn render_timeline_rows(rec: &NumberRecord) -> String {
    let mut rows = String::new();
    if !rec.events.is_empty() {
        for ev in &rec.events {
            match ev {
                RecordEvent::Created { status, timestamp } => {
                    let st = status_label(*status);
                    rows.push_str(&format!(
                        "<tr><td>{}</td><td>Record created (<span class=\"badge badge-{st}\">{st}</span>)</td></tr>",
                        format_utc_date(*timestamp)
                    ));
                }
                RecordEvent::FactorDiscovered {
                    factor,
                    method,
                    timestamp,
                } => {
                    rows.push_str(&format!(
                        "<tr><td>{}</td><td><code>{}</code> discovered factor <strong>{}</strong></td></tr>",
                        format_utc_date(*timestamp),
                        html_escape(method),
                        html_escape(factor)
                    ));
                }
                RecordEvent::StatusChanged {
                    from,
                    to,
                    timestamp,
                } => {
                    let from_st = status_label(*from);
                    let to_st = status_label(*to);
                    rows.push_str(&format!(
                        "<tr><td>{}</td><td>Status changed <span class=\"badge badge-{from_st}\">{from_st}</span> &rarr; <span class=\"badge badge-{to_st}\">{to_st}</span></td></tr>",
                        format_utc_date(*timestamp)
                    ));
                }
            }
        }
    } else if !rec.history.is_empty() {
        for h in &rec.history {
            rows.push_str(&format!(
                "<tr><td>{}</td><td><code>{}</code> discovered factor <strong>{}</strong></td></tr>",
                format_utc_date(h.timestamp),
                html_escape(&h.method),
                html_escape(&h.factor)
            ));
        }
    } else {
        rows.push_str(
            "<tr><td colspan=\"2\" class=\"muted\">No discovery events recorded yet.</td></tr>",
        );
    }
    rows
}

struct ResearchGuideDef {
    slug: &'static str,
    title: &'static str,
    subtitle: &'static str,
    start_here: &'static str,
    concepts: &'static [(&'static str, &'static str)],
    records: &'static [(&'static str, &'static str, &'static str)],
    milestones: &'static [&'static str],
    cli_cmd: &'static str,
    advanced_reading: &'static str,
}

const RESEARCH_GUIDES: &[ResearchGuideDef] = &[
    ResearchGuideDef {
        slug: "rsa",
        title: "Research Guide: RSA Factoring Challenge",
        subtitle: "From 100-digit MPQS benchmarks to 512-bit GNFS breakthroughs",
        start_here: "The RSA Factoring Challenge (1991–2007) tested how quickly real-world balanced semiprimes n = p * q could be split. Follow this guide to trace how MPQS gave way to GNFS at 130 digits.",
        concepts: &[
            ("Topic: RSA", "../topics/rsa"),
            ("Topic: Quadratic Sieve", "../topics/qs"),
            ("Topic: GNFS", "../topics/gnfs"),
            ("Collection: RSA", "../collections/rsa"),
        ],
        records: &[
            ("RSA-100", "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139", "1991 MPQS opening benchmark"),
            ("RSA-129", "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541", "1994 distributed MPQS (~1,600 volunteers)"),
            ("RSA-130", "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557", "1996 crossover from MPQS to GNFS"),
            ("RSA-155", "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897", "1999 512-bit GNFS milestone"),
        ],
        milestones: &[
            "1991: RSA-100 factored in April using MPQS.",
            "1994: RSA-129 factored via distributed Internet MPQS.",
            "1996: RSA-130 marks the historic crossover to GNFS.",
            "1999: RSA-140 and 512-bit RSA-155 fall to GNFS.",
        ],
        cli_cmd: "foxmath lookup 114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541 --tree",
        advanced_reading: "Compare MPQS vs GNFS on the Compare page and tackle Lesson 7 + Case Study 2 in the Advanced Track.",
    },
    ResearchGuideDef {
        slug: "ecm",
        title: "Research Guide: Lenstra ECM",
        subtitle: "Output-sensitive medium-factor extraction via random elliptic curves",
        start_here: "Unlike sieves that scale with the full modulus n, Lenstra's Elliptic Curve Method (ECM) scales with the smallest prime factor p—making it the essential tool for peeling 15-to-60-digit factors from huge composites.",
        concepts: &[
            ("Topic: ECM", "../topics/ecm"),
            ("Topic: Pollard p - 1", "../topics/pollard-p1"),
            ("Method: ecm", "../method/ecm"),
            ("Compare: p - 1 vs ECM", "../compare"),
        ],
        records: &[
            ("Lab-13d", "1000036000099", "Compact ECM demo target"),
            ("CF-32d", "10000030000000000000000007000021", "Medium-factor extraction showcase"),
            ("M67", "147573952589676412927", "Historical Mersenne composite"),
        ],
        milestones: &[
            "1974: Pollard p - 1 exploits smooth p - 1 on a single fixed group.",
            "1985: Hendrik Lenstra introduces ECM using random elliptic curves E(F_p).",
            "1987: Peter Montgomery introduces Montgomery curves for fast scalar multiplication.",
        ],
        cli_cmd: "foxmath ecm 1042387 --b1 50 --curves 20",
        advanced_reading: "Read H. W. Lenstra Jr. (1987) and explore Lessons 2–3 in the Advanced Track to see why ECM escapes p - 1's fixed-group trap.",
    },
    ResearchGuideDef {
        slug: "gnfs",
        title: "Research Guide: General Number Field Sieve (GNFS)",
        subtitle: "Algebraic number fields, lattice sieving, and L_n[1/3, c] factorization",
        start_here: "GNFS is the asymptotically fastest classical factoring algorithm for integers above ~110–120 digits. It searches for simultaneous smoothness across a rational side and an algebraic number field Z[theta].",
        concepts: &[
            ("Topic: GNFS", "../topics/gnfs"),
            ("Topic: Quadratic Sieve", "../topics/qs"),
            ("Method: gnfs", "../method/gnfs"),
            ("Compare: QS vs GNFS", "../compare"),
        ],
        records: &[
            ("RSA-130", "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557", "First RSA Challenge solved by GNFS"),
            ("RSA-140", "21290246318258757547497882016271517497806703963277216278233383215381949984056495911366573853021918316783107387995317230889569230873441936471", "Murphy-Montgomery polynomial selection"),
            ("RSA-150", "155089812478348440509606754370011861770654545830995430655466945774312632703463465954363335027577729025391453996787414027003501631772186840890795964683", "496-bit lattice sieving + Block Lanczos"),
            ("RSA-155", "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897", "1999 512-bit RSA barrier broken"),
        ],
        milestones: &[
            "1990: Special Number Field Sieve factors F9 (2^512 + 1).",
            "1993: General Number Field Sieve formalized.",
            "1996: RSA-130 proves GNFS beats MPQS above ~110–120 digits.",
            "1999: RSA-155 breaks 512-bit RSA in practice.",
        ],
        cli_cmd: "foxmath lookup 1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557 --tree",
        advanced_reading: "Explore Lenstra & Lenstra (1993), The Development of the Number Field Sieve, and Crandall & Pomerance Ch. 6.",
    },
];

struct MissionDef {
    id: &'static str,
    title: &'static str,
    badge: &'static str,
    context: &'static str,
    records: &'static [(&'static str, &'static str)],
    topics: &'static [(&'static str, &'static str)],
    challenge: &'static str,
    answer: &'static str,
}

const MISSIONS: &[MissionDef] = &[
    MissionDef {
        id: "mission-1",
        title: "Mission 1: How Would You Factor RSA-140?",
        badge: "Mission 1 of 3",
        context: "RSA-140 is a balanced 140-digit (463-bit) RSA Challenge semiprime factored in February 1999. Trace why Pollard Rho, Pollard p - 1, ECM, and even MPQS are outmatched here, and why GNFS won.",
        records: &[
            ("RSA-140", "21290246318258757547497882016271517497806703963277216278233383215381949984056495911366573853021918316783107387995317230889569230873441936471"),
            ("RSA-130", "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557"),
            ("RSA-155", "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897"),
        ],
        topics: &[
            ("Topic: GNFS", "topics/gnfs"),
            ("Guide: GNFS", "guides/gnfs"),
            ("Compare: QS vs GNFS", "compare"),
            ("Collection: RSA", "collections/rsa"),
            ("Timeline", "timeline"),
        ],
        challenge: "Why did GNFS defeat both ECM and MPQS on RSA-140?",
        answer: "Both prime factors of RSA-140 are 70 digits long (too large for ECM, which scales with the smallest factor p) and 140 digits sits well past the ~110-120 digit crossover where GNFS's L_n[1/3, c] complexity overtakes MPQS's L_n[1/2, 1].",
    },
    MissionDef {
        id: "mission-2",
        title: "Mission 2: Why Did ECM Replace Pollard p - 1 for Medium Factors?",
        badge: "Mission 2 of 3",
        context: "Pollard's p - 1 (1974) splits F6 instantaneously, yet fails on most composites with 20-to-60-digit factors. Investigate how Hendrik Lenstra's 1985 Elliptic Curve Method solved that single-group limitation.",
        records: &[
            ("CF-32d", "10000030000000000000000007000021"),
            ("F6", "18446744073709551617"),
            ("M67", "147573952589676412927"),
        ],
        topics: &[
            ("Topic: Pollard p - 1", "topics/pollard-p1"),
            ("Topic: ECM", "topics/ecm"),
            ("Guide: ECM", "guides/ecm"),
            ("Compare: p - 1 vs ECM", "compare"),
        ],
        challenge: "What fundamental constraint traps Pollard p - 1 that ECM escapes?",
        answer: "Pollard p - 1 works in the fixed group (Z/pZ)* of order p - 1: if p - 1 has a large prime factor, increasing B1 fails. ECM samples random elliptic curves E(F_p) whose group orders vary across [p + 1 - 2*sqrt(p), p + 1 + 2*sqrt(p)], giving repeated independent chances at smoothness.",
    },
    MissionDef {
        id: "mission-3",
        title: "Mission 3: From Euler's F5 to the Cunningham Project",
        badge: "Mission 3 of 3",
        context: "Follow the three-century arc from Leonhard Euler's 1732 modular-divisor proof on F5 = 2^32 + 1 through Landry's F6 (1880), Morrison & Brillhart's CFRAC on F7 (1970), and modern Cunningham lifecycle tracking.",
        records: &[
            ("F5", "4294967297"),
            ("F6", "18446744073709551617"),
            ("F7", "340282366920938463463374607431768211457"),
            ("10^12 + 1", "1000000000001"),
        ],
        topics: &[
            ("Topic: Fermat", "topics/fermat"),
            ("Collection: Fermat", "collections/fermat"),
            ("Collection: Cunningham", "collections/cunningham"),
            ("Timeline", "timeline"),
        ],
        challenge: "How does the Cunningham collection demonstrate every FactorDB lifecycle state in one place?",
        answer: "Cunningham entries span proven primes P (2^61 - 1), probable primes PRP (2^89 - 1), partially factored composites CF (10^12 + 1 with factor 73 and an 11-digit cofactor), and fully factored entries FF (F6 = 274177 × 67280421310721).",
    },
];

struct TopConnectedNodes {
    records: Vec<(String, String, usize)>,
    topics: Vec<(String, String, usize)>,
    methods: Vec<(String, usize)>,
}

const WEIGHT_SHARED_TOPIC: usize = 5;
const WEIGHT_SHARED_COLLECTION: usize = 4;
const WEIGHT_SHARED_RECORD: usize = 4;
const WEIGHT_SHARED_METHOD: usize = 4;
const WEIGHT_SHARED_MISSION: usize = 3;
const WEIGHT_SHARED_GUIDE: usize = 3;
const WEIGHT_TIMELINE_PROXIMITY: usize = 2;
const WEIGHT_SAME_PATH: usize = 2;
const WEIGHT_CENTRALITY: usize = 1;
const WEIGHT_WORKBENCH_CENTRALITY: usize = 2;
const WEIGHT_LEVEL_FIT: usize = 3;
const KNOWLEDGE_MAP_WORKBENCH_HUBS: &[&str] = &["rsa", "gnfs", "ecm"];

fn topic_paths(slug: &str) -> &'static [&'static str] {
    match slug {
        "rsa" | "qs" => &["path-crypto", "path-factor"],
        "gnfs" => &["path-crypto", "path-factor"],
        "pollard" | "pollard-p1" | "ecm" | "dixon" | "squfof" => &["path-factor"],
        "mersenne" => &["path-primes"],
        "fermat" | "cunningham" => &["path-fermat"],
        _ => &[],
    }
}

fn record_paths(n: &str, label: &str) -> Vec<&'static str> {
    let mut paths = Vec::new();
    if label.starts_with("RSA-") || n == "8051" || n == "1000036000099" {
        paths.push("path-crypto");
    }
    if label == "CF-32d" || label.starts_with("RSA-") {
        paths.push("path-factor");
    }
    if label.starts_with('M') && label[1..].chars().all(|c| c.is_ascii_digit()) {
        paths.push("path-primes");
    }
    if (label.starts_with('F') && label[1..].chars().all(|c| c.is_ascii_digit()))
        || label == "10^12 + 1"
    {
        paths.push("path-fermat");
    }
    paths
}

#[derive(Clone)]
struct GraphRec {
    score: usize,
    label: String,
    href: String,
    reason: String,
}

fn topic_pill_label(slug: &str, title: &str) -> String {
    match slug {
        "gnfs" => "GNFS Topic".to_string(),
        "rsa" => "RSA Topic".to_string(),
        "ecm" => "ECM Topic".to_string(),
        "pollard-p1" => "Pollard p - 1 Topic".to_string(),
        "pollard" => "Pollard Rho Topic".to_string(),
        "qs" => "QS Topic".to_string(),
        "dixon" => "Dixon Topic".to_string(),
        "squfof" => "SQUFOF Topic".to_string(),
        "fermat" => "Fermat Topic".to_string(),
        "mersenne" => "Mersenne Topic".to_string(),
        "cunningham" => "Cunningham Topic".to_string(),
        _ => format!("{title} Topic"),
    }
}

fn collection_pill_label(slug: &str, title: &str) -> String {
    match slug {
        "rsa" => "RSA Collection".to_string(),
        "cunningham" => "Cunningham Collection".to_string(),
        "fermat" => "Fermat Collection".to_string(),
        "mersenne" => "Mersenne Collection".to_string(),
        _ => title.to_string(),
    }
}

fn guide_pill_label(slug: &str, title: &str) -> String {
    match slug {
        "rsa" => "RSA Research Guide".to_string(),
        "ecm" => "ECM Research Guide".to_string(),
        "gnfs" => "GNFS Research Guide".to_string(),
        _ => title.to_string(),
    }
}

fn mission_short_label(m: &MissionDef) -> String {
    match m.id {
        "mission-1" => "Mission: RSA-140".to_string(),
        "mission-2" => "Mission: ECM vs p - 1".to_string(),
        "mission-3" => "Mission: Euler -> Cunningham".to_string(),
        _ => m.title.to_string(),
    }
}

fn push_unique_rec(out: &mut Vec<GraphRec>, rec: GraphRec) {
    if let Some(existing) = out.iter_mut().find(|r| r.href == rec.href) {
        if rec.score > existing.score {
            *existing = rec;
        }
    } else {
        out.push(rec);
    }
}

fn apply_level_fit(recs: &mut Vec<GraphRec>, level: &str, href_prefix: &str) {
    let level = normalize_track_level(level);
    let destinations: &[(&str, &str)] = match level {
        "beginner" => &[
            ("Foundations Learn (7 Lessons)", "learn"),
            ("Foundations Track", "tracks/foundations?level=beginner"),
            ("Research Guides", "guides"),
        ],
        "advanced" => &[
            ("Advanced Factoring Track", "learn/advanced"),
            ("Compare Methods", "compare"),
            ("Research Missions", "missions"),
        ],
        _ => &[
            (
                "Factorization Track",
                "tracks/factorization?level=intermediate",
            ),
            ("Compare Methods", "compare"),
            ("Research Missions", "missions"),
        ],
    };
    let fit_reason = format!(
        "Level Fit ({}, +{})",
        track_level_label(level),
        WEIGHT_LEVEL_FIT
    );

    for (label, destination) in destinations {
        let href = format!("{href_prefix}{destination}");
        if let Some(rec) = recs.iter_mut().find(|rec| rec.href == href) {
            rec.score += WEIGHT_LEVEL_FIT;
            if !rec.reason.contains(&fit_reason) {
                rec.reason.push_str(" • ");
                rec.reason.push_str(&fit_reason);
            }
        } else {
            recs.push(GraphRec {
                score: WEIGHT_LEVEL_FIT,
                label: (*label).to_string(),
                href,
                reason: fit_reason.clone(),
            });
        }
    }
}

fn strip_level_fit_contribution(rec: &mut GraphRec, level: &str) -> bool {
    let marker = format!(
        "Level Fit ({}, +{})",
        track_level_label(level),
        WEIGHT_LEVEL_FIT
    );
    if rec.reason == marker {
        return true;
    }
    if rec.reason.contains(&marker) {
        rec.score = rec.score.saturating_sub(WEIGHT_LEVEL_FIT);
        rec.reason = rec
            .reason
            .replace(&format!(" • {marker}"), "")
            .replace(&format!(" · {marker}"), "");
    }
    false
}

fn recommend_for_record(res: &LookupResponse) -> Vec<GraphRec> {
    recommend_for_record_at_level(res, "intermediate")
}

fn recommend_for_record_at_level(res: &LookupResponse, level: &str) -> Vec<GraphRec> {
    let level = normalize_track_level(level);
    let n = res.record.n.as_str();
    let rec_methods: std::collections::HashSet<&str> = res
        .record
        .events
        .iter()
        .filter_map(|e| match e {
            RecordEvent::FactorDiscovered { method, .. } => Some(method.as_str()),
            _ => None,
        })
        .chain(res.record.history.iter().map(|h| h.method.as_str()))
        .collect();

    let mut recs: Vec<GraphRec> = Vec::new();
    let mut matched_topics: Vec<&'static str> = Vec::new();
    let mut rec_label = "";
    for col in COLLECTIONS {
        if let Some((lbl, _, _)) = col.entries.iter().find(|(_, en, _)| *en == n) {
            rec_label = lbl;
            break;
        }
    }
    let rec_path_set = record_paths(n, rec_label);
    let in_timeline = RECORD_ESSAYS.iter().any(|(sn, _, _)| *sn == n)
        || MISSIONS
            .iter()
            .any(|m| m.records.iter().any(|(_, mn)| *mn == n));

    for t in TOPIC_DEFS {
        let mut score = 0usize;
        let mut reasons: Vec<&str> = Vec::new();
        if t.records.iter().any(|(_, rn)| *rn == n) {
            score += WEIGHT_SHARED_TOPIC;
            reasons.push("Shared Topic (+5)");
        }
        if t.collections
            .iter()
            .any(|tc| res.collections.iter().any(|rc| rc == tc))
        {
            score += WEIGHT_SHARED_COLLECTION;
            reasons.push("Shared Collection (+4)");
        }
        if t.methods.iter().any(|tm| rec_methods.contains(tm)) {
            score += WEIGHT_SHARED_METHOD;
            reasons.push("Shared Method (+4)");
        }
        let suffix = format!("/{}", t.slug);
        if MISSIONS
            .iter()
            .any(|m| m.topics.iter().any(|(_, href)| href.ends_with(&suffix)))
        {
            score += WEIGHT_SHARED_MISSION;
            reasons.push("Referenced by Mission (+3)");
        }
        if RESEARCH_GUIDES
            .iter()
            .any(|g| g.concepts.iter().any(|(_, href)| href.ends_with(&suffix)))
        {
            score += WEIGHT_SHARED_GUIDE;
            reasons.push("Referenced by Guide (+3)");
        }
        if topic_paths(t.slug)
            .iter()
            .any(|tp| rec_path_set.contains(tp))
        {
            score += WEIGHT_SAME_PATH;
            reasons.push("Same Path (+2)");
        }
        if score > 0 {
            if t.records.len() >= 3 {
                score += WEIGHT_CENTRALITY;
                reasons.push("Graph Centrality (+1)");
            }
            matched_topics.push(t.slug);
            push_unique_rec(
                &mut recs,
                GraphRec {
                    score,
                    label: topic_pill_label(t.slug, t.title),
                    href: format!("topics/{}", t.slug),
                    reason: reasons.join(" • "),
                },
            );
        }
    }

    for g in RESEARCH_GUIDES {
        let mut score = 0usize;
        let mut reasons: Vec<&str> = Vec::new();
        if g.records.iter().any(|(_, rn, _)| *rn == n) {
            score += WEIGHT_SHARED_GUIDE;
            reasons.push("Mentioned in Guide (+3)");
        }
        if g.concepts.iter().any(|(_, href)| {
            res.collections
                .iter()
                .any(|c| href.ends_with(&format!("/{c}")))
                || matched_topics
                    .iter()
                    .any(|ts| href.ends_with(&format!("/{ts}")))
        }) {
            score += WEIGHT_SHARED_TOPIC;
            reasons.push("Shared Topic/Collection (+5)");
        }
        if in_timeline {
            score += WEIGHT_TIMELINE_PROXIMITY;
            reasons.push("Timeline Proximity (+2)");
        }
        if score > 0 {
            push_unique_rec(
                &mut recs,
                GraphRec {
                    score,
                    label: guide_pill_label(g.slug, g.title),
                    href: format!("guides/{}", g.slug),
                    reason: reasons.join(" • "),
                },
            );
        }
    }

    for c in COLLECTIONS {
        let mut score = 0usize;
        let mut reasons: Vec<&str> = Vec::new();
        if c.entries.iter().any(|(_, en, _)| *en == n)
            || res.collections.iter().any(|rc| rc == c.slug)
        {
            score += WEIGHT_SHARED_COLLECTION;
            reasons.push("Shared Collection (+4)");
        }
        if score > 0 {
            if in_timeline {
                score += WEIGHT_TIMELINE_PROXIMITY;
                reasons.push("Timeline Proximity (+2)");
            }
            if !rec_path_set.is_empty() {
                score += WEIGHT_SAME_PATH;
                reasons.push("Same Path (+2)");
            }
            if c.entries.len() >= 8 {
                score += WEIGHT_CENTRALITY;
                reasons.push("Graph Centrality (+1)");
            }
            push_unique_rec(
                &mut recs,
                GraphRec {
                    score,
                    label: collection_pill_label(c.slug, c.title),
                    href: format!("collections/{}", c.slug),
                    reason: reasons.join(" • "),
                },
            );
        }
    }

    for m in MISSIONS {
        let mut score = 0usize;
        let mut reasons: Vec<&str> = Vec::new();
        if m.records.iter().any(|(_, mn)| *mn == n) {
            score += WEIGHT_SHARED_MISSION + WEIGHT_CENTRALITY;
            reasons.push("Shared Mission (+3)");
            reasons.push("Anchor Record (+1)");
        }
        if m.topics.iter().any(|(_, href)| {
            matched_topics
                .iter()
                .any(|ts| href.ends_with(&format!("/{ts}")))
                || res
                    .collections
                    .iter()
                    .any(|c| href.ends_with(&format!("/{c}")))
        }) {
            score += WEIGHT_SHARED_TOPIC;
            reasons.push("Shared Topic (+5)");
        }
        if score > 0 {
            if in_timeline {
                score += WEIGHT_TIMELINE_PROXIMITY;
                reasons.push("Timeline Proximity (+2)");
            }
            if !rec_path_set.is_empty() {
                score += WEIGHT_SAME_PATH;
                reasons.push("Same Path (+2)");
            }
            push_unique_rec(
                &mut recs,
                GraphRec {
                    score,
                    label: mission_short_label(m),
                    href: format!("missions#{}", m.id),
                    reason: reasons.join(" • "),
                },
            );
        }
    }

    if rec_methods.contains("gnfs") || matched_topics.iter().any(|t| *t == "gnfs" || *t == "qs") {
        push_unique_rec(
            &mut recs,
            GraphRec {
                score: WEIGHT_SHARED_METHOD + WEIGHT_SAME_PATH,
                label: "Compare: QS vs GNFS".to_string(),
                href: "compare".to_string(),
                reason: "Shared Method (+4) • Same Path (+2)".to_string(),
            },
        );
    } else if rec_methods.contains("ecm")
        || rec_methods.contains("pm1")
        || matched_topics
            .iter()
            .any(|t| *t == "ecm" || *t == "pollard-p1")
    {
        push_unique_rec(
            &mut recs,
            GraphRec {
                score: WEIGHT_SHARED_METHOD + WEIGHT_SAME_PATH,
                label: "Compare: p - 1 vs ECM".to_string(),
                href: "compare".to_string(),
                reason: "Shared Method (+4) • Same Path (+2)".to_string(),
            },
        );
    }

    if in_timeline {
        push_unique_rec(
            &mut recs,
            GraphRec {
                score: WEIGHT_TIMELINE_PROXIMITY + WEIGHT_CENTRALITY,
                label: "Timeline Milestone".to_string(),
                href: "timeline".to_string(),
                reason: "Timeline Proximity (+2) • Milestone (+1)".to_string(),
            },
        );
    }

    if recs.is_empty()
        || matches!(
            res.record.status,
            Status::Composite | Status::CompositeFactored
        )
    {
        push_unique_rec(
            &mut recs,
            GraphRec {
                score: WEIGHT_SHARED_METHOD,
                label: "Algorithm Wizard".to_string(),
                href: "explore/which-algorithm".to_string(),
                reason: "Interactive Method Selection (+4)".to_string(),
            },
        );
    }

    recs.sort_by(|a, b| {
        std::cmp::Reverse(a.score)
            .cmp(&std::cmp::Reverse(b.score))
            .then_with(|| a.label.cmp(&b.label))
    });
    recs.truncate(7);
    apply_level_fit(&mut recs, level, "");
    recs.sort_by(|a, b| {
        std::cmp::Reverse(a.score)
            .cmp(&std::cmp::Reverse(b.score))
            .then_with(|| a.label.cmp(&b.label))
    });
    push_unique_rec(
        &mut recs,
        GraphRec {
            score: WEIGHT_CENTRALITY,
            label: "Knowledge Map".to_string(),
            href: "map".to_string(),
            reason: "Knowledge Graph Hub (+1)".to_string(),
        },
    );
    recs
}
fn recommend_for_topic_at_level(topic: &TopicDef, level: &str) -> Vec<GraphRec> {
    let level = normalize_track_level(level);
    let mut recs: Vec<GraphRec> = Vec::new();
    let topic_suffix = format!("/{}", topic.slug);

    for g in RESEARCH_GUIDES {
        let mut score = 0usize;
        if g.concepts
            .iter()
            .any(|(_, href)| href.ends_with(&topic_suffix))
        {
            score += 5;
        }
        if g.concepts.iter().any(|(_, href)| {
            topic
                .collections
                .iter()
                .any(|c| href.ends_with(&format!("/{c}")))
        }) {
            score += 3;
        }
        if g.records
            .iter()
            .any(|(_, rn, _)| topic.records.iter().any(|(_, trn)| trn == rn))
        {
            score += 2;
        }
        if score > 0 {
            push_unique_rec(
                &mut recs,
                GraphRec {
                    score,
                    label: guide_pill_label(g.slug, g.title),
                    href: format!("../guides/{}", g.slug),
                    reason: "matching research guide".to_string(),
                },
            );
        }
    }

    for m in MISSIONS {
        let mut score = 0usize;
        if m.topics
            .iter()
            .any(|(_, href)| href.ends_with(&topic_suffix))
        {
            score += 4;
        }
        if m.topics.iter().any(|(_, href)| {
            topic
                .collections
                .iter()
                .any(|c| href.ends_with(&format!("/{c}")))
        }) {
            score += 2;
        }
        if m.records
            .iter()
            .any(|(_, mn)| topic.records.iter().any(|(_, trn)| trn == mn))
        {
            score += 2;
        }
        if score > 0 {
            push_unique_rec(
                &mut recs,
                GraphRec {
                    score,
                    label: m.title.to_string(),
                    href: format!("../missions#{}", m.id),
                    reason: "shared topic or records".to_string(),
                },
            );
        }
    }

    for c_slug in topic.collections {
        if let Some(col) = COLLECTIONS.iter().find(|c| c.slug == *c_slug) {
            push_unique_rec(
                &mut recs,
                GraphRec {
                    score: 3,
                    label: collection_pill_label(col.slug, col.title),
                    href: format!("../collections/{}", col.slug),
                    reason: "linked collection".to_string(),
                },
            );
        }
    }

    recs.sort_by(|a, b| {
        std::cmp::Reverse(a.score)
            .cmp(&std::cmp::Reverse(b.score))
            .then_with(|| a.label.cmp(&b.label))
    });
    recs.truncate(5);

    for (label, href, reason) in [
        ("Compare Methods", "../compare", "side-by-side comparison"),
        (
            "Algorithm Wizard",
            "../explore/which-algorithm",
            "interactive selection",
        ),
        ("Timeline", "../timeline", "historical milestones"),
        ("Knowledge Map", "../map", "knowledge graph hub"),
    ] {
        push_unique_rec(
            &mut recs,
            GraphRec {
                score: 1,
                label: label.to_string(),
                href: href.to_string(),
                reason: reason.to_string(),
            },
        );
    }
    apply_level_fit(&mut recs, level, "../");
    recs.sort_by(|a, b| {
        std::cmp::Reverse(a.score)
            .cmp(&std::cmp::Reverse(b.score))
            .then_with(|| a.label.cmp(&b.label))
    });
    recs
}

fn recommend_for_mission_at_level(mission: &MissionDef, idx: usize, level: &str) -> Vec<GraphRec> {
    let level = normalize_track_level(level);
    let mut recs: Vec<GraphRec> = Vec::new();

    for g in RESEARCH_GUIDES {
        let mut score = 0usize;
        if g.concepts.iter().any(|(_, href)| {
            let tail = href.rsplit('/').next().unwrap_or("");
            mission
                .topics
                .iter()
                .any(|(_, mt)| mt.rsplit('/').next().unwrap_or("") == tail)
        }) {
            score += 4;
        }
        if g.records
            .iter()
            .any(|(_, rn, _)| mission.records.iter().any(|(_, mn)| mn == rn))
        {
            score += 3;
        }
        if score > 0 {
            push_unique_rec(
                &mut recs,
                GraphRec {
                    score,
                    label: guide_pill_label(g.slug, g.title),
                    href: format!("guides/{}", g.slug),
                    reason: "shared mission concepts or records".to_string(),
                },
            );
        }
    }

    for t in TOPIC_DEFS {
        let suffix = format!("/{}", t.slug);
        let mut score = 0usize;
        if mission
            .topics
            .iter()
            .any(|(_, href)| href.ends_with(&suffix))
        {
            score += 3;
        }
        if t.records
            .iter()
            .any(|(_, rn)| mission.records.iter().any(|(_, mn)| mn == rn))
        {
            score += 2;
        }
        if score > 0 {
            push_unique_rec(
                &mut recs,
                GraphRec {
                    score,
                    label: topic_pill_label(t.slug, t.title),
                    href: format!("topics/{}", t.slug),
                    reason: "related topic".to_string(),
                },
            );
        }
    }

    recs.sort_by(|a, b| {
        std::cmp::Reverse(a.score)
            .cmp(&std::cmp::Reverse(b.score))
            .then_with(|| a.label.cmp(&b.label))
    });
    recs.truncate(4);

    if let Some(next_m) = MISSIONS.get(idx + 1) {
        push_unique_rec(
            &mut recs,
            GraphRec {
                score: 10,
                label: format!("Next: {} ↓", mission_short_label(next_m)),
                href: format!("#{}", next_m.id),
                reason: "next mission in sequence".to_string(),
            },
        );
    } else {
        push_unique_rec(
            &mut recs,
            GraphRec {
                score: 10,
                label: "Guided Investigation ↓".to_string(),
                href: "#investigation-m127".to_string(),
                reason: "next investigation".to_string(),
            },
        );
    }
    push_unique_rec(
        &mut recs,
        GraphRec {
            score: 1,
            label: "Compare Methods".to_string(),
            href: "compare".to_string(),
            reason: "side-by-side comparison".to_string(),
        },
    );
    push_unique_rec(
        &mut recs,
        GraphRec {
            score: 1,
            label: "Knowledge Map".to_string(),
            href: "map".to_string(),
            reason: "knowledge graph hub".to_string(),
        },
    );
    apply_level_fit(&mut recs, level, "");
    recs.sort_by(|a, b| {
        std::cmp::Reverse(a.score)
            .cmp(&std::cmp::Reverse(b.score))
            .then_with(|| a.label.cmp(&b.label))
    });
    recs
}

struct TopicDef {
    slug: &'static str,
    title: &'static str,
    summary: &'static str,
    overview: &'static str,
    why_it_works: &'static str,
    when_succeeds: &'static str,
    when_fails: &'static str,
    complexity: &'static str,
    tradeoffs: &'static str,
    milestones: &'static str,
    further_reading: &'static str,
    history: &'static str,
    collections: &'static [&'static str],
    methods: &'static [&'static str],
    records: &'static [(&'static str, &'static str)],
}

const TOPIC_DEFS: &[TopicDef] = &[
    TopicDef {
        slug: "rsa",
        title: "RSA Challenge Numbers & Semiprimes",
        summary: "How products of two large primes anchor public-key cryptography and factoring benchmarks",
        overview: "An RSA modulus n = p * q is easy to construct from two large primes p and q, yet recovering p and q from n alone is believed to be computationally infeasible once n is sufficiently large.",
        why_it_works: "Balanced semiprimes keep both prime factors near sqrt(n) with non-smooth p - 1 and p + 1, forcing attackers out of algebraic/elliptic-curve methods into subexponential sieves.",
        when_succeeds: "MPQS cracked RSA-100 through RSA-129, and GNFS cracked RSA-130, RSA-140, RSA-150, and 512-bit RSA-155 via distributed sieving.",
        when_fails: "Modern 2048-bit+ RSA keys sit far beyond current GNFS linear-algebra and sieving budgets.",
        complexity: "Hardness scales subexponentially with modulus size n via L_n[1/3, (64/9)^(1/3)] for GNFS rather than with the smallest factor.",
        tradeoffs: "Serves as the benchmark progression showing exactly where MPQS (RSA-100..129) yields to GNFS (RSA-130..155).",
        milestones: "",
        further_reading: "",
        history: "In 1991 RSA Laboratories published the RSA Factoring Challenge. From RSA-100 (1991) and RSA-110 (1992) through RSA-120 (1993) and RSA-129 (1994) using MPQS, to RSA-130 (1996), RSA-140 (1999), RSA-150 (2004), and 512-bit RSA-155 (1999) using GNFS, these milestones drove decades of sieve engineering.",
        collections: &["rsa"],
        methods: &["qs", "mpqs", "gnfs"],
        records: &[
            ("RSA-100", "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139"),
            ("RSA-110", "35794234179725868774991807832568455403003778024228226193532908190484670252364677411513516111204504060317568667"),
            ("RSA-120", "227010481295437363334259960947493668895875336466084780038173258247009162675779735389791151574049166747880487470296548479"),
            ("RSA-129", "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541"),
            ("RSA-130", "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557"),
            ("RSA-140", "21290246318258757547497882016271517497806703963277216278233383215381949984056495911366573853021918316783107387995317230889569230873441936471"),
            ("RSA-150", "155089812478348440509606754370011861770654545830995430655466945774312632703463465954363335027577729025391453996787414027003501631772186840890795964683"),
            ("RSA-155", "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897"),
        ],
    },
    TopicDef {
        slug: "fermat",
        title: "Fermat Numbers",
        summary: "Double-exponential numbers F_k = 2^(2^k) + 1 and Euler's modular-divisor breakthrough",
        overview: "Fermat numbers grow extraordinarily quickly: F0 = 3 through F4 = 65537 are prime, while F5 = 4,294,967,297 already splits as 641 * 6,700,417.",
        why_it_works: "Every prime factor of F_k = 2^(2^k) + 1 must satisfy p = 1 (mod 2^(k+2)) for k >= 2, sharply restricting candidate divisors.",
        when_succeeds: "Modular divisor search, Pollard p - 1 (F6), CFRAC (F7), and ECM/NFS have factored F5 through F11 completely.",
        when_fails: "Double-exponential growth pushes F_k beyond direct factoring long before k = 20.",
        complexity: "Pepin's test decides F_k primality in O(2^k) modular squarings, while factoring F_k grows double-exponentially with k.",
        tradeoffs: "Small F_k are solved algebraically or with p - 1 / CFRAC; larger F_k rely on SNFS and massive ECM searches.",
        milestones: "",
        further_reading: "",
        history: "Pierre de Fermat conjectured in 1640 that all F_k are prime. Leonhard Euler disproved this in 1732 by showing any prime factor of F_k must have the form m * 2^(k+1) + 1, leading directly to 641 | F5.",
        collections: &["fermat", "cunningham"],
        methods: &["euler", "pm1", "cfrac"],
        records: &[
            ("F4", "65537"),
            ("F5", "4294967297"),
            ("F6", "18446744073709551617"),
            ("F7", "340282366920938463463374607431768211457"),
        ],
    },
    TopicDef {
        slug: "mersenne",
        title: "Mersenne Primes & Perfect Numbers",
        summary: "Numbers of the form M_p = 2^p - 1, Lucas-Lehmer primality testing, and even perfect numbers",
        overview: "By the Euclid-Euler theorem, every even perfect number has the form 2^(p-1)(2^p - 1) where 2^p - 1 is a Mersenne prime. Primality of M_p can be tested deterministically in O(p) modular squarings via Lucas-Lehmer.",
        why_it_works: "Lucas-Lehmer exploits the algebraic structure of Z[sqrt(3)] so testing 2^p - 1 takes only p - 2 squarings modulo M_p.",
        when_succeeds: "Certifies primality of million-digit Mersenne numbers in days; composite M_p have factors p_i = 1 (mod 2p).",
        when_fails: "Does not directly factor composite M_p; separate trial division, p - 1, or ECM is required to split composites like M67.",
        complexity: "Lucas-Lehmer runs in O(p) modular squarings, far faster than general primality proving for arbitrary integers of similar bit length.",
        tradeoffs: "Fastest prime-certifying family known, whereas factoring composite M_p still falls back to trial division, p - 1, ECM, or SNFS.",
        milestones: "",
        further_reading: "",
        history: "From Euler's proof of M31 in 1772 and Lucas's 1876 proof of M127 to Cole's 1903 factorization of M67 = 193,707,721 * 761,838,257,287, Mersenne numbers sit at the heart of prime discovery.",
        collections: &["mersenne"],
        methods: &["cole", "pollard_rho", "pm1"],
        records: &[
            ("M31", "2147483647"),
            ("M61", "2305843009213693951"),
            ("M67", "147573952589676412927"),
            ("M127", "170141183460469231731687303715884105727"),
        ],
    },
    TopicDef {
        slug: "cunningham",
        title: "Cunningham Project",
        summary: "Systematic factorizations of b^n +/- 1 across algebraic identities and partial cofactors",
        overview: "Factoring b^n +/- 1 combines algebraic splittings (cyclotomic polynomials, Aurifeuillean identities) with general-purpose algorithms such as trial division, ECM, Pollard p - 1, and sieves.",
        why_it_works: "Algebraic factorizations break b^n +/- 1 into smaller cyclotomic factors Phi_d(b), dramatically shrinking the remaining composite cofactors.",
        when_succeeds: "Tracks every lifecycle stage (C -> CF -> FF / P / PRP) as small factors are peeled off before tackling large cofactors.",
        when_fails: "High-degree primitive cofactors eventually require massive SNFS/GNFS runs.",
        complexity: "Algebraic splitting reduces exponent degree first, leaving cofactors whose difficulty depends on whether ECM or SNFS finishes them.",
        tradeoffs: "Exercises the complete pipeline—algebraic identities, trial division, p - 1, ECM, and SNFS—on a single family.",
        milestones: "",
        further_reading: "",
        history: "Started by Allan Cunningham and Herbert Woodall in 1925, the Cunningham tables remain one of the longest-running collaborative tables in computational number theory.",
        collections: &["cunningham", "fermat"],
        methods: &["trial_division", "pm1", "qs"],
        records: &[
            ("2^32 - 1", "4294967295"),
            ("2^61 - 1", "2305843009213693951"),
            ("2^64 + 1", "18446744073709551617"),
            ("2^89 - 1", "618970019642690137449562111"),
            ("2^96 + 1", "79228162514264337593543950337"),
            ("10^12 + 1", "1000000000001"),
        ],
    },
    TopicDef {
        slug: "qs",
        title: "Quadratic Sieve & MPQS",
        summary: "Kraitchik-Pomerance congruence of squares via smooth relations over a factor base",
        overview: "The Quadratic Sieve searches for values Q(x) = (x + ceil(sqrt(n)))^2 - n that factor completely over a bound-B prime factor base, then combines exponent vectors via GF(2) Gaussian elimination to obtain X^2 = Y^2 (mod n).",
        why_it_works: "Because Q(x) ≈ 2x * sqrt(n) is near sqrt(n) rather than n, candidate residues are far smaller and far more likely to be B-smooth than Dixon's random squares.",
        when_succeeds: "The fastest general-purpose algorithm for balanced composites from ~50 bits up to ~110-120 decimal digits (RSA-100 through RSA-129).",
        when_fails: "Above ~110-120 digits, Q(x) grows too large for smooth relation collection compared to GNFS's algebraic number-field norms.",
        complexity: "Runs in L_n[1/2, 1] = exp((1 + o(1)) * sqrt(ln n * ln ln n)) time, beating Dixon's method via polynomial sieving and log-subtraction.",
        tradeoffs: "Replaced Dixon's method and CFRAC in the 1980s, and remained king under ~110 digits until GNFS overtook it at RSA-130.",
        milestones: "",
        further_reading: "",
        history: "Invented by Carl Pomerance in 1981 and enhanced into MPQS, it was the workhorse behind RSA-100 through RSA-129 before the General Number Field Sieve took over above ~110-120 digits.",
        collections: &["rsa", "cunningham"],
        methods: &["qs", "mpqs"],
        records: &[
            ("10^12 + 1", "1000000000001"),
            ("RSA-100", "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139"),
            ("RSA-129", "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541"),
        ],
    },
    TopicDef {
        slug: "gnfs",
        title: "General Number Field Sieve (GNFS)",
        summary: "Asymptotically fastest classical factoring algorithm for integers above ~110 digits",
        overview: "GNFS generalizes the congruence-of-squares framework from Z to a ring of algebraic integers Z[theta] defined by a degree-d polynomial f(x) with root m (mod n).",
        why_it_works: "Pairwise sieving over (a, b) looks for smooth values on both the rational side (a - b*m) and the algebraic norm side N(a - b*theta), yielding L_n[1/3, c] subexponential complexity.",
        when_succeeds: "Dominates general-purpose factorization from ~110-120 digits onward, cracking RSA-130 (1996), RSA-140 (1999), RSA-150 (2004), and 512-bit RSA-155 (1999).",
        when_fails: "Polynomial selection, lattice sieving, and sparse GF(2) Block Lanczos linear algebra carry heavy overhead on numbers under ~100 digits, where MPQS or ECM wins.",
        complexity: "Achieves L_n[1/3, (64/9)^(1/3)] complexity by replacing integer smoothness with simultaneous smoothness in rational and algebraic number fields.",
        tradeoffs: "Beats QS/MPQS above roughly 110-120 digits, but its polynomial selection, lattice sieving, filtering, and sparse linear algebra make it overkill for smaller inputs.",
        milestones: "1990: Special Number Field Sieve factors F9 (2^512 + 1) -> 1993: General Number Field Sieve formalized -> 1996: RSA-130 overtakes MPQS -> 1999: RSA-140 & 512-bit RSA-155 fall -> 2004: RSA-150 factored.",
        further_reading: "Lenstra & Lenstra (eds.), The Development of the Number Field Sieve (Springer, 1993); Crandall & Pomerance, Prime Numbers: A Computational Perspective (Ch. 6).",
        history: "Developed by Pollard, Lenstra, Lenstra, Manasse, and Buhler in the early 1990s, GNFS took over the RSA Factoring Challenge starting with RSA-130 in 1996 and proved 512-bit RSA keys breakable with RSA-155 in 1999.",
        collections: &["rsa"],
        methods: &["gnfs"],
        records: &[
            ("RSA-130", "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557"),
            ("RSA-140", "21290246318258757547497882016271517497806703963277216278233383215381949984056495911366573853021918316783107387995317230889569230873441936471"),
            ("RSA-150", "155089812478348440509606754370011861770654545830995430655466945774312632703463465954363335027577729025391453996787414027003501631772186840890795964683"),
            ("RSA-155", "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897"),
        ],
    },
    TopicDef {
        slug: "ecm",
        title: "Lenstra Elliptic Curve Method (ECM)",
        summary: "Sub-exponential factorisation targeting small-to-medium prime factors using random curves",
        overview: "ECM replaces the fixed multiplicative group (Z/nZ)* of Pollard's p - 1 with random elliptic curves E(Z/nZ). If #E(F_p) happens to be B1-smooth for some prime factor p | n, scalar multiplication hits the point at infinity mod p and reveals p via gcd.",
        why_it_works: "By Hasse's theorem, #E(F_p) varies over [p + 1 - 2*sqrt(p), p + 1 + 2*sqrt(p)], giving each random curve an independent chance at a smooth group order.",
        when_succeeds: "Unmatched for finding 15-to-60-digit prime factors inside arbitrarily large composites (including 1000-digit Cunningham numbers).",
        when_fails: "Runtime depends on the smallest prime factor p; on balanced RSA moduli where p ≈ sqrt(n), MPQS or GNFS is asymptotically faster.",
        complexity: "Runs in L_p[1/2, sqrt(2)] time in the smallest prime factor p rather than n, making it output-sensitive to unbalanced factors.",
        tradeoffs: "Generalizes Pollard p - 1 by escaping fixed group order p - 1, and pairs with QS/GNFS by peeling medium prime factors before sieving.",
        milestones: "1985: Hendrik Lenstra introduces ECM -> 1987: Peter Montgomery develops twisted Edwards / Montgomery curves for fast scalar multiplication -> Stage 2 FFT continuation pushes ECM records past 80 digits.",
        further_reading: "H. W. Lenstra Jr., Factoring integers with elliptic curves (Annals of Mathematics, 1987); Zimmermann & Dodson, 20 Years of ECM.",
        history: "Introduced by Hendrik Lenstra in 1985, ECM remains the fastest known method for finding medium-sized prime factors (20-70 digits) inside much larger composites.",
        collections: &["rsa", "cunningham"],
        methods: &["ecm"],
        records: &[
            ("Lab-13d", "1000036000099"),
            ("CF-32d", "10000030000000000000000007000021"),
            ("M67", "147573952589676412927"),
        ],
    },
    TopicDef {
        slug: "pollard-p1",
        title: "Pollard's p - 1 Method",
        summary: "Exploiting smooth group orders p - 1 via modular exponentiation a^M mod n",
        overview: "If a prime factor p | n has B-smooth p - 1, then p - 1 divides M = lcm(1..B), so a^M = 1 (mod p) by Fermat's Little Theorem and gcd(a^M - 1, n) reveals p.",
        why_it_works: "Working modulo n computes a^M mod p simultaneously without knowing p; Stage 2 extends Stage 1 to catch one larger prime factor up to B2.",
        when_succeeds: "Splits numbers of any bit length instantaneously whenever p - 1 is B1-smooth (such as F6 = 2^64 + 1 and M29).",
        when_fails: "Fails completely when p - 1 has two large prime factors or a prime above B2, which is why safe primes resist p - 1.",
        complexity: "Cost is O(B * log B * log^2 n) modular operations, independent of p's digit length when p - 1 is B-smooth.",
        tradeoffs: "Fastest possible check for smooth p - 1, but superseded on general inputs by ECM (which tries multiple random group orders) and QS/GNFS.",
        milestones: "",
        further_reading: "",
        history: "Published by John Pollard in 1974, it inspired Lenstra's ECM and remains remarkably effective on numbers like F6 and Cunningham entries with smooth p - 1.",
        collections: &["fermat", "cunningham"],
        methods: &["pm1"],
        records: &[
            ("M29", "536870911"),
            ("F6", "18446744073709551617"),
        ],
    },
    TopicDef {
        slug: "pollard",
        title: "Pollard's Rho Algorithm",
        summary: "Birthday-paradox cycle detection for fast O(sqrt(p)) factor discovery in O(1) memory",
        overview: "Pollard's rho iterates a pseudo-random map x_{i+1} = x_i^2 + c (mod n) and detects collisions modulo an unknown prime factor p via Floyd's or Brent's cycle-finding.",
        why_it_works: "By the birthday paradox, two iterates collide modulo p after roughly sqrt(pi * p / 2) steps, making gcd(|x - y|, n) expose p long before colliding modulo n.",
        when_succeeds: "Ideal as a fast first-pass splitter for prime factors up to ~20-25 digits, using negligible memory.",
        when_fails: "Stalls on balanced semiprimes whose smallest prime factor exceeds ~25 digits, where O(sqrt(p)) iterations become prohibitive.",
        complexity: "Expected runtime is O(p^(1/2)) = O(n^(1/4)) modular multiplications in worst-case balanced semiprimes, with O(1) space.",
        tradeoffs: "Beats trial division dramatically on 10-to-20-digit factors, then hands off to SQUFOF, ECM, or QS once factors exceed ~25 digits.",
        milestones: "",
        further_reading: "",
        history: "Introduced by John Pollard in 1975 and refined by Richard Brent in 1980 with batched GCDs, Pollard's rho is a standard front-end stage in almost every factoring pipeline.",
        collections: &["rsa", "mersenne"],
        methods: &["pollard"],
        records: &[
            ("Lab-4d", "8051"),
            ("Lab-13d", "1000036000099"),
            ("M67", "147573952589676412927"),
        ],
    },
    TopicDef {
        slug: "squfof",
        title: "Shanks's Square Forms Factorization (SQUFOF)",
        summary: "Deterministic O(N^(1/4)) factoring via reduced binary quadratic forms",
        overview: "SQUFOF walks the principal cycle of indefinite binary quadratic forms of discriminant D = kN until it encounters a square form, takes an inverse square root, and walks backward to an ambiguous form that splits N.",
        why_it_works: "Reduced quadratic forms keep all intermediate coefficients bounded by 2*sqrt(kN), enabling fast single-precision arithmetic with zero factor base.",
        when_succeeds: "Blazingly fast for 35-to-62-bit composites and compact embedded/CLI factorizers with minimal memory.",
        when_fails: "Cannot factor perfect squares, may hit a trivial ambiguous form on a given multiplier k, and is outpaced by sieves above ~70 bits.",
        complexity: "Runs in deterministic O(N^(1/4)) steps with O(1) memory and tiny word-sized intermediate values.",
        tradeoffs: "Faster than Pollard Rho on balanced 45-to-62-bit semiprimes due to single-precision arithmetic, but replaced by QS/MPQS above ~65-75 bits.",
        milestones: "",
        further_reading: "",
        history: "Invented by Daniel Shanks in the 1970s (and popularized in Gower & Wagstaff's 2008 analysis), SQUFOF remains one of the fastest 64-bit factoring algorithms.",
        collections: &["rsa"],
        methods: &["squfof"],
        records: &[
            ("Lab-4d", "8051"),
            ("Lab-13d", "1000036000099"),
        ],
    },
    TopicDef {
        slug: "dixon",
        title: "Dixon's Random Squares Method",
        summary: "Foundational congruence-of-squares algorithm using random squares and GF(2) linear algebra",
        overview: "Dixon's method picks random x, tests whether x^2 mod n factors completely over a small prime factor base B, and solves a GF(2) matrix to combine smooth relations into X^2 = Y^2 (mod n).",
        why_it_works: "Every smooth relation x_i^2 ≡ prod p_j^{e_{i,j}} (mod n) becomes a binary parity vector; a GF(2) linear dependency yields an even-exponent product.",
        when_succeeds: "Teaches the exact linear-algebra-mod-2 paradigm behind QS and GNFS on 20-to-40-bit integers.",
        when_fails: "Random residues x^2 mod n have size O(n), making B-smoothness too rare beyond ~45 bits compared to Quadratic Sieve.",
        complexity: "Achieves rigorous L_n[1/2, sqrt(2)] subexponential complexity in theory, with high practical overhead from unguided random squaring.",
        tradeoffs: "Provided the theoretical template for congruence-of-squares factoring, then was immediately superseded in practice by Pomerance's Quadratic Sieve.",
        milestones: "",
        further_reading: "",
        history: "Published by John Dixon in 1981, it provided the first rigorous subexponential complexity proof for congruence-of-squares factoring and directly paved the way for Pomerance's Quadratic Sieve.",
        collections: &["rsa"],
        methods: &["dixon"],
        records: &[
            ("Lab-4d", "8051"),
            ("Lab-13d", "1000036000099"),
        ],
    },
];

struct CollectionDef {
    slug: &'static str,
    title: &'static str,
    description: &'static str,
    essay: &'static str,
    entries: &'static [(&'static str, &'static str, &'static str)],
}

const DID_YOU_KNOW: &[(&str, &str, &str)] = &[
    (
        "Cryptography",
        "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541",
        "RSA-129 was factored in 1994 by ~1,600 volunteers over 8 months using MPQS, revealing \"The Magic Words are Squeamish Ossifrage\".",
    ),
    (
        "Number Theory",
        "4294967297",
        "641 divides F5 = 2^32 + 1 — Leonhard Euler's 1732 counterexample to Pierre de Fermat's conjecture that all 2^(2^k) + 1 are prime.",
    ),
    (
        "Factorisation",
        "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139",
        "The Quadratic Sieve factored RSA-100 in 1991 and remained the fastest general-purpose algorithm for numbers under ~110 digits before NFS.",
    ),
    (
        "Primes",
        "170141183460469231731687303715884105727",
        "Mersenne primes 2^p - 1 correspond one-to-one with even perfect numbers 2^(p-1)(2^p - 1), a link known since Euclid and Euler.",
    ),
    (
        "Historical Milestones",
        "147573952589676412927",
        "In 1903, Frank Nelson Cole factored M67 = 2^67 - 1 silently on a chalkboard by multiplying 193,707,721 by 761,838,257,287.",
    ),
    (
        "Historical Milestones",
        "170141183460469231731687303715884105727",
        "M127 = 2^127 - 1, proved prime by Édouard Lucas in 1876, remained the largest known prime for 75 years until 1951.",
    ),
    (
        "Cryptography",
        "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557",
        "RSA-130 (1996) was the first RSA Challenge milestone factored using the General Number Field Sieve (GNFS), overtaking MPQS.",
    ),
    (
        "Cryptography",
        "155089812478348440509606754370011861770654545830995430655466945774312632703463465954363335027577729025391453996787414027003501631772186840890795964683",
        "RSA-150 (496 bits) was factored into two 75-digit primes in April 2004 using GNFS.",
    ),
    (
        "Cryptography",
        "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897",
        "RSA-155 (512 bits) was factored in August 1999 using GNFS, proving 512-bit RSA keys breakable in practice.",
    ),
    (
        "Factorisation",
        "340282366920938463463374607431768211457",
        "F7 = 2^128 + 1 was factored in 1970 by Michael Morrison and John Brillhart using the Continued Fraction Method (CFRAC).",
    ),
    (
        "Factorisation",
        "10000030000000000000000007000021",
        "Lenstra's Elliptic Curve Method (ECM) discovers medium-sized prime factors in time proportional to the smallest factor rather than the full integer.",
    ),
];

const RECORD_ESSAYS: &[(&str, &str, &str)] = &[
    (
        "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541",
        "RSA-129: The Distributed Internet Factorisation",
        "Published by Ron Rivest, Adi Shamir, and Leonard Adleman in Martin Gardner's August 1977 Scientific American column, RSA-129 was a 129-digit semiprime challenge whose ciphertext was famously estimated at the time to require thousands of years to break.\n\nIn 1994, Derek Atkins, Michael Graff, Arjen Lenstra, and Paul Leyland coordinated roughly 1,600 volunteers across the early Internet running the Multiple Polynomial Quadratic Sieve (MPQS) over eight months. Factoring RSA-129 into its 64- and 65-digit prime factors decrypted the hidden message \"The Magic Words are Squeamish Ossifrage\" and proved that collaborative distributed computation could outpace static key-size assumptions.",
    ),
    (
        "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139",
        "RSA-100: Opening the RSA Factoring Challenge",
        "RSA-100 was the smallest semiprime in the 1991 RSA Factoring Challenge, constructed as the product of two 50-digit primes to provide a realistic benchmark for general-purpose factoring engines.\n\nArjen Lenstra factored RSA-100 in April 1991 using the Multiple Polynomial Quadratic Sieve (MPQS). Its solution kicked off the modern progression from RSA-100 through RSA-110, RSA-120, and beyond, marking the transition from Quadratic Sieve dominance to the General Number Field Sieve.",
    ),
    (
        "4294967297",
        "F5 = 2^32 + 1: Euler's Counterexample",
        "Pierre de Fermat noticed that F0 = 3, F1 = 5, F2 = 17, F3 = 257, and F4 = 65537 are all prime, and conjectured in 1640 that every number of the form F_k = 2^(2^k) + 1 is prime.\n\nNearly a century later in 1732, Leonhard Euler proved that F5 = 4,294,967,297 is divisible by 641 (leaving the prime cofactor 6,700,417) by using modular arithmetic constraints on prime divisors of Fermat numbers. No Fermat number above F4 has ever been proven prime.",
    ),
    (
        "18446744073709551617",
        "F6 = 2^64 + 1: Double-Exponential Growth",
        "Because Fermat numbers grow as 2^(2^k) + 1, F6 jumps to 20 decimal digits—twice the digit length of F5—and F7 jumps to 39 digits.\n\nFortune Landry factored F6 in 1880 at age 82 into 274,177 × 67,280,421,310,721. Because its smaller factor is smooth-adjacent, F6 is a classic showcase for Pollard's p - 1 method and sits at the intersection of both the Fermat and Cunningham (2^64 + 1) collections.",
    ),
    (
        "170141183460469231731687303715884105727",
        "M127 = 2^127 - 1: The 75-Year Prime Record",
        "M127 is the 12th Mersenne prime (2^127 - 1), a 39-digit number whose primality was proved by Édouard Lucas in 1876 using the sequence test that later evolved into the deterministic Lucas-Lehmer test.\n\nM127 stood as the largest known prime for 75 years—the longest reign in modern mathematical history—and remains the largest prime ever proved without electronic computers.",
    ),
    (
        "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557",
        "RSA-130: Crossing Over to the Number Field Sieve",
        "Factored on April 10, 1996 by Arjen Lenstra and collaborators, RSA-130 (430 bits) marked a historic turning point in computational number theory.\n\nWhereas RSA-100 through RSA-129 had been solved with the Multiple Polynomial Quadratic Sieve (MPQS), RSA-130 was the first RSA Challenge milestone conquered by the General Number Field Sieve (GNFS), splitting into two 65-digit prime factors in roughly a fraction of the time MPQS would have required.",
    ),
    (
        "21290246318258757547497882016271517497806703963277216278233383215381949984056495911366573853021918316783107387995317230889569230873441936471",
        "RSA-140: Improved GNFS Polynomial Selection",
        "Factored on February 2, 1999 by Herman te Riele's team at CWI and collaborators, RSA-140 (463 bits) demonstrated how algebraic polynomial selection accelerates GNFS.\n\nUsing new polynomial-selection techniques by Brian Murphy and Peter Montgomery, the team reduced sieving effort dramatically and split RSA-140 into two 70-digit prime factors.",
    ),
    (
        "155089812478348440509606754370011861770654545830995430655466945774312632703463465954363335027577729025391453996787414027003501631772186840890795964683",
        "RSA-150: Pushing Toward 500 Bits",
        "Factored on April 16, 2004 by Kazumaro Aoki and collaborators, RSA-150 (496 bits) sits just shy of the 512-bit RSA-155 milestone.\n\nIts two 75-digit prime factors underscored how optimized lattice sieving and Block Lanczos linear algebra turned 500-bit RSA moduli into achievable targets.",
    ),
    (
        "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897",
        "RSA-155: Breaking the 512-Bit Barrier",
        "Factored on August 22, 1999 by Herman te Riele's team at CWI and an international collaboration using GNFS, RSA-155 was the first 512-bit RSA Challenge modulus broken.\n\nSplitting RSA-155 into two 78-digit primes accelerated the industry-wide migration away from 512-bit RSA certificates toward 1024-bit and 2048-bit keys.",
    ),
    (
        "340282366920938463463374607431768211457",
        "F7 = 2^128 + 1: Morrison, Brillhart, and CFRAC",
        "For decades after F6 fell in 1880, the 39-digit seventh Fermat number F7 = 2^128 + 1 resisted all known factoring techniques.\n\nIn 1970, Michael Morrison and John Brillhart factored F7 into 59,649,589,127,497,217 × 5,704,689,200,685,129,054,721 using the Continued Fraction Method (CFRAC) and GF(2) linear algebra—ushering in the modern era of subexponential congruence-of-squares factoring.",
    ),
    (
        "147573952589676412927",
        "M67 = 2^67 - 1: Cole's Silent 1903 Chalkboard Proof",
        "At the October 1903 meeting of the American Mathematical Society, Frank Nelson Cole walked to the chalkboard without speaking a word, computed 2^67 - 1 by hand, and then multiplied 193,707,721 × 761,838,257,287 to match it digit for digit.\n\nCole later admitted the computation took three years of Sundays. M67 remains one of the most famous human-powered factorizations in mathematical history.",
    ),
    (
        "10000030000000000000000007000021",
        "CF-32d: Medium-Factor Discovery with Lenstra ECM",
        "When an integer contains a 10-to-60-digit factor inside a much larger composite, Pollard Rho is too slow and Pollard p - 1 fails if p - 1 is not smooth.\n\nHendrik Lenstra's 1985 Elliptic Curve Method (ECM) solves this by sampling random elliptic curves mod n until one curve's group order #E(F_p) is smooth—turning medium-factor extraction into an output-sensitive triumph.",
    ),
];

const COLLECTIONS: &[CollectionDef] = &[
    CollectionDef {
        slug: "mersenne",
        title: "Mersenne Numbers (2^p - 1)",
        description: "Classic prime and composite Mersenne numbers",
        essay: "Mersenne numbers have the form M_p = 2^p - 1. When M_p is prime, p itself must be prime (though the converse fails at M11 = 2047 = 23 * 89). Because of the Lucas-Lehmer test and their connection to even perfect numbers, Mersenne primes have repeatedly held the record for the largest known prime.",
        entries: &[
            ("M11", "2047", "23 * 89 (smallest composite M_p, p prime)"),
            ("M13", "8191", "Prime"),
            ("M17", "131071", "Prime"),
            ("M19", "524287", "Prime"),
            ("M23", "8388607", "47 * 178481"),
            ("M29", "536870911", "233 * 1103 * 2089"),
            ("M31", "2147483647", "Euler's 8th Mersenne prime"),
            ("M61", "2305843009213693951", "9th Mersenne prime"),
            ("M67", "147573952589676412927", "Cole 1903: 193707721 * 761838257287"),
            ("M89", "618970019642690137449562111", "10th Mersenne prime"),
            ("M107", "162259276829213363391578010288127", "11th Mersenne prime"),
            ("M127", "170141183460469231731687303715884105727", "Lucas 1876: 39-digit Mersenne prime"),
        ],
    },
    CollectionDef {
        slug: "rsa",
        title: "RSA Challenge & Educational Semiprimes",
        description: "Historic RSA Factoring Challenge numbers and lab test semiprimes",
        essay: "The RSA Factoring Challenge published large semiprimes (products of two roughly equal-sized primes) to benchmark real-world integer factorization. From RSA-100 (1991) through RSA-129 (1994) with MPQS, and RSA-130 (1996) through 512-bit RSA-155 (1999) and RSA-150 (2004) with GNFS, these milestones chart the evolution of modern sieving.",
        entries: &[
            ("Lab-4d", "8051", "83 * 97 (Fermat demo)"),
            ("Lab-13d", "1000036000099", "1000003 * 1000033"),
            ("RSA-100", "1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139", "100-digit RSA Challenge semiprime (factored 1991)"),
            ("RSA-110", "35794234179725868774991807832568455403003778024228226193532908190484670252364677411513516111204504060317568667", "110-digit RSA Challenge semiprime (factored 1992)"),
            ("RSA-120", "227010481295437363334259960947493668895875336466084780038173258247009162675779735389791151574049166747880487470296548479", "120-digit RSA Challenge semiprime (factored 1993)"),
            ("RSA-129", "114381625757888867669235779976146612010218296721242362562561842935706935245733897830597123563958705058989075147599290026879543541", "129-digit RSA Challenge semiprime (factored 1994, MPQS)"),
            ("RSA-130", "1807082088687404805951656164405905566278102516769401349170127021450056662540244048387341127590812303371781887966563182013214880557", "130-digit RSA Challenge semiprime (factored 1996, GNFS)"),
            ("RSA-140", "21290246318258757547497882016271517497806703963277216278233383215381949984056495911366573853021918316783107387995317230889569230873441936471", "140-digit RSA Challenge semiprime (factored 1999, GNFS)"),
            ("RSA-150", "155089812478348440509606754370011861770654545830995430655466945774312632703463465954363335027577729025391453996787414027003501631772186840890795964683", "150-digit RSA Challenge semiprime (factored 2004, GNFS)"),
            ("RSA-155", "10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897", "155-digit (512-bit) RSA Challenge semiprime (factored 1999, GNFS)"),
        ],
    },
    CollectionDef {
        slug: "fermat",
        title: "Fermat Numbers (2^(2^k) + 1)",
        description: "First eight Fermat numbers F0 through F7",
        essay: "Fermat numbers F_k = 2^(2^k) + 1 were conjectured by Pierre de Fermat to all be prime. F0 through F4 are prime, but Euler proved F5 composite in 1732 by finding the factor 641, and no prime Fermat number above F4 = 65537 has ever been found.",
        entries: &[
            ("F0", "3", "Prime"),
            ("F1", "5", "Prime"),
            ("F2", "17", "Prime"),
            ("F3", "257", "Prime"),
            ("F4", "65537", "Largest known Fermat prime"),
            ("F5", "4294967297", "Euler 1732: 641 * 6700417"),
            ("F6", "18446744073709551617", "Landry 1880: 274177 * 67280421310721"),
            ("F7", "340282366920938463463374607431768211457", "Morrison & Brillhart 1970 (CFRAC)"),
        ],
    },
    CollectionDef {
        slug: "cunningham",
        title: "Cunningham Project Selections",
        description: "Selected b^n +/- 1 and related algebraic composites",
        essay: "The Cunningham Project tabulates prime factorizations of b^n +/- 1 for small bases b. Because algebraic identities split many entries partially while leaving large composite cofactors, Cunningham numbers naturally exercise every FactorDB status from P and PRP to CF and FF.",
        entries: &[
            ("2^32 - 1", "4294967295", "3 * 5 * 17 * 257 * 65537"),
            ("2^61 - 1", "2305843009213693951", "Proven Mersenne prime (P)"),
            ("2^64 + 1", "18446744073709551617", "F6 (FF: 274177 * 67280421310721)"),
            ("2^89 - 1", "618970019642690137449562111", "Probable Mersenne prime (PRP)"),
            ("2^96 + 1", "79228162514264337593543950337", "Algebraic + aurifeuillean factors"),
            ("10^12 + 1", "1000000000001", "73 * 137 * 99990001"),
            ("10^18 - 1", "999999999999999999", "Repunit R18 * 9"),
            ("10^25 + 7", "10000000000000000000000007", "26-digit composite cofactor"),
        ],
    },
];

struct ResearchWorkspaceDef {
    slug: &'static str,
    code: &'static str,
    title: &'static str,
    summary: &'static str,
    records: &'static [&'static str],
    beginner_records: &'static [&'static str],
    topics: &'static [&'static str],
    guides: &'static [&'static str],
    collections: &'static [&'static str],
    comparisons: &'static [WorkspaceComparisonDef],
    milestones: &'static [WorkspaceMilestoneDef],
    missions: &'static [&'static str],
}

struct WorkspaceComparisonDef {
    anchor: &'static str,
    title: &'static str,
    summary: &'static str,
}

struct WorkspaceMilestoneDef {
    year: &'static str,
    title: &'static str,
    record: &'static str,
}

struct RelatedWorkbench {
    workspace: &'static ResearchWorkspaceDef,
    score: usize,
    reason: String,
}

const WORKSPACES: &[ResearchWorkspaceDef] = &[
    ResearchWorkspaceDef {
        slug: "gnfs",
        code: "GNFS",
        title: "General Number Field Sieve",
        summary: "Follow the algorithm that crossed the RSA-130 threshold and carried the RSA challenge through 512 bits.",
        records: &["RSA-130", "RSA-140", "RSA-150", "RSA-155"],
        beginner_records: &["RSA-130"],
        topics: &["gnfs", "qs"],
        guides: &["gnfs"],
        collections: &["rsa"],
        comparisons: &[WorkspaceComparisonDef {
            anchor: "comparison-qs-vs-gnfs",
            title: "Quadratic Sieve vs General Number Field Sieve",
            summary: "Compare the crossover in scale, complexity, and engineering.",
        }],
        milestones: &[
            WorkspaceMilestoneDef {
                year: "1996",
                title: "RSA-130 marks the GNFS crossover",
                record: "RSA-130",
            },
            WorkspaceMilestoneDef {
                year: "1999",
                title: "RSA-140 and the 512-bit RSA-155",
                record: "RSA-155",
            },
            WorkspaceMilestoneDef {
                year: "2004",
                title: "RSA-150 is factored via GNFS",
                record: "RSA-150",
            },
        ],
        missions: &["mission-1"],
    },
    ResearchWorkspaceDef {
        slug: "ecm",
        code: "ECM",
        title: "Elliptic Curve Method",
        summary: "Study how varying elliptic-curve group orders make ECM effective at finding medium-sized factors.",
        records: &["CF-32d", "Lab-13d", "M67"],
        beginner_records: &["Lab-13d"],
        topics: &["ecm", "pollard-p1"],
        guides: &["ecm"],
        collections: &[],
        comparisons: &[WorkspaceComparisonDef {
            anchor: "comparison-pm1-vs-ecm",
            title: "Pollard p - 1 vs Lenstra ECM",
            summary: "See how random curve group orders escape the fixed p - 1 group.",
        }],
        milestones: &[
            WorkspaceMilestoneDef {
                year: "1974",
                title: "Pollard introduces the p - 1 method",
                record: "M29",
            },
            WorkspaceMilestoneDef {
                year: "1985",
                title: "Lenstra introduces ECM",
                record: "CF-32d",
            },
        ],
        missions: &["mission-2"],
    },
    ResearchWorkspaceDef {
        slug: "rsa",
        code: "RSA",
        title: "RSA Factoring Challenge",
        summary: "Trace the benchmark sequence from MPQS through GNFS using its records, methods, and milestone missions.",
        records: &["RSA-100", "RSA-129", "RSA-130", "RSA-140", "RSA-150", "RSA-155"],
        beginner_records: &["RSA-100"],
        topics: &["rsa", "gnfs", "qs"],
        guides: &["rsa", "gnfs"],
        collections: &["rsa"],
        comparisons: &[WorkspaceComparisonDef {
            anchor: "comparison-qs-vs-gnfs",
            title: "Quadratic Sieve vs General Number Field Sieve",
            summary: "Understand where the RSA challenge shifted from MPQS to GNFS.",
        }],
        milestones: &[
            WorkspaceMilestoneDef {
                year: "1991",
                title: "RSA-100 opens the RSA challenge",
                record: "RSA-100",
            },
            WorkspaceMilestoneDef {
                year: "1994",
                title: "RSA-129 and distributed MPQS",
                record: "RSA-129",
            },
            WorkspaceMilestoneDef {
                year: "1996",
                title: "RSA-130 marks the GNFS crossover",
                record: "RSA-130",
            },
            WorkspaceMilestoneDef {
                year: "1999",
                title: "RSA-140 and the 512-bit RSA-155",
                record: "RSA-155",
            },
            WorkspaceMilestoneDef {
                year: "2004",
                title: "RSA-150 is factored via GNFS",
                record: "RSA-150",
            },
        ],
        missions: &["mission-1"],
    },
    ResearchWorkspaceDef {
        slug: "fermat",
        code: "FERMAT",
        title: "Fermat Numbers",
        summary: "Follow the Fermat-number sequence from Euler's F5 factorization through F6 and F7.",
        records: &["F5", "F6", "F7"],
        beginner_records: &["F5"],
        topics: &["fermat", "pollard-p1", "ecm", "cunningham"],
        guides: &["ecm"],
        collections: &["fermat", "cunningham"],
        comparisons: &[WorkspaceComparisonDef {
            anchor: "comparison-pm1-vs-ecm",
            title: "Pollard p - 1 vs Lenstra ECM",
            summary: "Compare fixed-group smoothness on F6 with ECM's changing curve group orders.",
        }],
        milestones: &[
            WorkspaceMilestoneDef {
                year: "1732",
                title: "Euler factors F5",
                record: "F5",
            },
            WorkspaceMilestoneDef {
                year: "1880",
                title: "Landry factors F6",
                record: "F6",
            },
            WorkspaceMilestoneDef {
                year: "1970",
                title: "Morrison and Brillhart factor F7",
                record: "F7",
            },
        ],
        missions: &["mission-3"],
    },
    ResearchWorkspaceDef {
        slug: "mersenne",
        code: "MERSENNE",
        title: "Mersenne Primes",
        summary: "Connect Lucas-Lehmer prime proofs with the historic discovery and factorization of Mersenne numbers.",
        records: &["M31", "M61", "M67", "M127"],
        beginner_records: &["M31"],
        topics: &["mersenne", "pollard", "ecm"],
        guides: &["ecm"],
        collections: &["mersenne"],
        comparisons: &[WorkspaceComparisonDef {
            anchor: "comparison-pm1-vs-ecm",
            title: "Pollard p - 1 vs Lenstra ECM",
            summary: "Compare factor-finding strategies on composite Mersenne numbers.",
        }],
        milestones: &[
            WorkspaceMilestoneDef {
                year: "1876",
                title: "Lucas proves M127 prime",
                record: "M127",
            },
            WorkspaceMilestoneDef {
                year: "1903",
                title: "Cole factors M67",
                record: "M67",
            },
        ],
        missions: &["mission-2"],
    },
    ResearchWorkspaceDef {
        slug: "cunningham",
        code: "CUNNINGHAM",
        title: "Cunningham Project",
        summary: "Study b^n plus or minus 1 through algebraic splits, prime testing, and the FactorDB status lifecycle.",
        records: &[
            "2^32 - 1",
            "2^61 - 1",
            "2^64 + 1",
            "2^89 - 1",
            "2^96 + 1",
            "10^12 + 1",
            "M127",
        ],
        beginner_records: &["2^32 - 1", "2^61 - 1", "2^64 + 1"],
        topics: &["cunningham", "fermat", "pollard-p1", "ecm"],
        guides: &["ecm", "gnfs"],
        collections: &["cunningham", "fermat"],
        comparisons: &[
            WorkspaceComparisonDef {
                anchor: "comparison-pm1-vs-ecm",
                title: "Pollard p - 1 vs Lenstra ECM",
                summary: "See how changing group orders improve factor discovery.",
            },
            WorkspaceComparisonDef {
                anchor: "comparison-qs-vs-gnfs",
                title: "Quadratic Sieve vs General Number Field Sieve",
                summary: "Compare sieve choices after algebraic splitting leaves a hard cofactor.",
            },
        ],
        milestones: &[
            WorkspaceMilestoneDef {
                year: "1732",
                title: "Euler factors F5",
                record: "F5",
            },
            WorkspaceMilestoneDef {
                year: "1880",
                title: "Landry factors F6",
                record: "F6",
            },
            WorkspaceMilestoneDef {
                year: "1970",
                title: "Morrison and Brillhart factor F7",
                record: "F7",
            },
            WorkspaceMilestoneDef {
                year: "1974",
                title: "Pollard introduces the p - 1 method",
                record: "M29",
            },
        ],
        missions: &["mission-3"],
    },
];

struct TrackDef {
    slug: &'static str,
    code: &'static str,
    title: &'static str,
    summary: &'static str,
    audience: &'static str,
    default_level: &'static str,
    recommend_interest: &'static str,
    prerequisites: &'static [&'static str],
    prereq_tracks: &'static [&'static str],
    next_track: Option<&'static str>,
    topics: &'static [&'static str],
    records: &'static [&'static str],
    missions: &'static [&'static str],
    workspaces: &'static [&'static str],
}

const TRACKS: &[TrackDef] = &[
    TrackDef {
        slug: "foundations",
        code: "FND",
        title: "Foundations Track",
        summary: "Build intuition for primes, modular arithmetic, Pollard Rho, Dixon's random squares, Fermat numbers, and Mersenne proofs.",
        audience: "Entry-level number theory & FactorDB concepts",
        default_level: "beginner",
        recommend_interest: "primes",
        prerequisites: &[
            "None — open entry point for FactorDB and computational number theory.",
            "Basic familiarity with prime factorization and modular congruences (a ≡ b mod n).",
        ],
        prereq_tracks: &[],
        next_track: Some("factorization"),
        topics: &["pollard", "dixon", "squfof", "mersenne", "fermat"],
        records: &["Lab-4d", "M11", "F5", "M127"],
        missions: &["mission-3"],
        workspaces: &[],
    },
    TrackDef {
        slug: "factorization",
        code: "FAC",
        title: "Factorization Track",
        summary: "Master output-sensitive and subexponential factoring: Pollard p - 1, Lenstra ECM, SQUFOF, and Quadratic Sieve.",
        audience: "Intermediate algorithm selection & smoothness bounds",
        default_level: "intermediate",
        recommend_interest: "factorization",
        prerequisites: &[
            "Foundations Track (Pollard Rho, Dixon's congruence of squares, modular arithmetic).",
            "Understanding of B-smooth numbers and elliptic curve group operations mod n.",
        ],
        prereq_tracks: &["foundations"],
        next_track: Some("rsa-gnfs"),
        topics: &["pollard-p1", "ecm", "qs", "dixon", "squfof"],
        records: &["Lab-13d", "CF-32d", "F6", "F7", "M67"],
        missions: &["mission-2", "mission-3"],
        workspaces: &["ecm"],
    },
    TrackDef {
        slug: "rsa-gnfs",
        code: "RSA",
        title: "RSA & GNFS Track",
        summary: "Follow the RSA Factoring Challenge from MPQS benchmarks (RSA-100..129) across the 130-digit GNFS crossover to 512-bit RSA-155.",
        audience: "Advanced cryptanalysis & number field sieving",
        default_level: "advanced",
        recommend_interest: "cryptography",
        prerequisites: &[
            "Factorization Track (ECM vs sieves, Quadratic Sieve factor bases, GF(2) linear algebra).",
            "Comfort with subexponential complexity notation L_n[1/2, c] vs L_n[1/3, c].",
        ],
        prereq_tracks: &["factorization"],
        next_track: None,
        topics: &["rsa", "qs", "gnfs"],
        records: &["RSA-100", "RSA-129", "RSA-130", "RSA-140", "RSA-150", "RSA-155"],
        missions: &["mission-1"],
        workspaces: &["rsa", "gnfs"],
    },
];

fn normalize_track_level(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "beginner" => "beginner",
        "intermediate" => "intermediate",
        "advanced" => "advanced",
        _ => "intermediate",
    }
}

fn track_level_label(level: &str) -> &'static str {
    match level {
        "beginner" => "Beginner",
        "advanced" => "Advanced",
        _ => "Intermediate",
    }
}

fn topic_difficulty_rank(slug: &str) -> u8 {
    match slug {
        "pollard" | "mersenne" | "fermat" => 1,
        "dixon" | "squfof" | "pollard-p1" | "ecm" | "cunningham" => 2,
        "qs" | "rsa" => 3,
        "gnfs" => 4,
        _ => 2,
    }
}

fn record_difficulty_rank(label: &str) -> usize {
    match label {
        "Lab-4d" | "M11" | "M31" | "F5" | "2^32 - 1" => 1,
        "Lab-13d" | "M61" | "F6" | "10^12 + 1" => 2,
        "CF-32d" | "F7" | "M67" | "2^64 + 1" => 3,
        "M127" | "2^89 - 1" => 4,
        "2^96 + 1" => 5,
        _ => label
            .strip_prefix("RSA-")
            .and_then(|digits| digits.parse::<usize>().ok())
            .map(|digits| digits + 100)
            .unwrap_or(3),
    }
}

fn workspace_records_for_level(workspace: &ResearchWorkspaceDef, level: &str) -> Vec<&'static str> {
    let mut records = if level == "beginner" {
        workspace.beginner_records.to_vec()
    } else {
        workspace.records.to_vec()
    };
    if level == "advanced" {
        records.sort_by_key(|label| std::cmp::Reverse(record_difficulty_rank(label)));
    }
    records
}

fn workspace_topics_for_level(workspace: &ResearchWorkspaceDef, level: &str) -> Vec<&'static str> {
    let mut topics = workspace.topics.to_vec();
    if level == "beginner" {
        topics.truncate(1);
    } else if level == "advanced" {
        topics.sort_by_key(|slug| std::cmp::Reverse(topic_difficulty_rank(slug)));
    }
    topics
}

fn workbench_records_for_level(workspace: &ResearchWorkspaceDef, level: &str) -> Vec<&'static str> {
    if workspace.slug == "gnfs" && level == "beginner" {
        vec!["RSA-100"]
    } else {
        workspace_records_for_level(workspace, level)
    }
}

fn workbench_topics_for_level(workspace: &ResearchWorkspaceDef, level: &str) -> Vec<&'static str> {
    if workspace.slug == "gnfs" && level == "beginner" {
        vec!["rsa"]
    } else {
        workspace_topics_for_level(workspace, level)
    }
}

fn workbenches_for_topics(topics: &[&str]) -> Vec<&'static ResearchWorkspaceDef> {
    let mut workbenches: Vec<_> = WORKSPACES
        .iter()
        .filter(|workspace| workspace.topics.iter().any(|topic| topics.contains(topic)))
        .map(|workspace| {
            let shared_topics = workspace
                .topics
                .iter()
                .filter(|topic| topics.contains(topic))
                .count();
            (workspace, shared_topics)
        })
        .collect();
    workbenches.sort_by(|(workspace_a, count_a), (workspace_b, count_b)| {
        std::cmp::Reverse(count_a)
            .cmp(&std::cmp::Reverse(count_b))
            .then_with(|| workspace_a.title.cmp(workspace_b.title))
    });
    workbenches
        .into_iter()
        .map(|(workspace, _)| workspace)
        .collect()
}

fn workbenches_for_guide(guide_slug: &str) -> Vec<&'static ResearchWorkspaceDef> {
    WORKSPACES
        .iter()
        .filter(|workspace| workspace.guides.contains(&guide_slug))
        .collect()
}

fn workbenches_for_mission(mission_id: &str) -> Vec<&'static ResearchWorkspaceDef> {
    WORKSPACES
        .iter()
        .filter(|workspace| workspace.missions.contains(&mission_id))
        .collect()
}

fn workbenches_for_track(track: &TrackDef) -> Vec<&'static ResearchWorkspaceDef> {
    WORKSPACES
        .iter()
        .filter(|workspace| {
            track.workspaces.contains(&workspace.slug)
                || workspace
                    .topics
                    .iter()
                    .any(|topic| track.topics.contains(topic))
        })
        .collect()
}

fn workbench_links(
    workbenches: &[&ResearchWorkspaceDef],
    path_prefix: &str,
    level: &str,
) -> String {
    workbenches
        .iter()
        .map(|workspace| {
            let href = format!("{path_prefix}{}?level={level}", workspace.slug);
            format!(
                "<a class=\"pill\" href=\"{}\">{} Workbench</a>",
                html_escape(&href),
                html_escape(workspace.title)
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn build_workbench_network() -> Vec<Vec<RelatedWorkbench>> {
    let workspace_count = WORKSPACES.len();
    let mut base_relations = vec![vec![None; workspace_count]; workspace_count];

    for (source_index, source) in WORKSPACES.iter().enumerate() {
        for (destination_index, destination) in WORKSPACES.iter().enumerate().skip(source_index + 1)
        {
            let (score, reason) = workbench_relation_base(source, destination);
            if score > 0 {
                let relation = (score, reason);
                base_relations[source_index][destination_index] = Some(relation.clone());
                base_relations[destination_index][source_index] = Some(relation);
            }
        }
    }

    let degrees: Vec<_> = base_relations
        .iter()
        .map(|relations| {
            relations
                .iter()
                .filter(|relation| relation.is_some())
                .count()
        })
        .collect();
    let mut network: Vec<Vec<RelatedWorkbench>> =
        (0..workspace_count).map(|_| Vec::new()).collect();

    for (source_index, relations) in base_relations.iter().enumerate() {
        for (destination_index, relation) in relations.iter().enumerate() {
            if source_index == destination_index {
                continue;
            }
            let centrality_fit = degrees[source_index] >= 2 && degrees[destination_index] >= 2;
            let Some((mut score, mut reason)) = relation
                .clone()
                .or_else(|| centrality_fit.then(|| (0, String::new())))
            else {
                continue;
            };
            if centrality_fit {
                score += WEIGHT_WORKBENCH_CENTRALITY;
                if !reason.is_empty() {
                    reason.push_str(" • ");
                }
                reason.push_str("Graph Centrality (+2)");
            }
            network[source_index].push(RelatedWorkbench {
                workspace: &WORKSPACES[destination_index],
                score,
                reason,
            });
        }
        network[source_index].sort_by(|a, b| {
            std::cmp::Reverse(a.score)
                .cmp(&std::cmp::Reverse(b.score))
                .then_with(|| a.workspace.title.cmp(b.workspace.title))
        });
    }

    network
}

fn workbench_relation_base(
    source: &ResearchWorkspaceDef,
    destination: &ResearchWorkspaceDef,
) -> (usize, String) {
    let mut score = 0;
    let mut reasons = Vec::new();
    let shared_topics = source
        .topics
        .iter()
        .any(|topic| destination.topics.contains(topic));
    let shared_records: Vec<_> = source
        .records
        .iter()
        .copied()
        .filter(|record| destination.records.contains(record))
        .collect();
    let shared_collections = source
        .collections
        .iter()
        .any(|collection| destination.collections.contains(collection));
    let source_methods = workbench_methods(source);
    let destination_methods = workbench_methods(destination);
    let shared_methods = source_methods
        .iter()
        .any(|method| destination_methods.contains(method));

    if shared_topics {
        score += WEIGHT_SHARED_TOPIC;
        reasons.push("Shared Topic (+5)".to_string());
    }
    if !shared_records.is_empty() {
        score += WEIGHT_SHARED_RECORD;
        reasons.push(format!(
            "Shared Records (+4: {})",
            shared_records.join(", ")
        ));
    } else if shared_collections {
        score += WEIGHT_SHARED_COLLECTION;
        reasons.push("Shared Collection (+4)".to_string());
    }
    if !shared_topics && shared_methods {
        score += WEIGHT_SHARED_METHOD;
        reasons.push("Shared Method (+4)".to_string());
    }
    if source
        .guides
        .iter()
        .any(|guide| destination.guides.contains(guide))
    {
        score += WEIGHT_SHARED_GUIDE;
        reasons.push("Shared Guide (+3)".to_string());
    }
    if source
        .missions
        .iter()
        .any(|mission| destination.missions.contains(mission))
    {
        score += WEIGHT_SHARED_MISSION;
        reasons.push("Shared Mission (+3)".to_string());
    }

    if score == 0 && workbenches_share_path(source, destination) {
        score += WEIGHT_SAME_PATH;
        reasons.push("Shared Exploration Path (+2)".to_string());
    }

    (score, reasons.join(" • "))
}

fn workbench_methods(workspace: &ResearchWorkspaceDef) -> Vec<&'static str> {
    workspace
        .topics
        .iter()
        .filter_map(|slug| TOPIC_DEFS.iter().find(|topic| topic.slug == *slug))
        .flat_map(|topic| topic.methods.iter().copied())
        .collect()
}

fn workbenches_share_path(
    source: &ResearchWorkspaceDef,
    destination: &ResearchWorkspaceDef,
) -> bool {
    let source_paths: Vec<_> = source
        .topics
        .iter()
        .flat_map(|topic| topic_paths(topic).iter().copied())
        .collect();
    destination.topics.iter().any(|topic| {
        topic_paths(topic)
            .iter()
            .any(|path| source_paths.contains(path))
    })
}

fn render_related_workbench_rows(
    related_workbenches: &[RelatedWorkbench],
    path_prefix: &str,
    level: &str,
) -> String {
    related_workbenches
        .iter()
        .map(|related| {
            let href = format!(
                "{path_prefix}{}?level={level}",
                related.workspace.slug
            );
            format!(
                "<li><div><a href=\"{}\">{} Research Workbench</a><span class=\"workspace-score\">Score {}</span></div><p><strong>Why?</strong> {}</p></li>",
                html_escape(&href),
                html_escape(related.workspace.title),
                related.score,
                html_escape(&related.reason)
            )
        })
        .collect::<Vec<_>>()
        .join("")
}

fn render_top_connected_workbench_rows(network: &[Vec<RelatedWorkbench>], level: &str) -> String {
    let mut workbenches: Vec<_> = network
        .iter()
        .enumerate()
        .filter(|(index, _)| KNOWLEDGE_MAP_WORKBENCH_HUBS.contains(&WORKSPACES[*index].slug))
        .map(|(index, relationships)| {
            let network_score = relationships
                .iter()
                .map(|relationship| relationship.score)
                .sum::<usize>();
            (index, network_score)
        })
        .collect();
    workbenches.sort_by(|(index_a, score_a), (index_b, score_b)| {
        std::cmp::Reverse(score_a)
            .cmp(&std::cmp::Reverse(score_b))
            .then_with(|| WORKSPACES[*index_a].title.cmp(WORKSPACES[*index_b].title))
    });

    workbenches
        .into_iter()
        .take(3)
        .map(|(index, network_score)| {
            let workspace = &WORKSPACES[index];
            let relationships = &network[index];
            let strongest_links = relationships
                .iter()
                .take(2)
                .map(|relationship| {
                    format!(
                        "{} (score {})",
                        relationship.workspace.title, relationship.score
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let href = format!("workbench/{}?level={level}", workspace.slug);
            format!(
                "<li><div><a href=\"{}\">{} Research Workbench</a><span class=\"workspace-score\">Network score {network_score}</span></div><p>{} related dossiers. Strongest links: {}</p></li>",
                html_escape(&href),
                html_escape(workspace.title),
                relationships.len(),
                html_escape(&strongest_links)
            )
        })
        .collect::<Vec<_>>()
        .join("")
}

fn workbench_interest_topics(interest: &str) -> &'static [&'static str] {
    match interest {
        "factorization" => &["pollard", "pollard-p1", "ecm", "qs", "dixon", "squfof"],
        "primes" => &["mersenne"],
        "number-theory" => &["fermat", "cunningham", "dixon", "squfof"],
        _ => &["rsa", "gnfs"],
    }
}

fn workspace_milestone_limit(level: &str) -> usize {
    match level {
        "beginner" => 1,
        "advanced" => usize::MAX,
        _ => 2,
    }
}

fn render_level_form(action: &str, level: &str, label: &str) -> String {
    let active_level = normalize_track_level(level);
    let selected = |expected: &str| {
        if active_level == expected {
            " selected"
        } else {
            ""
        }
    };
    format!(
        "<form class=\"wizard-form\" method=\"get\" action=\"{}\" style=\"display:flex;gap:0.55rem;align-items:end;flex-wrap:wrap;\"><label><span class=\"label\">{}</span><select name=\"level\"><option value=\"beginner\"{}>Beginner</option><option value=\"intermediate\"{}>Intermediate</option><option value=\"advanced\"{}>Advanced</option></select></label><button type=\"submit\">Update</button></form>",
        html_escape(action),
        html_escape(label),
        selected("beginner"),
        selected("intermediate"),
        selected("advanced"),
    )
}

fn workspace_record_by_label(label: &str) -> Option<(&'static str, &'static str, &'static str)> {
    for collection in COLLECTIONS {
        if let Some((record_label, n, detail)) = collection
            .entries
            .iter()
            .find(|(record_label, _, _)| *record_label == label)
        {
            return Some((record_label, n, detail));
        }
    }
    for guide in RESEARCH_GUIDES {
        if let Some((record_label, n, detail)) = guide
            .records
            .iter()
            .find(|(record_label, _, _)| *record_label == label)
        {
            return Some((record_label, n, detail));
        }
    }
    for topic in TOPIC_DEFS {
        if let Some((record_label, n)) = topic
            .records
            .iter()
            .find(|(record_label, _)| *record_label == label)
        {
            return Some((record_label, n, topic.summary));
        }
    }
    for mission in MISSIONS {
        if let Some((record_label, n)) = mission
            .records
            .iter()
            .find(|(record_label, _)| *record_label == label)
        {
            return Some((record_label, n, mission.context));
        }
    }
    None
}

fn canonical_workspace_href(href: &str) -> String {
    let path = href.trim();
    if let Some(path) = path.strip_prefix("/factordb/") {
        format!("../{path}")
    } else if path == "/factordb" {
        "../factordb".to_string()
    } else if path.starts_with('#') {
        format!("../missions{path}")
    } else if path.starts_with('/') {
        path.to_string()
    } else {
        format!("../{}", path.strip_prefix("../").unwrap_or(path))
    }
}

fn push_workspace_rec(out: &mut Vec<GraphRec>, mut rec: GraphRec) {
    rec.href = canonical_workspace_href(&rec.href);
    if let Some(existing) = out.iter_mut().find(|existing| existing.href == rec.href) {
        existing.score = existing.score.saturating_add(rec.score);
        if !existing.reason.contains(&rec.reason) {
            existing.reason.push_str(" · ");
            existing.reason.push_str(&rec.reason);
        }
    } else {
        out.push(rec);
    }
}

fn select_level_fit_recommendations(recommendations: &[GraphRec], limit: usize) -> Vec<GraphRec> {
    let mut selected: Vec<GraphRec> = recommendations
        .iter()
        .filter(|rec| rec.reason.contains("Level Fit"))
        .take(limit)
        .cloned()
        .collect();
    for rec in recommendations
        .iter()
        .filter(|rec| !rec.reason.contains("Level Fit"))
        .take(limit.saturating_sub(selected.len()))
    {
        selected.push(rec.clone());
    }
    selected.sort_by(|a, b| {
        std::cmp::Reverse(a.score)
            .cmp(&std::cmp::Reverse(b.score))
            .then_with(|| a.label.cmp(&b.label))
    });
    selected
}

fn workspace_contains_href(workspace: &ResearchWorkspaceDef, href: &str) -> bool {
    workspace.records.iter().any(|label| {
        workspace_record_by_label(label).is_some_and(|(_, n, _)| href == format!("../{n}"))
    }) || workspace
        .topics
        .iter()
        .any(|slug| href == format!("../topics/{slug}"))
        || workspace
            .guides
            .iter()
            .any(|slug| href == format!("../guides/{slug}"))
        || workspace
            .collections
            .iter()
            .any(|slug| href == format!("../collections/{slug}"))
        || workspace
            .missions
            .iter()
            .any(|id| href == format!("../missions#{id}"))
        || (!workspace.comparisons.is_empty() && href.starts_with("../compare"))
        || (!workspace.milestones.is_empty() && href.starts_with("../timeline"))
}

enum ResolvedGraphNode {
    Workbench(&'static ResearchWorkspaceDef),
    Topic(&'static TopicDef),
    Method(String),
    Record {
        label: String,
        lookup: Box<LookupResponse>,
        detail: String,
    },
    Guide(&'static ResearchGuideDef),
    Mission {
        index: usize,
        mission: &'static MissionDef,
    },
    Track(&'static TrackDef),
}

struct GraphNodeMeta {
    title: String,
    summary: String,
    page_href: String,
    facts: Vec<String>,
}

#[derive(Clone)]
struct GraphConnection {
    score: usize,
    label: String,
    kind: &'static str,
    target_node_id: Option<String>,
    href: String,
    reason: String,
}

struct GraphTrailStep {
    node_id: Option<String>,
    kind: &'static str,
    label: String,
    href: String,
    note: String,
}

struct GraphResearchTrail {
    title: String,
    summary: String,
    steps: Vec<GraphTrailStep>,
    cta_href: String,
    cta_label: String,
}

impl ResolvedGraphNode {
    fn id(&self) -> String {
        match self {
            Self::Workbench(w) => format!("workbench:{}", w.slug),
            Self::Topic(t) => format!("topic:{}", t.slug),
            Self::Method(m) => format!("method:{m}"),
            Self::Record { lookup, .. } => format!("record:{}", lookup.record.n),
            Self::Guide(g) => format!("guide:{}", g.slug),
            Self::Mission { mission, .. } => format!("mission:{}", mission.id),
            Self::Track(tr) => format!("track:{}", tr.slug),
        }
    }

    fn kind_label(&self) -> &'static str {
        match self {
            Self::Workbench(_) => "Workbench",
            Self::Topic(_) => "Topic",
            Self::Method(_) => "Method",
            Self::Record { .. } => "Record",
            Self::Guide(_) => "Guide",
            Self::Mission { .. } => "Mission",
            Self::Track(_) => "Track",
        }
    }

    fn meta(&self, store: &FactorDbStore) -> GraphNodeMeta {
        match self {
            Self::Workbench(w) => GraphNodeMeta {
                title: format!("{} ({})", w.title, w.code),
                summary: w.summary.to_string(),
                page_href: format!("workbench/{}", w.slug),
                facts: vec![
                    format!("{} records", w.records.len()),
                    format!("{} topics", w.topics.len()),
                    format!("{} milestones", w.milestones.len()),
                ],
            },
            Self::Topic(t) => GraphNodeMeta {
                title: t.title.to_string(),
                summary: t.summary.to_string(),
                page_href: format!("topics/{}", t.slug),
                facts: vec![
                    format!("{} methods", t.methods.len()),
                    format!("{} records", t.records.len()),
                    format!("{} collections", t.collections.len()),
                ],
            },
            Self::Method(m) => {
                let topic_count = TOPIC_DEFS
                    .iter()
                    .filter(|t| t.methods.iter().any(|tm| tm.eq_ignore_ascii_case(m)))
                    .count();
                let discovery_count = store
                    .records
                    .read()
                    .map(|guard| {
                        guard
                            .values()
                            .filter(|rec| {
                                rec.events.iter().any(|ev| {
                                    matches!(
                                        ev,
                                        RecordEvent::FactorDiscovered { method, .. }
                                            if method.eq_ignore_ascii_case(m)
                                    )
                                }) || rec.history.iter().any(|h| h.method.eq_ignore_ascii_case(m))
                            })
                            .count()
                    })
                    .unwrap_or(0);
                GraphNodeMeta {
                    title: format!("Method: {m}"),
                    summary: format!(
                        "Factorization method referenced across {topic_count} topics and {discovery_count} stored FactorDB discoveries."
                    ),
                    page_href: format!("method/{m}"),
                    facts: vec![
                        format!("{topic_count} topics"),
                        format!("{discovery_count} discoveries"),
                    ],
                }
            }
            Self::Record {
                label,
                lookup,
                detail,
            } => {
                let title = if *label == lookup.record.n {
                    format!("Record {}", lookup.record.n)
                } else {
                    label.clone()
                };
                GraphNodeMeta {
                    title,
                    summary: detail.clone(),
                    page_href: lookup.record.n.clone(),
                    facts: vec![
                        format!("{} digits", lookup.record.digits),
                        format!("status {}", status_label(lookup.record.status)),
                        format!("{} collections", lookup.collections.len()),
                    ],
                }
            }
            Self::Guide(g) => GraphNodeMeta {
                title: g.title.to_string(),
                summary: g.start_here.to_string(),
                page_href: format!("guides/{}", g.slug),
                facts: vec![
                    format!("{} concepts", g.concepts.len()),
                    format!("{} records", g.records.len()),
                ],
            },
            Self::Mission { mission, .. } => GraphNodeMeta {
                title: mission.title.to_string(),
                summary: mission.context.to_string(),
                page_href: format!("missions#{}", mission.id),
                facts: vec![
                    mission.badge.to_string(),
                    format!("{} records", mission.records.len()),
                ],
            },
            Self::Track(tr) => GraphNodeMeta {
                title: format!("{} ({})", tr.title, tr.code),
                summary: tr.summary.to_string(),
                page_href: format!("tracks/{}", tr.slug),
                facts: vec![
                    format!("Default {}", track_level_label(tr.default_level)),
                    format!("{} topics", tr.topics.len()),
                    format!("{} records", tr.records.len()),
                ],
            },
        }
    }
}

#[derive(Clone)]
struct GraphPathHop {
    to_id: String,
    to_kind: &'static str,
    to_label: String,
    to_href: String,
    score: usize,
    reason: String,
}

struct GraphPathSolution {
    total_score: usize,
    hops: Vec<GraphPathHop>,
}

fn hop_tie_key(hops: &[GraphPathHop]) -> Vec<(&str, &str)> {
    hops.iter()
        .map(|h| (h.to_label.as_str(), h.to_id.as_str()))
        .collect()
}

fn render_level_select_options(active_level: &str) -> String {
    let level_opt = |value: &str, label: &str| {
        let sel = if value == active_level {
            " selected"
        } else {
            ""
        };
        format!("<option value=\"{value}\"{sel}>{label}</option>")
    };
    format!(
        "{}{}{}",
        level_opt("beginner", "Beginner"),
        level_opt("intermediate", "Intermediate"),
        level_opt("advanced", "Advanced"),
    )
}

fn graph_page_href(raw_href: &str, active_level: &str) -> String {
    graph_page_href_with_prefix(raw_href, active_level, "")
}

fn graph_page_href_with_prefix(raw_href: &str, active_level: &str, prefix: &str) -> String {
    let trimmed = raw_href.trim();
    let stripped = trimmed
        .strip_prefix("/factordb/")
        .or_else(|| trimmed.strip_prefix("../"))
        .unwrap_or(trimmed);
    let normalized = if stripped.starts_with('#') {
        format!("missions{stripped}")
    } else if stripped == "/factordb" {
        "../factordb".to_string()
    } else {
        stripped.to_string()
    };

    let (base, frag) = match normalized.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (normalized.as_str(), None),
    };
    let (path, existing_query) = match base.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (base, None),
    };

    let level_aware = path == "map"
        || path == "missions"
        || path == "workspaces"
        || path == "tracks"
        || path == "graph"
        || path == "graph/path"
        || path == "explore/recommend"
        || path == "explore/journey"
        || path.starts_with("workbench/")
        || path.starts_with("workspaces/")
        || path.starts_with("tracks/")
        || path.starts_with("topics/")
        || (!path.is_empty() && path.bytes().all(|b| b.is_ascii_digit()));

    let query = match existing_query {
        Some(q) => {
            if level_aware
                && !q
                    .split('&')
                    .any(|kv| kv.starts_with("level=") || kv.starts_with("difficulty="))
            {
                Some(format!("{q}&level={active_level}"))
            } else {
                Some(q.to_string())
            }
        }
        None => {
            if level_aware {
                Some(format!("level={active_level}"))
            } else {
                None
            }
        }
    };

    let mut out = if path.starts_with("../") {
        format!("{prefix}{path}")
    } else if path.starts_with('/') {
        path.to_string()
    } else {
        format!("{prefix}{path}")
    };
    if let Some(q) = query {
        out.push('?');
        out.push_str(&q);
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

fn graph_node_id_from_href(href: &str) -> Option<String> {
    let no_frag = href.split('#').next().unwrap_or("");
    let no_query = no_frag.split('?').next().unwrap_or("");
    let path = no_query
        .strip_prefix("/factordb/")
        .or_else(|| no_query.strip_prefix("../"))
        .unwrap_or(no_query);

    if let Some(slug) = path
        .strip_prefix("workbench/")
        .or_else(|| path.strip_prefix("workspaces/"))
    {
        if WORKSPACES.iter().any(|w| w.slug == slug) {
            return Some(format!("workbench:{slug}"));
        }
    }
    if let Some(slug) = path.strip_prefix("topics/") {
        if TOPIC_DEFS.iter().any(|t| t.slug == slug) {
            return Some(format!("topic:{slug}"));
        }
    }
    if let Some(method) = path.strip_prefix("method/") {
        if !method.is_empty() {
            return Some(format!("method:{method}"));
        }
    }
    if let Some(slug) = path.strip_prefix("guides/") {
        if RESEARCH_GUIDES.iter().any(|g| g.slug == slug) {
            return Some(format!("guide:{slug}"));
        }
    }
    if let Some(slug) = path.strip_prefix("tracks/") {
        if TRACKS.iter().any(|tr| tr.slug == slug) {
            return Some(format!("track:{slug}"));
        }
    }
    if path == "missions" || path.is_empty() {
        if let Some(frag) = href.split('#').nth(1) {
            if MISSIONS.iter().any(|m| m.id == frag) {
                return Some(format!("mission:{frag}"));
            }
        }
    }
    if !path.is_empty() && path.bytes().all(|b| b.is_ascii_digit()) {
        return Some(format!("record:{path}"));
    }
    None
}

fn graph_category_from_id(id: &str) -> &str {
    id.split_once(':').map(|(k, _)| k).unwrap_or("node")
}

fn graph_category_rank(category: &str) -> usize {
    match category {
        "workbench" => 0,
        "topic" => 1,
        "method" => 2,
        "record" => 3,
        "guide" => 4,
        "mission" => 5,
        "track" => 6,
        _ => 7,
    }
}

fn normalize_graph_category_filter(raw: Option<&str>) -> Result<Option<String>, MathError> {
    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let normalized = match trimmed.to_ascii_lowercase().as_str() {
        "all" => return Ok(None),
        "workbench" | "workbenches" | "workspace" | "workspaces" => "workbench",
        "topic" | "topics" => "topic",
        "method" | "methods" => "method",
        "record" | "records" => "record",
        "guide" | "guides" => "guide",
        "mission" | "missions" => "mission",
        "track" | "tracks" => "track",
        _ => {
            return Err(MathError(
                StatusCode::BAD_REQUEST,
                "Unknown graph category; expected workbench, topic, method, record, guide, mission, track, or all",
            ));
        }
    };
    Ok(Some(normalized.to_string()))
}

fn graph_kind_from_node_id(id: &str) -> &'static str {
    match id.split_once(':').map(|(k, _)| k) {
        Some("workbench") => "Workbench",
        Some("topic") => "Topic",
        Some("method") => "Method",
        Some("record") => "Record",
        Some("guide") => "Guide",
        Some("mission") => "Mission",
        Some("track") => "Track",
        _ => "Explore",
    }
}

fn graph_kind_from_href(href: &str) -> &'static str {
    let base = href.split('#').next().unwrap_or("");
    let path = base.split('?').next().unwrap_or("");
    if path.starts_with("collections") {
        "Collection"
    } else if path.starts_with("compare") {
        "Compare"
    } else if path.starts_with("timeline") {
        "Timeline"
    } else if path.starts_with("learn") {
        "Curriculum"
    } else if path.starts_with("explore") {
        "Tool"
    } else if path == "map" || path == "paths" || path == "missions" || path == "guides" {
        "Hub"
    } else {
        "Explore"
    }
}

fn push_graph_connection(out: &mut Vec<GraphConnection>, conn: GraphConnection) {
    let same_target = |existing: &GraphConnection| -> bool {
        if let (Some(a), Some(b)) = (&existing.target_node_id, &conn.target_node_id) {
            return a == b;
        }
        existing.href == conn.href
    };
    if let Some(existing) = out.iter_mut().find(|e| same_target(e)) {
        if conn.score > existing.score {
            let mut merged_reason = conn.reason.clone();
            if !existing.reason.is_empty() && !merged_reason.contains(&existing.reason) {
                merged_reason.push_str(" · ");
                merged_reason.push_str(&existing.reason);
            }
            *existing = conn;
            existing.reason = merged_reason;
        } else if !conn.reason.is_empty() && !existing.reason.contains(&conn.reason) {
            existing.reason.push_str(" · ");
            existing.reason.push_str(&conn.reason);
        }
    } else {
        out.push(conn);
    }
}

fn svg_truncate(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let keep = max_chars.saturating_sub(3);
    let prefix: String = trimmed.chars().take(keep).collect();
    format!("{prefix}...")
}

fn render_graph_neighborhood_svg(
    active_kind: &str,
    active_title: &str,
    connections: &[GraphConnection],
    active_level: &str,
) -> String {
    let neighbors: Vec<&GraphConnection> = connections.iter().take(8).collect();
    let count = neighbors.len();
    let cx = 420.0_f64;
    let cy = 220.0_f64;
    let max_score = neighbors.iter().map(|c| c.score).max().unwrap_or(1).max(1);

    let mut edges_svg = String::new();
    let mut nodes_svg = String::new();

    for (idx, conn) in neighbors.iter().enumerate() {
        let theta = -std::f64::consts::FRAC_PI_2
            + (2.0 * std::f64::consts::PI * (idx as f64) / (count.max(1) as f64));
        let nx = (cx + 295.0 * theta.cos()).clamp(92.0, 748.0);
        let ny = (cy + 150.0 * theta.sin()).clamp(42.0, 398.0);
        let mx = cx + (nx - cx) * 0.54;
        let my = cy + (ny - cy) * 0.54;

        let stroke_w = 1.4 + (conn.score as f64 / max_score as f64) * 2.1;
        let edge_stroke = if idx < 3 {
            "var(--accent)"
        } else {
            "var(--border)"
        };
        let edge_opacity = if idx < 3 { "0.85" } else { "0.95" };
        edges_svg.push_str(&format!(
            "<line x1=\"{cx:.1}\" y1=\"{cy:.1}\" x2=\"{nx:.1}\" y2=\"{ny:.1}\" stroke=\"{edge_stroke}\" stroke-width=\"{stroke_w:.1}\" stroke-opacity=\"{edge_opacity}\" />",
        ));
        edges_svg.push_str(&format!(
            "<g aria-hidden=\"true\"><rect x=\"{:.1}\" y=\"{:.1}\" width=\"44\" height=\"18\" rx=\"9\" class=\"graph-svg-score-pill\" /><text x=\"{mx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" class=\"graph-svg-score-text\">{} pts</text></g>",
            mx - 22.0,
            my - 9.0,
            my + 3.5,
            conn.score,
        ));

        let link_href = conn.target_node_id.as_ref().map_or_else(
            || conn.href.clone(),
            |id| format!("graph?node={id}&level={active_level}"),
        );
        let tooltip = format!(
            "{} ({}) — Score {} pts: {}",
            conn.label, conn.kind, conn.score, conn.reason
        );
        let sub_text = format!("{} · {} pts", conn.kind, conn.score);
        let label_text = svg_truncate(&conn.label, 21);

        nodes_svg.push_str(&format!(
            "<a class=\"graph-svg-link\" href=\"{}\">\
<title>{}</title>\
<rect x=\"{:.1}\" y=\"{:.1}\" width=\"164\" height=\"52\" rx=\"10\" class=\"graph-svg-node\" />\
<text x=\"{nx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" class=\"graph-svg-meta\">{}</text>\
<text x=\"{nx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" class=\"graph-svg-title\">{}</text>\
</a>",
            html_escape(&link_href),
            html_escape(&tooltip),
            nx - 82.0,
            ny - 26.0,
            ny - 5.0,
            html_escape(&sub_text),
            ny + 13.0,
            html_escape(&label_text),
        ));
    }

    let center_label = svg_truncate(active_title, 24);
    let center_sub = format!("{active_kind} · Active");
    let svg_title = format!("{active_title} neighborhood graph");
    let svg_desc = format!(
        "Graph centered on {active_title} ({active_kind}) showing {count} highest-scoring connected nodes."
    );

    format!(
        "<svg class=\"graph-svg\" viewBox=\"0 0 840 440\" role=\"img\" aria-labelledby=\"graph-svg-title graph-svg-desc\">\
<title id=\"graph-svg-title\">{}</title>\
<desc id=\"graph-svg-desc\">{}</desc>\
{edges_svg}\
{nodes_svg}\
<g>\
<title>{} ({})</title>\
<rect x=\"{:.1}\" y=\"{:.1}\" width=\"192\" height=\"64\" rx=\"12\" class=\"graph-svg-node-center\" />\
<text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" class=\"graph-svg-meta\">{}</text>\
<text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" class=\"graph-svg-title\">{}</text>\
</g>\
</svg>",
        html_escape(&svg_title),
        html_escape(&svg_desc),
        html_escape(active_title),
        html_escape(active_kind),
        cx - 96.0,
        cy - 32.0,
        cy - 7.0,
        html_escape(&center_sub),
        cy + 14.0,
        html_escape(&center_label),
    )
}

fn render_graph_path_svg(
    start_id: &str,
    start_kind: &str,
    start_title: &str,
    hops: &[GraphPathHop],
    active_level: &str,
    total_score: usize,
) -> String {
    let mut nodes: Vec<(String, &str, String)> =
        vec![(start_id.to_string(), start_kind, start_title.to_string())];
    for hop in hops {
        nodes.push((hop.to_id.clone(), hop.to_kind, hop.to_label.clone()));
    }

    let count = nodes.len();
    let coords: Vec<(f64, f64)> = (0..count)
        .map(|i| {
            let x = if count == 1 {
                420.0
            } else {
                95.0 + 650.0 * (i as f64) / ((count - 1) as f64)
            };
            let y = if count <= 3 {
                130.0
            } else if i % 2 == 0 {
                92.0
            } else {
                168.0
            };
            (x, y)
        })
        .collect();

    let mut edges_svg = String::new();
    for (idx, hop) in hops.iter().enumerate() {
        let (x1, y1) = coords[idx];
        let (x2, y2) = coords[idx + 1];
        let dx = x2 - x1;
        let dy = y2 - y1;
        let dist = (dx * dx + dy * dy).sqrt().max(1.0);
        let ux = dx / dist;
        let uy = dy / dist;
        let tx = if ux.abs() > 1e-6 {
            78.0 / ux.abs()
        } else {
            f64::INFINITY
        };
        let ty = if uy.abs() > 1e-6 {
            26.0 / uy.abs()
        } else {
            f64::INFINITY
        };
        let t_border = tx.min(ty);
        let sx = x1 + ux * t_border;
        let sy = y1 + uy * t_border;
        let ex = x2 - ux * (t_border + 6.0);
        let ey = y2 - uy * (t_border + 6.0);
        let mx = (sx + ex) / 2.0;
        let my = (sy + ey) / 2.0;

        edges_svg.push_str(&format!(
            "<line x1=\"{sx:.1}\" y1=\"{sy:.1}\" x2=\"{ex:.1}\" y2=\"{ey:.1}\" class=\"graph-svg-path-edge\" marker-end=\"url(#graph-path-arrow)\" />",
        ));
        edges_svg.push_str(&format!(
            "<g aria-hidden=\"true\"><rect x=\"{:.1}\" y=\"{:.1}\" width=\"48\" height=\"18\" rx=\"9\" class=\"graph-svg-score-pill\" /><text x=\"{mx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" class=\"graph-svg-score-text\">+{} pts</text></g>",
            mx - 24.0,
            my - 9.0,
            my + 3.5,
            hop.score,
        ));
    }

    let mut nodes_svg = String::new();
    for (idx, (id, kind, title)) in nodes.iter().enumerate() {
        let (nx, ny) = coords[idx];
        let rect_cls = if idx == 0 || idx + 1 == count {
            "graph-svg-node-center"
        } else {
            "graph-svg-node-highlight"
        };
        let sub = format!("{}. {}", idx + 1, kind);
        let short_label = svg_truncate(title, 19);
        nodes_svg.push_str(&format!(
            "<a class=\"graph-svg-link\" href=\"../graph?node={}&amp;level={}\">\
<title>{} ({}) — Inspect in Graph</title>\
<rect x=\"{:.1}\" y=\"{:.1}\" width=\"156\" height=\"52\" rx=\"10\" class=\"{rect_cls}\" />\
<text x=\"{nx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" class=\"graph-svg-meta\">{}</text>\
<text x=\"{nx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" class=\"graph-svg-title\">{}</text>\
</a>",
            html_escape(id),
            html_escape(active_level),
            html_escape(title),
            html_escape(kind),
            nx - 78.0,
            ny - 26.0,
            ny - 5.0,
            html_escape(&sub),
            ny + 13.0,
            html_escape(&short_label),
        ));
    }

    let end_title = nodes
        .last()
        .map(|(_, _, t)| t.as_str())
        .unwrap_or(start_title);
    let svg_title = format!("Highlighted research path from {start_title} to {end_title}");
    let svg_desc = format!(
        "Shortest highest-weighted route across {} hops (total score {total_score} pts).",
        hops.len()
    );

    format!(
        "<svg class=\"graph-svg\" viewBox=\"0 0 840 260\" role=\"img\" aria-labelledby=\"path-svg-title path-svg-desc\">\
<title id=\"path-svg-title\">{}</title>\
<desc id=\"path-svg-desc\">{}</desc>\
<defs><marker id=\"graph-path-arrow\" viewBox=\"0 0 10 10\" refX=\"8\" refY=\"5\" markerWidth=\"6\" markerHeight=\"6\" orient=\"auto-start-reverse\"><path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"var(--accent)\" /></marker></defs>\
{nodes_svg}\
{edges_svg}\
</svg>",
        html_escape(&svg_title),
        html_escape(&svg_desc),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personalized_journeys_match_interest_depth_and_graph_links() {
        let store = FactorDbStore::new(None, 100);
        let crypto = store.render_explore_journey_html("cryptography", "deep", "intermediate");
        let crypto_stops = [
            "Foundations Track",
            "RSA Topic",
            "RSA Collection",
            "RSA-100",
            "Mission: RSA-140",
            "GNFS Topic",
            "Compare: QS vs GNFS",
            "RSA-155",
            "Knowledge Map",
        ];
        let crypto_route = crypto
            .split("<ol class=\"journey-steps\">")
            .nth(1)
            .and_then(|route| route.split("</ol>").next())
            .expect("journey route list should be rendered");
        let mut previous_position = 0;
        for stop in crypto_stops {
            let position = crypto_route
                .find(stop)
                .unwrap_or_else(|| panic!("missing {stop}"));
            assert!(
                position >= previous_position,
                "journey out of order at {stop}"
            );
            previous_position = position;
        }
        assert_eq!(crypto.matches("class=\"journey-step\"").count(), 9);
        assert!(crypto.contains("2+ hours"));
        assert!(crypto
            .contains("journey?interest=cryptography&amp;depth=deep&amp;difficulty=intermediate"));
        assert!(crypto.contains("graph score"));
        assert!(!crypto.contains("<script"));

        let primes = store.render_explore_journey_html("primes", "quick", "intermediate");
        assert_eq!(primes.matches("class=\"journey-step\"").count(), 4);
        assert!(primes.contains("../timeline#milestone-1876"));
        assert!(primes.contains("../missions#investigation-m127"));
        assert!(primes.contains("~15 minutes"));

        let factorization =
            store.render_explore_journey_html("factorization", "standard", "intermediate");
        assert_eq!(factorization.matches("class=\"journey-step\"").count(), 7);
        for stop in [
            "Algorithm Selection Wizard",
            "Pollard Rho Topic",
            "Pollard p - 1 Topic",
            "ECM Topic",
            "Compare: Pollard p - 1 vs ECM",
            "Mission: ECM vs p - 1",
            "GNFS Topic",
        ] {
            assert!(factorization.contains(stop), "missing {stop}");
        }

        let factorization_deep = store.render_explore_journey_html("factorization", "deep", "");
        assert_eq!(
            factorization_deep.matches("class=\"journey-step\"").count(),
            10
        );
        assert!(factorization_deep.contains("../tracks/factorization?level=advanced"));

        let number_theory =
            store.render_explore_journey_html("number-theory", "deep", "intermediate");
        assert_eq!(number_theory.matches("class=\"journey-step\"").count(), 10);
        assert!(number_theory.contains("../timeline#milestone-1732"));
        assert!(number_theory.contains("../collections/cunningham"));

        let invalid = store.render_explore_journey_html("invalid", "invalid", "invalid");
        assert!(invalid.contains("Cryptography · Standard Journey"));
        assert!(invalid.contains(
            "journey?interest=cryptography&amp;depth=standard&amp;difficulty=intermediate"
        ));
    }

    #[test]
    fn difficulty_adapts_journeys_tracks_and_recommendation_surfaces() {
        let store = FactorDbStore::new(None, 100);
        let beginner = store.render_explore_journey_html("cryptography", "deep", "beginner");
        let beginner_route = beginner
            .split("<ol class=\"journey-steps\">")
            .nth(1)
            .and_then(|route| route.split("</ol>").next())
            .expect("beginner journey route should render");
        let beginner_stops = [
            "Foundations Track",
            "RSA Topic",
            "RSA Collection",
            "RSA-100",
            "Algorithm Selection Wizard",
            "RSA Research Guide",
            "RSA-110",
            "Knowledge Map",
        ];
        let mut previous_position = 0;
        for stop in beginner_stops {
            let position = beginner_route
                .find(stop)
                .unwrap_or_else(|| panic!("missing beginner stop {stop}"));
            assert!(
                position >= previous_position,
                "beginner route out of order at {stop}"
            );
            previous_position = position;
        }

        let advanced = store.render_explore_journey_html("cryptography", "deep", "advanced");
        let advanced_route = advanced
            .split("<ol class=\"journey-steps\">")
            .nth(1)
            .and_then(|route| route.split("</ol>").next())
            .expect("advanced journey route should render");
        let advanced_stops = [
            "RSA-129",
            "Mission: RSA-140",
            "GNFS Topic",
            "Compare: QS vs GNFS",
            "RSA-155",
            "GNFS Research Guide",
            "RSA &amp; GNFS Track",
            "Knowledge Map",
        ];
        let mut previous_position = 0;
        for stop in advanced_stops {
            let position = advanced_route
                .find(stop)
                .unwrap_or_else(|| panic!("missing advanced stop {stop}"));
            assert!(
                position >= previous_position,
                "advanced route out of order at {stop}"
            );
            previous_position = position;
        }
        assert!(advanced.contains("difficulty=advanced"));
        assert!(advanced.contains("Level Fit (Advanced, +3)"));

        let foundations_beginner = store
            .render_track_html("foundations", Some("beginner"))
            .unwrap();
        let pollard_position = foundations_beginner
            .find("Pollard Rho")
            .expect("beginner track should include Pollard Rho");
        let dixon_position = foundations_beginner
            .find("Dixon")
            .expect("beginner track should include Dixon");
        assert!(pollard_position < dixon_position);

        let topic = store
            .render_topic_html_at_level("rsa", Some("beginner"))
            .unwrap();
        assert!(topic.contains("name=\"level\""));
        assert!(topic.contains("Level Fit (Beginner, +3)"));
        assert!(topic.contains("Score "));

        let record = store
            .render_record_html_at_level("1000036000099", Some("advanced"))
            .unwrap();
        assert!(record.contains("Level Fit (Advanced, +3)"));
        assert!(record.contains("Score "));

        let missions = store.render_missions_html_at_level(Some("beginner"));
        assert!(missions.contains("Level Fit (Beginner, +3)"));
        assert!(missions.contains("Score "));

        let map = store.render_map_html_at_level(Some("advanced"));
        assert!(map.contains("Level Fit (Advanced, +3)"));
        assert!(map.contains("Score "));
    }

    #[test]
    fn level_fit_bonus_is_three_points_and_explained() {
        let mut recommendations = vec![GraphRec {
            score: 8,
            label: "Foundations Learn (7 Lessons)".to_string(),
            href: "learn".to_string(),
            reason: "Shared topic".to_string(),
        }];

        apply_level_fit(&mut recommendations, "beginner", "");

        let foundations = recommendations
            .iter()
            .find(|rec| rec.href == "learn")
            .expect("beginner learning destination should be level fitted");
        assert_eq!(foundations.score, 8 + WEIGHT_LEVEL_FIT);
        assert!(foundations.reason.contains("Level Fit (Beginner, +3)"));
        assert!(recommendations.iter().any(|rec| {
            rec.href == "tracks/foundations?level=beginner"
                && rec.score == WEIGHT_LEVEL_FIT
                && rec.reason == "Level Fit (Beginner, +3)"
        }));

        let mut aggregated = GraphRec {
            score: 11,
            label: "Compare Methods".to_string(),
            href: "compare".to_string(),
            reason: "Shared Method (+8) • Level Fit (Advanced, +3)".to_string(),
        };
        assert!(!strip_level_fit_contribution(&mut aggregated, "advanced"));
        assert_eq!(aggregated.score, 8);
        assert_eq!(aggregated.reason, "Shared Method (+8)");
    }

    #[test]
    fn workbench_relationships_score_shared_collections_and_methods() {
        fn test_workspace(
            slug: &'static str,
            topics: &'static [&'static str],
            collections: &'static [&'static str],
        ) -> ResearchWorkspaceDef {
            ResearchWorkspaceDef {
                slug,
                code: slug,
                title: slug,
                summary: "",
                records: &[],
                beginner_records: &[],
                topics,
                guides: &[],
                collections,
                comparisons: &[],
                milestones: &[],
                missions: &[],
            }
        }

        let collection_source = test_workspace("a", &[], &["rsa"]);
        let collection_destination = test_workspace("b", &[], &["rsa"]);
        assert_eq!(
            workbench_relation_base(&collection_source, &collection_destination),
            (
                WEIGHT_SHARED_COLLECTION,
                "Shared Collection (+4)".to_string()
            )
        );

        let method_source = test_workspace("a", &["rsa"], &[]);
        let method_destination = test_workspace("b", &["gnfs"], &[]);
        assert_eq!(
            workbench_relation_base(&method_source, &method_destination),
            (WEIGHT_SHARED_METHOD, "Shared Method (+4)".to_string())
        );

        let network = build_workbench_network();
        let rsa_index = WORKSPACES
            .iter()
            .position(|workspace| workspace.slug == "rsa")
            .unwrap();
        let mersenne_relation = network[rsa_index]
            .iter()
            .find(|relation| relation.workspace.slug == "mersenne")
            .expect("central workbenches should have a bridge");
        assert_eq!(
            mersenne_relation.score,
            WEIGHT_SAME_PATH + WEIGHT_WORKBENCH_CENTRALITY
        );
        assert_eq!(
            mersenne_relation.reason,
            "Shared Exploration Path (+2) • Graph Centrality (+2)"
        );
    }

    #[test]
    fn lookup_classifies_unit_prime_prp_and_composite_without_heavy_work() {
        let store = FactorDbStore::new(None, 100);

        let u = store.lookup("1").unwrap();
        assert!(!u.cached);
        assert_eq!(u.record.status, Status::Unit);
        assert!(u.record.remaining.is_none());

        let p = store.lookup("9999999967").unwrap();
        assert_eq!(p.record.status, Status::Prime);
        assert!(p.record.remaining.is_none());
        assert_eq!(p.record.known_factors[0].factor, "9999999967");

        // 2^127 - 1 (39-digit Mersenne prime) -> PRP
        let prp = store
            .lookup("170141183460469231731687303715884105727")
            .unwrap();
        assert_eq!(prp.record.status, Status::ProbablePrime);

        // 1000003 * 1000033 = 1000036000099 -> Composite
        let c = store.lookup("1000036000099").unwrap();
        assert_eq!(c.record.status, Status::Composite);
        assert_eq!(c.record.remaining.as_deref(), Some("1000036000099"));
    }

    #[test]
    fn submit_validates_divisibility_merges_and_promotes_to_ff() {
        let store = FactorDbStore::new(None, 100);
        let n = "1000036000099"; // 1000003 * 1000033

        // Bogus factor must be rejected
        assert!(store.submit(n, &["17".to_string()], "user").is_err());

        // Valid factor promotes immediately when cofactor is prime
        let rec = store.submit(n, &["1000003".to_string()], "ecm").unwrap();
        assert_eq!(rec.status, Status::FullyFactored);
        assert!(rec.remaining.is_none());
        assert_eq!(rec.known_factors.len(), 2);
        assert_eq!(rec.known_factors[0].factor, "1000003");
        assert_eq!(rec.known_factors[1].factor, "1000033");
        assert_eq!(rec.history[0].method, "ecm");

        // Cached lookup returns stored record immediately
        let cached = store.lookup(n).unwrap();
        assert!(cached.cached);
        assert_eq!(cached.record.status, Status::FullyFactored);
    }

    #[test]
    fn partial_biguint_submission_tracks_remaining_cofactor_and_improves() {
        let store = FactorDbStore::new(None, 100);
        // 101 * (2^89 - 1) -> 101 * 618970019642690137449562111
        let big = "62515971983911703882405773211";
        let rec = store.improve(big, "auto").unwrap();
        assert_eq!(rec.status, Status::FullyFactored);
        assert_eq!(rec.known_factors.len(), 2);
        assert_eq!(rec.known_factors[0].factor, "101");
        assert_eq!(rec.known_factors[0].exponent, 1);
        assert_eq!(rec.known_factors[1].factor, "618970019642690137449562111");
    }

    #[test]
    fn snapshot_persists_and_reloads_atomically() {
        let dir = std::env::temp_dir().join(format!("factordb-test-{}", now_unix()));
        let path = dir.join("factordb.json");
        {
            let store = FactorDbStore::new(Some(path.clone()), 100);
            store.submit("5959", &["59".to_string()], "fermat").unwrap();
        }
        let reloaded = FactorDbStore::new(Some(path.clone()), 100);
        let res = reloaded.lookup("5959").unwrap();
        assert!(res.cached);
        assert_eq!(res.record.status, Status::FullyFactored);
        assert_eq!(res.record.known_factors[0].factor, "59");
        assert_eq!(res.record.known_factors[1].factor, "101");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn stats_and_recent_summarize_stored_records() {
        let store = FactorDbStore::new(None, 100);
        let empty = store.stats();
        assert_eq!(empty.records, 0);
        assert_eq!(empty.largest_digits, 0);
        assert!(store.recent(10).is_empty());

        store
            .submit("1000036000099", &["1000003".to_string()], "ecm")
            .unwrap();
        store.submit("5959", &["59".to_string()], "fermat").unwrap();

        let stats = store.stats();
        assert_eq!(stats.records, 2);
        assert_eq!(stats.fully_factored, 2);
        assert_eq!(stats.largest_digits, 13);

        let recent = store.recent(1);
        assert_eq!(recent.len(), 1);
    }

    #[test]
    fn lookup_metadata_and_factor_tree_render_cleanly() {
        let store = FactorDbStore::new(None, 100);
        store
            .submit("1000036000099", &["1000003".to_string()], "ecm")
            .unwrap();
        let res = store.lookup("1000036000099").unwrap();
        assert_eq!(res.omega, 2);
        assert_eq!(res.big_omega, 2);
        assert_eq!(res.factor_count, 2);

        let tree = format_factor_tree(&res.record);
        assert!(tree.contains("1000036000099"));
        assert!(tree.contains("├── 1000003"));
        assert!(tree.contains("└── 1000033"));

        let html = store.render_record_html("1000036000099").unwrap();
        assert!(html.contains("Factor Tree"));
        assert!(html.contains("Discovery Timeline"));
        assert!(html.contains("ecm"));
        assert!(html.contains("Status changed "));

        let hist = store.history("1000036000099").unwrap();
        assert!(hist.events.len() >= 4);
        assert!(matches!(hist.events[0], RecordEvent::Created { .. }));
        assert!(hist.events.iter().any(|e| matches!(
            e,
            RecordEvent::StatusChanged {
                from: Status::Composite,
                to: Status::FullyFactored,
                ..
            }
        )));

        let methods = store.methods();
        assert_eq!(methods.len(), 1);
        assert_eq!(methods[0].method, "ecm");
        assert_eq!(methods[0].factors_found, 2);
        assert_eq!(methods[0].largest_record_digits, 13);
        assert_eq!(methods[0].largest_record, "1000036000099");
        assert_eq!(methods[0].ff_completions, 1);

        let methods_html = store.render_methods_html();
        assert!(methods_html.contains("Method Leaderboard"));
        let hist_html = store.render_history_html("1000036000099").unwrap();
        assert!(hist_html.contains("Status changed "));

        let largest_html = store.render_largest_html(10);
        assert!(largest_html.contains("1000036000099"));
        let method_html = store.render_method_html("ecm");
        assert!(method_html.contains("1000003"));
        assert_eq!(store.random_record_n().as_deref(), Some("1000036000099"));
        let cf_html = store.render_partially_factored_html();
        assert!(cf_html.contains("Partially Factored (CF)"));

        let completions = store.completions(10);
        assert_eq!(completions.len(), 1);
        assert_eq!(completions[0].n, "1000036000099");
        let completions_html = store.render_completions_html(10);
        assert!(completions_html.contains("Recent Completions"));
        assert!(completions_html.contains("1000036000099"));

        let cols_html = store.render_collections_index_html();
        assert!(cols_html.contains("Curated Collections"));
        let mersenne_html = store.render_collection_html("mersenne").unwrap();
        assert!(mersenne_html.contains("M127"));
        let rsa_html = store.render_collection_html("rsa").unwrap();
        assert!(rsa_html.contains("RSA-100"));
        assert!(rsa_html.contains("RSA-110"));
        assert!(rsa_html.contains("RSA-120"));
        assert!(rsa_html.contains("RSA-129"));
        assert!(rsa_html.contains("About This Collection"));
        assert!(store.render_collection_html("unknown").is_err());

        let rec_res = store.lookup("1000036000099").unwrap();
        assert_eq!(rec_res.collections, vec!["rsa".to_string()]);
        let rec_html = store.render_record_html("1000036000099").unwrap();
        assert!(rec_html.contains("Related Records"));
        assert!(rec_html.contains("collections/rsa"));

        let dash = store.dashboard();
        assert_eq!(dash.stats.records, 1);
        assert_eq!(dash.new_records_this_month, 1);
        assert_eq!(dash.completions_this_month, 1);
        assert_eq!(dash.largest_new_factor.as_ref().map(|f| f.digits), Some(7));
        assert_eq!(dash.recent_completions.len(), 1);
        assert_eq!(
            dash.largest_ff.as_ref().map(|r| r.n.as_str()),
            Some("1000036000099")
        );
        let dash_html = store.render_dashboard_html();
        assert!(dash_html.contains("FactorDB Dashboard"));
        assert!(dash_html.contains("Growth This Month"));
        assert!(dash_html.contains("Method Leaders"));
        assert!(dash_html.contains("Recent FF Completions"));
        let hl_html = store.render_highlights_html();
        assert!(hl_html.contains("FactorDB Highlights"));
        assert!(hl_html.contains("Featured Discovery Stories"));
        assert!(hl_html.contains("Did You Know?"));
        let f5_html = store.render_record_html("4294967297").unwrap();
        assert!(f5_html.contains("F5 = 2^32 + 1"));
        let m127_html = store
            .render_record_html("170141183460469231731687303715884105727")
            .unwrap();
        assert!(m127_html.contains("The 75-Year Prime Record"));
        assert!(m127_html.contains("Related Topics"));

        let topics_idx = store.render_topics_index_html();
        assert!(topics_idx.contains("Mathematical Concepts"));
        let rsa_topic = store.render_topic_html("rsa").unwrap();
        assert!(rsa_topic.contains("RSA-129"));
        let qs_topic = store.render_topic_html("qs").unwrap();
        assert!(qs_topic.contains("Carl Pomerance"));
        assert!(qs_topic.contains("Featured Essays"));
        let learn_html = store.render_learn_html();
        assert!(learn_html.contains("1. Semiprimes"));
        assert!(learn_html.contains("7. RSA Challenge Numbers"));
        assert!(learn_html.contains("Lesson 1 of 7"));
        assert!(learn_html.contains("Try It Yourself"));
        assert!(learn_html.contains("Challenge"));
        assert!(learn_html.contains("Difficulty: ★☆☆☆☆ Introductory"));
        assert!(learn_html.contains("Difficulty: ★★★★★ Challenge"));
        assert!(learn_html.contains("<details class=\"reveal\"><summary>Reveal Answer</summary>"));
        assert!(learn_html.contains("8051 = 83 × 97"));
        assert!(learn_html.contains("foxmath isprime 561"));
        assert!(learn_html.contains("✓ Lesson Complete"));
        assert!(learn_html.contains("🎓 Curriculum Complete"));
        assert!(learn_html.contains("Recommended Exploration:"));
        assert!(learn_html.contains("Where Next?"));
        let adv_html = store.render_learn_advanced_html();
        assert!(adv_html.contains("Advanced Factoring Track"));
        assert!(adv_html.contains("1. Pollard Rho"));
        assert!(adv_html.contains("7. RSA Challenge Numbers in Practice"));
        assert!(adv_html.contains("Advanced Lesson 1 of 7"));
        assert!(adv_html.contains("🎓 Advanced Track Complete"));
        assert!(adv_html.contains("Advanced Case Studies"));
        assert!(adv_html.contains("Case Study 2: Balanced 140-digit RSA semiprime (RSA-140)"));
        assert!(rsa_html.contains("RSA-130"));
        assert!(rsa_html.contains("RSA-140"));
        assert!(rsa_html.contains("RSA-150"));
        assert!(rsa_html.contains("RSA-155"));
        let cunningham_html = store.render_collection_html("cunningham").unwrap();
        assert!(cunningham_html.contains("Lifecycle Spotlight"));
        assert!(cunningham_html.contains("State Transitions:"));
        assert!(cunningham_html.contains("Prime Example (P)"));
        assert!(cunningham_html.contains("Probable Prime Example (PRP)"));
        assert!(cunningham_html.contains("Partially Factored Example (CF)"));
        assert!(cunningham_html.contains("Fully Factored Example (FF)"));
        for slug in ["gnfs", "pollard", "dixon", "squfof", "ecm"] {
            let html = store.render_topic_html(slug).unwrap();
            assert!(
                html.contains("Algorithm Mechanics"),
                "missing mechanics in {slug}"
            );
            assert!(
                html.contains("Complexity Intuition"),
                "missing complexity in {slug}"
            );
            assert!(
                html.contains("Method Trade-offs"),
                "missing trade-offs in {slug}"
            );
        }
        let gnfs_topic = store.render_topic_html("gnfs").unwrap();
        assert!(gnfs_topic.contains("RSA-130"));
        assert!(gnfs_topic.contains("Milestones &amp; Evolution"));
        assert!(gnfs_topic.contains("Further Reading"));
        assert!(gnfs_topic.contains("Featured Essays"));
        let timeline_html = store.render_timeline_page_html();
        assert!(timeline_html.contains("Historical Breakthroughs Timeline"));
        assert!(timeline_html.contains("Euler Factors F5"));
        assert!(timeline_html.contains("RSA-155"));
        assert!(timeline_html.contains("id=\"milestone-1996\""));
        let compare_html = store.render_compare_html();
        assert!(compare_html.contains("Side-by-Side Algorithm Comparisons"));
        assert!(compare_html.contains("Pollard Rho vs Pollard p - 1"));
        assert!(compare_html.contains("Quadratic Sieve vs General Number Field Sieve (GNFS)"));
        assert!(compare_html.contains("id=\"comparison-qs-vs-gnfs\""));
        assert!(compare_html.contains("id=\"comparison-pm1-vs-ecm\""));
        let workspaces_index = store.render_workspaces_index_html();
        assert!(workspaces_index.contains("Research Workspaces"));
        assert!(workspaces_index.contains("workspaces/gnfs"));
        assert!(workspaces_index.contains("workspaces/ecm"));
        assert!(workspaces_index.contains("workspaces/rsa"));
        assert!(workspaces_index.contains("workspaces/fermat"));
        assert!(workspaces_index.contains("workspaces/mersenne"));
        assert!(workspaces_index.contains("workspaces/cunningham"));
        assert!(workspaces_index.contains("href=\"workbench/gnfs?level=intermediate\""));
        assert!(!workspaces_index.contains("href=\"../workbench/"));
        assert!(workspaces_index.contains("href=\"tracks\""));
        assert!(store
            .render_guides_index_html()
            .contains("href=\"map#workbenches\""));
        assert!(workspaces_index.contains("name=\"level\""));
        assert!(store.render_index_html().contains("factordb/workspaces"));
        let gnfs_workspace = store.render_workspace_html("gnfs").unwrap();
        assert!(gnfs_workspace.contains("RSA-130"));
        assert!(gnfs_workspace.contains("RSA-155"));
        assert!(gnfs_workspace.contains("/topics/gnfs"));
        assert!(gnfs_workspace.contains("../compare#comparison-qs-vs-gnfs"));
        assert!(gnfs_workspace.contains("../timeline#milestone-1996"));
        assert!(gnfs_workspace.contains("../missions#mission-1"));
        assert!(gnfs_workspace.contains("../workbench/gnfs?level=intermediate"));
        assert!(gnfs_workspace.contains("Recommended next"));
        assert!(gnfs_workspace.contains("Level Fit (Intermediate, +3)"));
        let ecm_workspace = store.render_workspace_html("ecm").unwrap();
        assert!(ecm_workspace.contains("CF-32d"));
        assert!(ecm_workspace.contains("Research Guide: Lenstra ECM"));
        assert!(ecm_workspace.contains("../compare#comparison-pm1-vs-ecm"));
        assert!(ecm_workspace.contains("../missions#mission-2"));
        assert!(ecm_workspace.contains("../missions#mission-3"));
        let rsa_workspace = store.render_workspace_html("rsa").unwrap();
        assert!(rsa_workspace.contains("RSA Factoring Challenge Workspace"));
        assert!(rsa_workspace.contains("RSA Challenge &amp; Educational Semiprimes"));
        assert!(rsa_workspace.contains("RSA-129"));
        assert!(rsa_workspace.contains("../timeline#milestone-1994"));
        let fermat_beginner = store
            .render_workspace_html_at_level("fermat", Some("beginner"))
            .unwrap();
        let beginner_records = fermat_beginner
            .split("id=\"records\">")
            .nth(1)
            .and_then(|section| section.split("</section>").next())
            .expect("Fermat beginner records should render");
        assert!(beginner_records.contains(">F5</a>"));
        assert!(!beginner_records.contains(">F6</a>"));
        assert!(!beginner_records.contains(">F7</a>"));
        assert!(fermat_beginner.contains("../timeline#milestone-1732"));
        assert!(fermat_beginner.contains("Level Fit (Beginner, +3)"));

        let fermat_advanced = store
            .render_workspace_html_at_level("fermat", Some("advanced"))
            .unwrap();
        let advanced_records = fermat_advanced
            .split("id=\"records\">")
            .nth(1)
            .and_then(|section| section.split("</section>").next())
            .expect("Fermat advanced records should render");
        for label in ["F5", "F6", "F7"] {
            assert!(advanced_records.contains(&format!(">{label}</a>")));
        }
        for year in ["1732", "1880", "1970"] {
            assert!(fermat_advanced.contains(&format!("../timeline#milestone-{year}")));
        }
        for topic in ["fermat", "pollard-p1", "ecm", "cunningham"] {
            assert!(fermat_advanced.contains(&format!("../topics/{topic}")));
        }
        assert!(fermat_advanced.contains("../missions#mission-3"));

        let cunningham_beginner = store
            .render_workspace_html_at_level("cunningham", Some("beginner"))
            .unwrap();
        assert!(cunningham_beginner.contains("Lifecycle spotlight"));
        let beginner_topics = cunningham_beginner
            .split("id=\"topics\">")
            .nth(1)
            .and_then(|section| section.split("</section>").next())
            .expect("Cunningham beginner topic should render");
        assert!(beginner_topics.contains("../topics/cunningham"));
        assert!(!beginner_topics.contains("../topics/fermat"));
        for status in ["P", "PRP", "CF", "FF"] {
            assert!(cunningham_beginner.contains(&format!("badge-{status}")));
        }
        let cunningham_advanced = store
            .render_workspace_html_at_level("cunningham", Some("advanced"))
            .unwrap();
        assert!(cunningham_advanced.contains("State transitions"));
        assert!(cunningham_advanced.contains("C) through known factors (CF)"));
        assert!(cunningham_advanced.contains("Recommended next"));

        let fermat_workspace = WORKSPACES
            .iter()
            .find(|workspace| workspace.slug == "fermat")
            .expect("Fermat workspace should be registered");
        let fermat_recommendations = store
            .workspace_recommendations(fermat_workspace, "advanced")
            .unwrap();
        assert!(fermat_recommendations
            .iter()
            .any(|recommendation| recommendation.reason.contains("Level Fit (Advanced, +3)")));
        assert!(fermat_recommendations
            .iter()
            .all(|recommendation| recommendation.reason.matches("Level Fit").count() <= 1));
        assert!(store.render_workspace_html("unknown").is_err());

        for slug in ["gnfs", "ecm", "rsa", "fermat", "mersenne", "cunningham"] {
            let workbench = store.render_workbench_html(slug, None).unwrap();
            assert!(workbench.contains("Research Workbench, FactorDB"));
            assert!(workbench.contains("id=\"overview\""));
            assert!(workbench.contains("Recommended next"));
            assert!(workbench.contains("pts"));
        }
        let gnfs_beginner = store
            .render_workbench_html("gnfs", Some("beginner"))
            .unwrap();
        let beginner_records = gnfs_beginner
            .split("id=\"records\">")
            .nth(1)
            .and_then(|section| section.split("</section>").next())
            .expect("GNFS beginner records should render");
        assert!(beginner_records.contains(">RSA-100</a>"));
        assert!(!beginner_records.contains(">RSA-130</a>"));
        assert!(gnfs_beginner.contains("../topics/rsa"));
        assert!(gnfs_beginner.contains("name=\"level\""));

        let gnfs_advanced = store
            .render_workbench_html("gnfs", Some("advanced"))
            .unwrap();
        assert!(gnfs_advanced.contains(">RSA-155</a>"));
        assert!(gnfs_advanced.contains("../compare#comparison-qs-vs-gnfs"));
        assert!(gnfs_advanced.contains("../missions#mission-1"));
        assert!(gnfs_advanced.contains("../map"));
        assert!(gnfs_advanced.contains("Level Fit (Advanced, +3)"));
        assert!(gnfs_advanced.contains("../workspaces/gnfs?level=advanced"));
        assert!(gnfs_advanced.contains("id=\"related-workbenches\""));
        assert!(gnfs_advanced.contains("../workbench/ecm?level=advanced"));
        assert!(gnfs_advanced.contains("Shared Exploration Path (+2)"));

        let rsa_advanced = store
            .render_workbench_html("rsa", Some("advanced"))
            .unwrap();
        assert!(rsa_advanced.contains("../workbench/mersenne?level=advanced"));
        assert!(rsa_advanced.contains("Score 17"));
        assert!(rsa_advanced.contains("Shared Records (+4: RSA-130, RSA-140, RSA-150, RSA-155)"));
        assert!(rsa_advanced.contains("Shared Guide (+3)"));
        assert!(rsa_advanced.contains("Shared Mission (+3)"));
        assert!(rsa_advanced.contains("Graph Centrality (+2)"));

        let fermat_advanced = store
            .render_workbench_html("fermat", Some("advanced"))
            .unwrap();
        assert!(fermat_advanced.contains("../workbench/cunningham?level=advanced"));
        let mersenne_advanced = store
            .render_workbench_html("mersenne", Some("advanced"))
            .unwrap();
        assert!(mersenne_advanced.contains("../workbench/cunningham?level=advanced"));
        assert!(mersenne_advanced.contains("Shared Records (+4: M127)"));
        assert!(store.render_workbench_html("unknown", None).is_err());

        let tracks_index = store.render_tracks_index_html(None);
        assert!(tracks_index.contains("Adaptive Learning Tracks"));
        assert!(tracks_index.contains("tracks/foundations"));
        assert!(tracks_index.contains("tracks/factorization"));
        assert!(tracks_index.contains("tracks/rsa-gnfs"));
        assert!(store.render_index_html().contains("factordb/tracks"));
        let foundations_beg = store
            .render_track_html("foundations", Some("beginner"))
            .unwrap();
        assert!(foundations_beg.contains("Foundations Track"));
        assert!(foundations_beg.contains("Prerequisites"));
        assert!(foundations_beg.contains("Foundations Learn (7 Lessons)"));
        let rsa_adv = store
            .render_track_html("rsa-gnfs", Some("advanced"))
            .unwrap();
        assert!(rsa_adv.contains("RSA &amp; GNFS Track"));
        assert!(rsa_adv.contains("Advanced Factoring Track"));
        assert!(rsa_adv.contains("Factorization Track"));
        assert!(rsa_adv.contains("../workbench/rsa?level=advanced"));
        let rsa_track = TRACKS
            .iter()
            .find(|track| track.slug == "rsa-gnfs")
            .expect("RSA track should be registered");
        let rsa_recommendations = store.track_recommendations(rsa_track, "advanced").unwrap();
        assert!(rsa_recommendations
            .iter()
            .all(|rec| rec.reason.matches("Level Fit").count() <= 1));
        let rsa_beg = store
            .render_track_html("rsa-gnfs", Some("beginner"))
            .unwrap();
        assert!(rsa_beg.contains("Foundations Learn (7 Lessons)"));
        assert!(store.render_track_html("unknown", None).is_err());
        let wizard_html = store.render_explore_wizard_html("huge", "unknown", "yes", "normal");
        assert!(wizard_html.contains("Algorithm Selection Wizard"));
        assert!(wizard_html.contains("General Number Field Sieve (GNFS)"));
        let wizard_ecm = store.render_explore_wizard_html("large", "medium_factor", "no", "normal");
        assert!(wizard_ecm.contains("Lenstra ECM"));
        let guides_idx = store.render_guides_index_html();
        assert!(guides_idx.contains("Guided Research Paths"));
        let rsa_guide = store.render_guide_html("rsa").unwrap();
        assert!(rsa_guide.contains("Research Guide: RSA Factoring Challenge"));
        assert!(rsa_guide.contains("RSA-155"));
        assert!(rsa_guide.contains("../workbench/rsa?level=intermediate"));
        assert!(store.render_guide_html("unknown").is_err());
        let missions_html = store.render_missions_html();
        assert!(missions_html.contains("Research Missions &amp; Guided Investigations"));
        assert!(missions_html.contains("Mission 1: How Would You Factor RSA-140?"));
        assert!(missions_html
            .contains("Mission 2: Why Did ECM Replace Pollard p - 1 for Medium Factors?"));
        assert!(missions_html.contains("Mission 3: From Euler&#39;s F5 to the Cunningham Project"));
        assert!(missions_html.contains("Investigate Why M127 Was So Important"));
        assert!(missions_html.contains("workbench/gnfs?level=intermediate"));
        assert!(missions_html.contains("workbench/mersenne?level=intermediate"));
        let paths_html = store.render_paths_html();
        assert!(paths_html.contains("Exploration Paths"));
        assert!(paths_html.contains("Path 1: Cryptography"));
        assert!(paths_html.contains("Path 2: Factorization Algorithms"));
        assert!(paths_html.contains("Path 3: Prime Discovery"));
        assert!(paths_html.contains("Path 4: Fermat &amp; Cunningham"));
        let map_html = store.render_map_html();
        assert!(map_html.contains("Knowledge Map"));
        assert!(map_html.contains("1. Collections"));
        assert!(map_html.contains("2. Topics &amp; Algorithms"));
        assert!(map_html.contains("3. Learning &amp; Guided Journeys"));
        assert!(map_html.contains("5. Path Overlay"));
        assert!(map_html.contains("6. Topic &rarr; Method &rarr; Record Relationships"));
        assert!(map_html.contains("7. Recommended Next Nodes"));
        assert!(map_html.contains("8. Top Connected Nodes"));
        assert!(map_html.contains("href=\"workspaces\">Research Workspaces</a>"));
        assert!(map_html.contains("id=\"workbenches\""));
        assert!(map_html.contains("workbench/cunningham?level=intermediate"));
        assert!(map_html.contains("id=\"workbench-network\""));
        assert!(map_html.contains("Top Connected Workbenches"));
        let network_section = map_html
            .split("id=\"workbench-network\">")
            .nth(1)
            .and_then(|section| section.split("</section>").next())
            .expect("Knowledge Map should render the workbench network");
        assert_eq!(network_section.matches("Network score ").count(), 3);
        assert_eq!(network_section.matches("?level=intermediate").count(), 3);
        for title in [
            "RSA Factoring Challenge",
            "General Number Field Sieve",
            "Elliptic Curve Method",
        ] {
            assert!(network_section.contains(title));
        }
        let advanced_map = store.render_map_html_at_level(Some("advanced"));
        let advanced_network_section = advanced_map
            .split("id=\"workbench-network\">")
            .nth(1)
            .and_then(|section| section.split("</section>").next())
            .expect("advanced Knowledge Map should render the workbench network");
        assert_eq!(
            advanced_network_section.matches("Network score ").count(),
            3
        );
        assert_eq!(
            advanced_network_section.matches("?level=advanced").count(),
            3
        );
        let rec_crypto = store.render_explore_recommend_html("cryptography", "intermediate", false);
        assert!(rec_crypto.contains("Interactive Recommendation Engine"));
        assert!(rec_crypto.contains("Cryptography (Intermediate)"));
        assert!(rec_crypto.contains("Mission: RSA-140"));
        assert!(rec_crypto.contains("Why These Recommendations?"));
        assert!(rec_crypto.contains("../workbench/rsa?level=intermediate"));
        assert!(rec_crypto.contains("Shared Topic (+"));
        let rec_primes = store.render_explore_recommend_html("primes", "beginner", false);
        assert!(rec_primes.contains("Prime Discovery (Beginner)"));
        assert!(rec_primes.contains("M127"));
        let rec_surprise =
            store.render_explore_recommend_html("cryptography", "intermediate", true);
        assert!(rec_surprise.contains("Today&#39;s Exploration:"));
        assert!(map_html.contains("Most Important Records"));
        assert!(map_html.contains("Most Linked Topics"));
        assert!(map_html.contains("Most Referenced Methods"));
        assert!(missions_html.contains("Recommended Follow-ups:"));
        assert!(missions_html.contains("Next: Mission: ECM vs p - 1"));
        assert!(gnfs_topic.contains("Continue Exploring"));
        assert!(gnfs_topic.contains("GNFS Research Guide"));
        assert!(gnfs_topic.contains("Score "));
        assert!(gnfs_topic.contains("Why?"));
        assert!(map_html.contains("pts"));
        let rsa155_html = store
            .render_record_html("10941738641570527421809707322040357612003732945449205990913842131476349984288934784717997257891267332497625752899781833797076537244027146743531593354333897")
            .unwrap();
        assert!(rsa155_html.contains("Recommended Next"));
        assert!(rsa155_html.contains("GNFS Topic"));
        assert!(rsa155_html.contains("Mission: RSA-140"));
        assert!(rsa155_html.contains("Score "));
        assert!(rsa155_html.contains("Why?"));
        let f6_html = store.render_record_html("18446744073709551617").unwrap();
        assert!(f6_html.contains("Recommended Next"));
        assert!(f6_html.contains("Pollard p - 1 Topic"));
        assert!(f6_html.contains("Cunningham Collection"));
        let ecm_topic = store.render_topic_html("ecm").unwrap();
        assert!(ecm_topic.contains("ECM Research Guide"));
        assert!(ecm_topic.contains("Milestones &amp; Evolution"));
        assert!(ecm_topic.contains("Featured Essays"));
        let f7_html = store
            .render_record_html("340282366920938463463374607431768211457")
            .unwrap();
        assert!(f7_html.contains("Morrison, Brillhart, and CFRAC"));
        let m67_html = store.render_record_html("147573952589676412927").unwrap();
        assert!(m67_html.contains("Cole&#39;s Silent 1903 Chalkboard Proof"));
        assert!(store.render_topic_html("unknown").is_err());
        assert!(rec_html.contains("Record Story"));
        assert!(rec_html.contains("Historical Notes"));

        store
            .submit("1000000000001", &["73".to_string()], "qs")
            .unwrap();
        let cf_rec_html = store.render_record_html("1000000000001").unwrap();
        assert!(cf_rec_html.contains("Remaining cofactor (11 digits):"));
    }

    #[test]
    fn default_snapshot_path_precedence_order() {
        let existing_dir = std::env::temp_dir().join(format!(
            "crypto-lab-snap-dir-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&existing_dir).unwrap();
        let missing_dir = existing_dir.join("missing");

        let env_from = |pairs: &[(&str, &str)]| {
            let map: HashMap<String, String> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect();
            move |key: &str| map.get(key).cloned()
        };

        // 1. CRYPTO_LAB_FACTORDB_PATH wins over everything else
        let p1 = FactorDbStore::resolve_snapshot_path_with(
            &existing_dir,
            env_from(&[
                ("CRYPTO_LAB_FACTORDB_PATH", "/custom/factordb.json"),
                ("LOCALAPPDATA", "C:\\LocalAppData"),
                ("XDG_DATA_HOME", "/xdg"),
                ("HOME", "/home/u"),
            ]),
        );
        assert_eq!(p1, Some(PathBuf::from("/custom/factordb.json")));

        // 2. /var/lib/crypto-lab wins when present and override is unset/blank
        let p2 = FactorDbStore::resolve_snapshot_path_with(
            &existing_dir,
            env_from(&[
                ("CRYPTO_LAB_FACTORDB_PATH", "   "),
                ("LOCALAPPDATA", "C:\\LocalAppData"),
                ("XDG_DATA_HOME", "/xdg"),
                ("HOME", "/home/u"),
            ]),
        );
        assert_eq!(p2, Some(existing_dir.join("factordb.json")));

        // 3. LOCALAPPDATA fallback (Windows)
        let p3 = FactorDbStore::resolve_snapshot_path_with(
            &missing_dir,
            env_from(&[
                ("LOCALAPPDATA", "C:\\LocalAppData"),
                ("XDG_DATA_HOME", "/xdg"),
                ("HOME", "/home/u"),
            ]),
        );
        assert_eq!(
            p3,
            Some(
                PathBuf::from("C:\\LocalAppData")
                    .join("crypto-lab")
                    .join("factordb.json")
            )
        );

        // 4. XDG_DATA_HOME fallback (Linux desktop / Termux if set)
        let p4 = FactorDbStore::resolve_snapshot_path_with(
            &missing_dir,
            env_from(&[("XDG_DATA_HOME", "/xdg"), ("HOME", "/home/u")]),
        );
        assert_eq!(
            p4,
            Some(
                PathBuf::from("/xdg")
                    .join("crypto-lab")
                    .join("factordb.json")
            )
        );

        // 5. HOME/.local/share fallback (Linux / Termux)
        let p5 = FactorDbStore::resolve_snapshot_path_with(
            &missing_dir,
            env_from(&[("HOME", "/home/u")]),
        );
        assert_eq!(
            p5,
            Some(
                PathBuf::from("/home/u")
                    .join(".local")
                    .join("share")
                    .join("crypto-lab")
                    .join("factordb.json")
            )
        );

        // 6. None when nothing exists
        let p6 = FactorDbStore::resolve_snapshot_path_with(&missing_dir, env_from(&[]));
        assert_eq!(p6, None);

        let _ = fs::remove_dir_all(&existing_dir);
    }

    #[test]
    fn research_graph_navigator_covers_all_node_kinds_trails_and_difficulty_links() {
        let store = FactorDbStore::new(None, 100);

        let default_html = store.render_graph_navigator_html(None, None).unwrap();
        assert!(default_html.contains("Research Graph Navigator"));
        assert!(default_html.contains("1. Node Explorer"));
        assert!(default_html.contains("2. Explainable Connections"));
        assert!(default_html.contains("3. Suggested Research Trails"));
        assert!(default_html.contains("RSA Factoring Challenge (RSA)"));
        assert!(default_html.contains("Score "));
        assert!(default_html.contains("<strong>Why?</strong>"));
        assert!(default_html.contains("Inspect in Graph &rarr;"));
        assert!(!default_html.contains("<script"));

        // Exercise every node category and level preservation
        for (node, level, expected_snippet) in [
            ("workbench:gnfs", "advanced", "General Number Field Sieve (GNFS)"),
            ("topic:ecm", "beginner", "Elliptic Curve Method (ECM)"),
            ("method:pm1", "intermediate", "Method: pm1"),
            (
                "record:1522605027922533360535618378132637429718068114961380688657908494580122963258952897654000350692006139",
                "advanced",
                "RSA-100",
            ),
            (
                "guide:gnfs",
                "beginner",
                "Research Guide: General Number Field Sieve (GNFS)",
            ),
            (
                "mission:mission-1",
                "advanced",
                "Mission 1: How Would You Factor RSA-140?",
            ),
            ("track:rsa-gnfs", "beginner", "RSA &amp; GNFS Track (RSA)"),
        ] {
            let html = store
                .render_graph_navigator_html(Some(node), Some(level))
                .unwrap_or_else(|_| panic!("expected valid graph node {node}"));
            assert!(
                html.contains(expected_snippet),
                "{node} missing expected title snippet {expected_snippet}"
            );
            assert!(
                html.contains(&format!("level={level}")),
                "{node} failed to preserve level={level}"
            );
            assert!(
                html.contains(&format!("difficulty={level}")),
                "{node} failed to propagate difficulty={level} to journey trail"
            );
            assert!(html.contains("Score "), "{node} missing scored connections");
        }

        // Invalid explicit nodes must return 404 NOT_FOUND
        for bad_node in [
            "unknown:xyz",
            "workbench:missing",
            "topic:nope",
            "record:not_digits",
        ] {
            let err = store
                .render_graph_navigator_html(Some(bad_node), None)
                .err()
                .unwrap_or_else(|| panic!("expected error for {bad_node}"));
            assert_eq!(err.0, StatusCode::NOT_FOUND);
        }

        // Cross-links from Knowledge Map, Workbench, and FactorDB Index
        let map_adv = store.render_map_html_at_level(Some("advanced"));
        assert!(map_adv.contains("href=\"graph?level=advanced\">Graph Navigator</a>"));
        let wb_gnfs = store
            .render_workbench_html("gnfs", Some("beginner"))
            .unwrap();
        assert!(wb_gnfs.contains(
            "href=\"../graph?node=workbench:gnfs&amp;level=beginner\">Graph navigator</a>"
        ));
        let index_html = store.render_index_html();
        assert!(index_html.contains("href=\"factordb/graph\">Graph Navigator</a>"));

        // Trails remain deterministic across renders and avoid repeated nodes
        let walk_a = store
            .render_graph_navigator_html(Some("workbench:gnfs"), Some("advanced"))
            .unwrap();
        let walk_b = store
            .render_graph_navigator_html(Some("workbench:gnfs"), Some("advanced"))
            .unwrap();
        assert_eq!(walk_a, walk_b);
        let first_trail = walk_a
            .split("<ol class=\"graph-trail-list\">")
            .nth(1)
            .and_then(|s| s.split("</ol>").next())
            .expect("Trail 1 list should be present");
        let focus_targets: Vec<&str> = first_trail
            .match_indices("graph?node=")
            .map(|(idx, _)| {
                let tail = &first_trail[idx..];
                tail.split('&').next().unwrap_or(tail)
            })
            .collect();
        let unique_focus: std::collections::HashSet<&str> = focus_targets.iter().copied().collect();
        assert_eq!(
            focus_targets.len(),
            unique_focus.len(),
            "Trail 1 should not revisit nodes: {focus_targets:?}"
        );
        assert!(walk_a.contains("graph-browse-row"));
        assert!(walk_a.contains("href=\"graph/path?from=workbench:gnfs&amp;level=advanced\""));
        assert!(walk_a.contains("<svg class=\"graph-svg\""));
        assert!(walk_a.contains("aria-labelledby=\"graph-svg-title graph-svg-desc\""));
        assert!(walk_a.contains("id=\"neighborhood-map\""));
        assert!(walk_a.contains("../v1/factordb/graph?node=workbench:gnfs&amp;level=advanced"));
        assert!(map_adv.contains("href=\"graph/path?level=advanced\">Path Finder</a>"));
    }

    #[test]
    fn research_graph_path_finder_solves_and_explains_routes() {
        let store = FactorDbStore::new(None, 100);

        // Default route: F6 -> ECM
        let default_html = store.render_graph_path_html(None, None, None).unwrap();
        assert!(default_html.contains("Research Graph Path Finder"));
        assert!(default_html.contains("2. Route Summary ("));
        assert!(default_html.contains("F6"));
        assert!(default_html.contains("ECM"));
        assert!(default_html.contains("Total score:"));
        assert!(default_html.contains("<strong>Why?</strong>"));
        assert!(default_html.contains("href=\"../graph?node="));
        assert!(!default_html.contains("<script"));

        // Multi-hop track -> benchmark record path preserving advanced difficulty and ../ prefix
        let track_to_rsa155 = store
            .render_graph_path_html(
                Some("track:foundations"),
                Some("record:RSA-155"),
                Some("advanced"),
            )
            .unwrap();
        assert!(track_to_rsa155.contains("2. Route Summary ("));
        assert!(track_to_rsa155.contains("Foundations Track (FND)"));
        assert!(track_to_rsa155.contains("RSA-155"));
        assert!(track_to_rsa155.contains("level=advanced"));
        assert!(track_to_rsa155.contains("href=\"../tracks/foundations?level=advanced\""));

        // Same start and target -> 0-hop clean summary
        let same_node = store
            .render_graph_path_html(
                Some("workbench:rsa"),
                Some("workbench:rsa"),
                Some("beginner"),
            )
            .unwrap();
        assert!(same_node.contains("2. Route Summary (0 hops)"));
        assert!(same_node.contains("level=beginner"));

        // Unstored record connects cleanly via level-fit recommendations
        let unstored_to_wb = store
            .render_graph_path_html(Some("8051"), Some("workbench:gnfs"), None)
            .unwrap();
        assert!(unstored_to_wb.contains("2. Route Summary ("));

        // Sinkless catalog method with no incoming edges -> helpful empty state
        let no_path = store
            .render_graph_path_html(Some("workbench:gnfs"), Some("method:trial"), None)
            .unwrap();
        assert!(no_path.contains("2. No Direct Route Found (within 6 hops)"));

        // Deterministic repeated renders (including SVG path highlighting)
        let a = store
            .render_graph_path_html(
                Some("method:pm1"),
                Some("workbench:cunningham"),
                Some("intermediate"),
            )
            .unwrap();
        let b = store
            .render_graph_path_html(
                Some("method:pm1"),
                Some("workbench:cunningham"),
                Some("intermediate"),
            )
            .unwrap();
        assert_eq!(a, b);
        assert!(a.contains("<svg class=\"graph-svg\""));
        assert!(a.contains("aria-labelledby=\"path-svg-title path-svg-desc\""));
        assert!(a.contains("marker-end=\"url(#graph-path-arrow)\""));
        assert!(a.contains("graph-svg-node-center"));
        assert!(a.contains("../../v1/factordb/graph?from=method:pm1&amp;to=workbench:cunningham&amp;level=intermediate"));

        // Invalid explicit endpoints return 404 NOT_FOUND
        assert_eq!(
            store
                .render_graph_path_html(Some("unknown:xyz"), None, None)
                .err()
                .unwrap()
                .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            store
                .render_graph_path_html(None, Some("topic:missing"), None)
                .err()
                .unwrap()
                .0,
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn research_graph_json_api_supports_catalog_filters_node_and_path_modes() {
        let store = FactorDbStore::new(None, 100);

        // Catalog mode: deterministic ordering and 7 category counts
        let catalog_a = store
            .graph_json(None, None, None, None, Some("intermediate"), None)
            .unwrap();
        let catalog_b = store
            .graph_json(None, None, None, None, Some("intermediate"), None)
            .unwrap();
        assert_eq!(catalog_a.mode, "catalog");
        assert_eq!(catalog_a.level, "intermediate");
        assert_eq!(catalog_a.summary.category_counts.len(), 7);
        assert!(catalog_a.summary.returned_nodes > 40);
        assert!(!catalog_a.edges.is_empty());
        assert_eq!(
            serde_json::to_value(&catalog_a).unwrap(),
            serde_json::to_value(&catalog_b).unwrap()
        );

        // Category filtering in catalog mode + limit
        let topics_only = store
            .graph_json(None, None, None, Some("topics"), Some("advanced"), Some(5))
            .unwrap();
        assert_eq!(topics_only.category_filter.as_deref(), Some("topic"));
        assert_eq!(topics_only.level, "advanced");
        assert!(!topics_only.nodes.is_empty());
        assert!(topics_only.nodes.iter().all(|n| n.category == "topic"));
        assert!(topics_only.edges.len() <= 5);

        // Node neighborhood mode + category filter + trails
        let node_resp = store
            .graph_json(
                Some("workbench:gnfs"),
                None,
                None,
                Some("topic"),
                Some("advanced"),
                Some(4),
            )
            .unwrap();
        assert_eq!(node_resp.mode, "node");
        assert_eq!(
            node_resp.active_node.as_ref().map(|n| n.id.as_str()),
            Some("workbench:gnfs")
        );
        assert!(node_resp.edges.len() <= 4);
        assert!(node_resp
            .edges
            .iter()
            .all(|e| e.to.as_deref().is_some_and(|t| t.starts_with("topic:"))));
        assert!(!node_resp.trails.is_empty());

        // Path mode
        let path_resp = store
            .graph_json(
                None,
                Some("record:F6"),
                Some("topic:ecm"),
                None,
                Some("beginner"),
                None,
            )
            .unwrap();
        assert_eq!(path_resp.mode, "path");
        assert_eq!(path_resp.level, "beginner");
        let path = path_resp.path.expect("path summary should be populated");
        assert!(path.found);
        assert!(path.hop_count >= 1);
        assert!(path.total_score > 0);
        assert_eq!(path.hops.len(), path.hop_count);

        // Validation errors: unknown category -> 400, partial path -> 400, unknown node -> 404
        assert_eq!(
            store
                .graph_json(None, None, None, Some("bogus"), None, None)
                .err()
                .unwrap()
                .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            store
                .graph_json(None, Some("workbench:gnfs"), None, None, None, None)
                .err()
                .unwrap()
                .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            store
                .graph_json(Some("unknown:xyz"), None, None, None, None, None)
                .err()
                .unwrap()
                .0,
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn persist_locked_reports_error_when_parent_is_file_and_keeps_memory_state() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "crypto-lab-persist-err-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&tmp_dir).unwrap();
        let blocker = tmp_dir.join("blocker");
        fs::write(&blocker, b"not a directory").unwrap();

        let snap_path = blocker.join("factordb.json");
        let store = FactorDbStore::new(Some(snap_path), 100);

        // Direct persist_locked call surfaces the filesystem error
        let err = store.persist_locked(&store.records.read().unwrap());
        assert!(err.is_err());

        // In-memory store continues functioning even when persistence fails
        let res = store
            .submit("8051", &["83".to_string(), "97".to_string()], "fermat")
            .unwrap();
        assert_eq!(res.status, Status::FullyFactored);
        let looked = store.lookup("8051").unwrap();
        assert!(looked.cached);
        assert_eq!(looked.record.status, Status::FullyFactored);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
