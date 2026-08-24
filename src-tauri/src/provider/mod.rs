// Generic multi-vendor (pay-as-you-go balance + subscription-window) tracking.
// Each vendor is a `FetchFn(&AccountConfig) -> Result<ProviderSnapshot, String>`
// registered in `vendor_fns()`. Vendors live in provider/<vendor>.rs and must
// NOT edit shared files — they only implement their own `pub fn fetch`.
//
// Credentials live in providers.json under the OS data dir (never printed).

use anyhow::{anyhow, Result};
use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::snapshot::{PeriodView, WindowState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Subscription,
    Balance,
}

#[derive(Debug, Clone, Serialize)]
pub struct BalanceState {
    pub remaining: f64,
    pub total: f64,
    pub used_percent: f64,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderSnapshot {
    pub id: String,
    pub vendor_id: String,
    pub label: String,
    pub color: String,
    pub kind: ProviderKind,
    pub status: String, // ok | no_key | auth_error | error | pending
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_updated_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub windows: Option<ProviderWindows>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub balance: Option<BalanceState>,
    pub periods: HashMap<String, PeriodView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderWindows {
    pub rolling: WindowState,
    pub weekly: WindowState,
    pub monthly: WindowState,
}

// =====================================================================
// Config (providers.json)
// =====================================================================

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderConfig {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub accounts: Vec<AccountConfig>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccountConfig {
    pub id: String,
    pub vendor_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub platform_token: String,
    #[serde(default)]
    pub access_key: String,
    #[serde(default)]
    pub secret_key: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub budget: Option<f64>,
    #[serde(default)]
    pub budget_reset_day: Option<u32>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

fn config_path() -> Option<std::path::PathBuf> {
    let mut path = dirs::data_local_dir()?;
    path.push("tally");
    let _ = std::fs::create_dir_all(&path);
    path.push("providers.json");
    Some(path)
}

pub fn load_config() -> Result<ProviderConfig> {
    let Some(path) = config_path() else {
        return Err(anyhow!("no data dir"));
    };
    if !path.exists() {
        return Ok(default_config());
    }
    let body = std::fs::read_to_string(&path).map_err(|e| anyhow!("read {}: {e}", path.display()))?;
    let cfg: ProviderConfig =
        serde_json::from_str(&body).map_err(|e| anyhow!("parse {}: {e}", path.display()))?;
    Ok(cfg)
}

fn save_config(cfg: &ProviderConfig) -> Result<()> {
    let Some(path) = config_path() else {
        return Err(anyhow!("no data dir"));
    };
    let body = serde_json::to_string_pretty(cfg)?;
    std::fs::write(&path, body).map_err(|e| anyhow!("write {}: {e}", path.display()))
}

/// A template config listing the supported vendors (no keys) so the frontend
/// can show "add account" options without a write.
pub fn default_config() -> ProviderConfig {
    ProviderConfig {
        version: 1,
        accounts: Vec::new(),
    }
}

/// Public list of supported vendors (id, display name, kind, color).
pub const VENDORS: &[VendorInfo] = &[
    VendorInfo { id: "opencode_go", name: "opencode Go", kind: ProviderKind::Subscription, color: "#7aa2ff" },
    VendorInfo { id: "deepseek", name: "DeepSeek", kind: ProviderKind::Balance, color: "#5ad0ff" },
    VendorInfo { id: "kimi", name: "Kimi · 月之暗面", kind: ProviderKind::Balance, color: "#ff9f7a" },
    VendorInfo { id: "siliconflow", name: "硅基流动 SiliconFlow", kind: ProviderKind::Balance, color: "#b48cff" },
    VendorInfo { id: "stepfun", name: "阶跃星辰 StepFun", kind: ProviderKind::Balance, color: "#63e6be" },
    VendorInfo { id: "openai", name: "OpenAI", kind: ProviderKind::Balance, color: "#4ecba0" },
];

#[derive(Debug, Clone, Copy, Serialize)]
pub struct VendorInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: ProviderKind,
    pub color: &'static str,
}

pub fn vendor_by_id(id: &str) -> Option<&'static VendorInfo> {
    VENDORS.iter().find(|v| v.id == id)
}

pub fn vendor_kind(id: &str) -> ProviderKind {
    vendor_by_id(id).map(|v| v.kind).unwrap_or(ProviderKind::Balance)
}

pub fn vendor_color(id: &str) -> &'static str {
    vendor_by_id(id).map(|v| v.color).unwrap_or("#888888")
}

// =====================================================================
// Registry (vendor fetch fns)
// =====================================================================

pub type FetchFn = fn(&AccountConfig) -> std::result::Result<ProviderSnapshot, String>;

mod opencode_go;
mod deepseek;
mod kimi;
mod siliconflow;
mod stepfun;
mod openai;

pub fn vendor_fns() -> &'static HashMap<&'static str, FetchFn> {
    static REG: OnceLock<HashMap<&'static str, FetchFn>> = OnceLock::new();
    REG.get_or_init(|| {
        let mut m: HashMap<&'static str, FetchFn> = HashMap::new();
        m.insert("opencode_go", opencode_go::fetch);
        m.insert("deepseek", deepseek::fetch);
        m.insert("kimi", kimi::fetch);
        m.insert("siliconflow", siliconflow::fetch);
        m.insert("stepfun", stepfun::fetch);
        m.insert("openai", openai::fetch);
        m
    })
}

// =====================================================================
// Helpers shared by vendor implementations
// =====================================================================

pub fn no_key_error(vendor: &str) -> String {
    format!("{vendor}: 未配置 API Key")
}

pub fn parse_f64(v: &str) -> Option<f64> {
    v.trim().parse::<f64>().ok()
}

pub fn http_get_json(url: &str, api_key: &str) -> Result<serde_json::Value, String> {
    let req = ureq::get(url)
        .set("Authorization", &format!("Bearer {api_key}"))
        .set("Accept", "application/json")
        .set("User-Agent", "Tally")
        .timeout(std::time::Duration::from_secs(15));
    let resp = req
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("HTTP {code}"),
            ureq::Error::Transport(t) => format!("网络错误: {t}"),
        })?;
    resp.into_json().map_err(|e| format!("响应不是 JSON: {e}"))
}

