// opencode Go — subscription usage-window provider.
// Two candidate endpoints are tried in order; the first that yields a parseable
// usage body wins. The response exposes per-window utilization percentages that
// drive the ring fill, so `percent` maps directly to used_percent.

use chrono::{DateTime, Local, Utc};

use crate::provider::{
    empty_periods, http_get_json, no_key_error, parse_f64, AccountConfig, ProviderKind,
    ProviderSnapshot, ProviderWindows,
};
use crate::snapshot::WindowState;

const ENDPOINTS: [&str; 2] = [
    "https://opencode.ai/zen/go/v1/usage",
    "https://opencode.ai/api/v1/usage",
];

pub fn fetch(acct: &AccountConfig) -> std::result::Result<ProviderSnapshot, String> {
    if acct.api_key.trim().is_empty() {
        return Err(no_key_error("opencode_go"));
    }

    let mut last_err = String::from("usage endpoint unavailable");
    for url in ENDPOINTS {
        let body = match http_get_json(url, &acct.api_key) {
            Ok(v) => v,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        let windows = match parse_usage(&body) {
            Ok(w) => w,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        return Ok(ProviderSnapshot {
            id: String::new(),
            vendor_id: "opencode_go".into(),
            label: String::new(),
            color: "#888888".into(),
            kind: ProviderKind::Subscription,
            status: "ok".into(),
            plan_label: Some("GO · $10".into()),
            data_source: Some("opencode usage API".into()),
            data_updated_at: Some(Utc::now()),
            windows: Some(windows),
            balance: None,
            periods: empty_periods(),
            error: None,
        });
    }
    Err(last_err)
}

/// Parse the top-level response (`{ "usage": { rolling, weekly, monthly } }`)
/// into subscription windows. Tolerates a bare `usage` object too.
pub fn parse_usage(value: &serde_json::Value) -> std::result::Result<ProviderWindows, String> {
    let root = value.get("usage").unwrap_or(value);
    Ok(ProviderWindows {
        rolling: parse_window(root.get("rolling"))?,
        weekly: parse_window(root.get("weekly"))?,
        monthly: parse_window(root.get("monthly"))?,
    })
}

fn parse_window(w: Option<&serde_json::Value>) -> std::result::Result<WindowState, String> {
    let w = w.ok_or_else(|| "missing window".to_string())?;
    let status = w.get("status").and_then(|v| v.as_str()).unwrap_or("");
    let mut used_percent = extract_percent(w)?;
    if status == "rate-limited" {
        used_percent = 100.0;
    }
    let used_percent = used_percent.clamp(0.0, 100.0);
    let resets_at = w
        .get("resetsAt")
        .and_then(|v| v.as_str())
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));
    let resets_label = resets_at.map(resets_label).unwrap_or_default();
    Ok(WindowState {
        used_percent,
        resets_at,
        resets_label,
    })
}

/// Windows report `percent` directly (number, or an object `{ percent: N }`),
/// falling back to `used`/`limit` when present.
fn extract_percent(w: &serde_json::Value) -> std::result::Result<f64, String> {
    if let Some(p) = w.get("percent") {
        if let Some(n) = percent_from_value(p) {
            return Ok(n);
        }
        return Err("invalid window percent".to_string());
    }
    let used = w.get("used").and_then(|v| percent_from_value(v));
    let limit = w.get("limit").and_then(|v| percent_from_value(v));
    if let (Some(u), Some(l)) = (used, limit) {
        if l != 0.0 {
            return Ok(u / l * 100.0);
        }
    }
    Err("window has no usable percent".to_string())
}

fn percent_from_value(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => parse_f64(s),
        serde_json::Value::Object(o) => o.get("percent").and_then(percent_from_value),
        _ => None,
    }
}

fn resets_label(ts: DateTime<Utc>) -> String {
    format!("{}", ts.with_timezone(&Local).format("%m-%d %H:%M"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> serde_json::Value {
        json!({
            "usage": {
                "rolling": { "status": "ok", "percent": 20, "resetsAt": "2026-08-23T15:49:42Z" },
                "weekly": { "status": "ok", "percent": 50, "resetsAt": "2026-08-24T00:00:00Z" },
                "monthly": { "status": "rate-limited", "percent": 100, "resetsAt": "2026-09-01T00:00:00Z" }
            }
        })
    }

    #[test]
    fn parses_three_windows() {
        let w = parse_usage(&fixture()).unwrap();
        assert_eq!(w.rolling.used_percent, 20.0);
        assert!(w.rolling.resets_at.is_some());
        assert_eq!(w.weekly.used_percent, 50.0);
        assert_eq!(w.monthly.used_percent, 100.0);
        assert!(w.monthly.resets_at.is_some());
        assert!(!w.rolling.resets_label.is_empty());
        assert!(!w.weekly.resets_label.is_empty());
        assert!(!w.monthly.resets_label.is_empty());
    }

    #[test]
    fn percent_can_be_object() {
        let v = json!({
            "usage": {
                "rolling": { "status": "ok", "percent": { "percent": 35 }, "resetsAt": "2026-08-23T15:49:42Z" },
                "weekly": { "status": "ok", "percent": 10, "resetsAt": "2026-08-24T00:00:00Z" },
                "monthly": { "status": "ok", "percent": 5, "resetsAt": "2026-09-01T00:00:00Z" }
            }
        });
        let w = parse_usage(&v).unwrap();
        assert_eq!(w.rolling.used_percent, 35.0);
        assert_eq!(w.weekly.used_percent, 10.0);
        assert_eq!(w.monthly.used_percent, 5.0);
    }

    #[test]
    fn falls_back_to_used_limit() {
        let v = json!({
            "usage": {
                "rolling": { "status": "ok", "used": 25, "limit": 200, "resetsAt": "2026-08-23T15:49:42Z" },
                "weekly": { "status": "ok", "percent": 10, "resetsAt": "2026-08-24T00:00:00Z" },
                "monthly": { "status": "ok", "percent": 5, "resetsAt": "2026-09-01T00:00:00Z" }
            }
        });
        let w = parse_usage(&v).unwrap();
        assert!((w.rolling.used_percent - 12.5).abs() < 1e-9);
    }

    #[test]
    fn empty_key_errors() {
        let acct = AccountConfig {
            id: "x".into(),
            vendor_id: "opencode_go".into(),
            label: String::new(),
            api_key: String::new(),
            platform_token: String::new(),
            access_key: String::new(),
            secret_key: String::new(),
            base_url: String::new(),
            budget: None,
            budget_reset_day: None,
            enabled: true,
        };
        let err = fetch(&acct).unwrap_err();
        assert!(err.contains("API Key"));
    }
}
