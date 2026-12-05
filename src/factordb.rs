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
pub struct NumberRecord {
    pub n: String,
    pub digits: usize,
    pub status: Status,
    pub known_factors: Vec<FactorPower>,
    pub remaining: Option<String>,
    pub history: Vec<FactorDiscovery>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LookupResponse {
    pub cached: bool,
    #[serde(flatten)]
    pub record: NumberRecord,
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
            updated_at: ts,
        },
        Some(false) => NumberRecord {
            n: n_str.to_string(),
            digits,
            status: Status::Composite,
            known_factors: Vec::new(),
            remaining: Some(n_str.to_string()),
            history: Vec::new(),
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

fn record_discovery(history: &mut Vec<FactorDiscovery>, factor_str: &str, method: &str, ts: u64) {
    if !history
        .iter()
        .any(|d| d.factor == factor_str && d.method == method)
    {
        history.push(FactorDiscovery {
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
                record_discovery(&mut record.history, &p_str, method, ts);
            }
        } else {
            add_factor_power(&mut record.known_factors, &factor_str, count);
            record_discovery(&mut record.history, &factor_str, method, ts);
        }
    } else {
        add_factor_power(&mut record.known_factors, &factor_str, count);
        record_discovery(&mut record.history, &factor_str, method, ts);
    }

    finalize_remaining(record, rem, method, ts);
    Ok(true)
}

fn finalize_remaining(record: &mut NumberRecord, rem: BigUint, method: &str, ts: u64) {
    record.updated_at = ts;
    if rem.is_one() {
        record.remaining = None;
        record.status = if record.known_factors.len() == 1 && record.known_factors[0].exponent == 1
        {
            Status::Prime
        } else {
            Status::FullyFactored
        };
        return;
    }

    let rem_str = rem.to_string();
    match rem.classify_primality() {
        Some(true) => {
            add_factor_power(&mut record.known_factors, &rem_str, 1);
            record_discovery(&mut record.history, &rem_str, method, ts);
            record.remaining = None;
            record.status = Status::FullyFactored;
        }
        None => {
            // Probable prime cofactor > 63 bits
            add_factor_power(&mut record.known_factors, &rem_str, 1);
            record_discovery(&mut record.history, &rem_str, method, ts);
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
}

impl FactorDbStore {
    pub fn default_snapshot_path() -> Option<PathBuf> {
        if let Ok(path) = std::env::var("CRYPTO_LAB_FACTORDB_PATH") {
            if !path.trim().is_empty() {
                return Some(PathBuf::from(path));
            }
        }
        let default_dir = PathBuf::from("/var/lib/crypto-lab");
        if default_dir.is_dir() {
            return Some(default_dir.join("factordb.json"));
        }
        None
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

    fn persist_locked(&self, map: &HashMap<String, NumberRecord>) {
        let Some(ref path) = self.snapshot_path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut records: Vec<&NumberRecord> = map.values().collect();
        records.sort_by(|a, b| a.n.cmp(&b.n));
        if let Ok(json) = serde_json::to_string_pretty(&records) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, path);
            }
        }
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
        self.persist_locked(map);
    }

    pub fn lookup(&self, raw_n: &str) -> Result<LookupResponse, MathError> {
        let (n_str, val) = parse_positive_biguint(raw_n)?;
        if let Some(rec) = self.records.read().unwrap().get(&n_str).cloned() {
            return Ok(LookupResponse {
                cached: true,
                record: rec,
            });
        }
        Ok(LookupResponse {
            cached: false,
            record: classify_initial(&n_str, &val),
        })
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
        })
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