/// Timestamp seconds -> Utc DateTime.
pub fn ts_to_utc(secs: Option<i64>) -> Option<DateTime<Utc>> {
    secs.and_then(|s| Utc.timestamp_opt(s, 0).single())
}

pub fn money(currency: &str, v: f64) -> String {
    let sym = match currency {
        "CNY" | "RMB" => "¥",
        "USD" | "usd" => "$",
        _ => &*currency,
    };
    format!("{sym}{v:.2}")
}

// =====================================================================
// Collect: read config -> fetch each enabled account -> cache
// =====================================================================

const MIN_TTL: std::time::Duration = std::time::Duration::from_secs(60);

struct CacheEntry {
    account_id: String,
    fetched_at: Instant,
    value: ProviderSnapshot,
}

fn cache() -> &'static Mutex<Option<Vec<CacheEntry>>> {
    static C: OnceLock<Mutex<Option<Vec<CacheEntry>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

fn empty_periods() -> HashMap<String, PeriodView> {
    HashMap::new()
}

pub fn collect(refresh_ms: u64) -> Vec<ProviderSnapshot> {
    let ttl = std::time::Duration::from_millis(refresh_ms).max(MIN_TTL);
    let ids: Vec<String> = load_config()
        .map(|c| c.accounts.into_iter().filter(|a| a.enabled).map(|a| a.id).collect())
        .unwrap_or_default();

    let mut result: Vec<ProviderSnapshot> = Vec::new();
    for id in ids {
        let snap = {
            let guard = cache().lock().unwrap();
            guard.as_ref().and_then(|entries| {
                entries
                    .iter()
                    .find(|e| e.account_id == id && e.fetched_at.elapsed() < ttl)
                    .map(|e| e.value.clone())
            })
        };
        if let Some(s) = snap {
            result.push(s);
            continue;
        }
        let fetched = fetch_account(&id);
        {
            let mut guard = cache().lock().unwrap();
            let entries = guard.get_or_insert_with(Vec::new);
            entries.retain(|e| e.account_id != id);
            entries.push(CacheEntry {
                account_id: id,
                fetched_at: Instant::now(),
                value: fetched.clone(),
            });
        }
        result.push(fetched);
    }
    result
}

fn fetch_account(id: &str) -> ProviderSnapshot {
    let cfg = match load_config() {
        Ok(c) => c,
        Err(_) => return provider_error(id, "读取配置失败"),
    };
    let acct = match cfg.accounts.into_iter().find(|a| a.id == id) {
        Some(a) => a,
        None => return provider_error(id, "账号不存在"),
    };
    let vendor = acct.vendor_id.clone();
    let label = not_empty(&acct.label).unwrap_or_else(|| vendor.clone());
    match vendor_fns().get(vendor.as_str()) {
        Some(f) => match f(&acct) {
            Ok(mut s) => {
                s.id = id.to_string();
                s.vendor_id = vendor.clone();
                s.label = label;
                s.color = vendor_color(&vendor).to_string();
                s
            }
            Err(e) => {
                let display = not_empty(&acct.label).unwrap_or_else(|| vendor.clone());
                ProviderSnapshot {
                    id: id.to_string(),
                    vendor_id: vendor.clone(),
                    label: display,
                    color: vendor_color(&vendor).to_string(),
                    kind: vendor_kind(&vendor),
                    status: "error".into(),
                    windows: None,
                    balance: None,
                    periods: empty_periods(),
                    data_source: None,
                    data_updated_at: None,
                    plan_label: None,
                    error: Some(e),
                }
            }
        },
        None => provider_error(id, "未知厂商"),
    }
}

fn provider_error(id: &str, msg: &str) -> ProviderSnapshot {
    ProviderSnapshot {
        id: id.to_string(),
        vendor_id: String::new(),
        label: id.to_string(),
        color: "#888888".into(),
        kind: ProviderKind::Balance,
        status: "error".into(),
        windows: None,
        balance: None,
        periods: empty_periods(),
        data_source: None,
        data_updated_at: None,
        plan_label: None,
        error: Some(msg.to_string()),
    }
}

fn not_empty(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

/// Filled by the frontend: create/update an account, then save to disk.
pub fn upsert_account(acct: AccountConfig) -> Result<()> {
    let mut cfg = load_config()?;
    if let Some(existing) = cfg.accounts.iter_mut().find(|a| a.id == acct.id) {
        *existing = acct;
    } else {
        cfg.accounts.push(acct);
    }
    // Invalidate cache for this account on next collect.
    *cache().lock().unwrap() = None;
    save_config(&cfg)
}

pub fn delete_account(id: &str) -> Result<()> {
    let mut cfg = load_config()?;
    cfg.accounts.retain(|a| a.id != id);
    save_config(&cfg)
}

/// Masked view for the UI: never exposes real credentials.
pub fn masked_config() -> ProviderConfig {
    let cfg = load_config().unwrap_or_default();
    let accounts = cfg
        .accounts
        .into_iter()
        .map(|a| AccountConfig {
            enabled: a.enabled,
            ..mask_account(a)
        })
        .collect();
    ProviderConfig {
        version: cfg.version,
        accounts,
    }
}

fn mask_account(mut a: AccountConfig) -> AccountConfig {
    a.api_key = mask(&a.api_key);
    a.platform_token = "".to_string(); // never shown
    a.access_key = mask(&a.access_key);
    a.secret_key = "".to_string(); // never shown
    a
}

fn mask(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    if s.len() <= 8 {
        return "••••".to_string();
    }
    format!("{}••••{}", &s[..4], &s[s.len() - 4..])
}

pub fn has_credentials(a: &AccountConfig) -> bool {
    !a.api_key.trim().is_empty()
        || !a.platform_token.trim().is_empty()
        || (!a.access_key.trim().is_empty() && !a.secret_key.trim().is_empty())
}
