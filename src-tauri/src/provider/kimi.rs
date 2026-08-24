use chrono::Utc;

use crate::provider::{no_key_error, parse_f64, http_get_json, money, empty_periods, AccountConfig, BalanceState, ProviderKind, ProviderSnapshot};

// Kimi / Moonshot balance adapter.
// Data lives under `data.balance_infos`; money fields are strings.

const ENDPOINT: &str = "https://api.moonshot.cn/v1/users/me/balance";

pub fn fetch(acct: &AccountConfig) -> std::result::Result<ProviderSnapshot, String> {
    if acct.api_key.trim().is_empty() {
        return Err(no_key_error("kimi"));
    }

    let value = http_get_json(ENDPOINT, &acct.api_key)?;
    let balance = parse_balance(&value)?;

    Ok(ProviderSnapshot {
        id: String::new(),
        vendor_id: "kimi".into(),
        label: String::new(),
        color: "#888888".into(),
        kind: ProviderKind::Balance,
        status: "ok".into(),
        windows: None,
        balance: Some(balance),
        periods: empty_periods(),
        data_source: Some("Kimi balance API".into()),
        data_updated_at: Some(Utc::now()),
        plan_label: None,
        error: None,
    })
}

fn parse_balance(value: &serde_json::Value) -> std::result::Result<BalanceState, String> {
    let infos = value
        .get("data")
        .and_then(|d| d.get("balance_infos"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| "余额不可用".to_string())?;

    let info = infos
        .first()
        .ok_or_else(|| "余额不可用".to_string())?;

    let currency = info
        .get("currency")
        .and_then(|c| c.as_str())
        .unwrap_or("CNY")
        .to_string();

    let remaining = info
        .get("total_balance")
        .and_then(|v| v.as_str())
        .and_then(parse_f64)
        .ok_or_else(|| "余额不可用".to_string())?;

    let granted = info
        .get("granted_balance")
        .and_then(|v| v.as_str())
        .and_then(parse_f64)
        .unwrap_or(0.0);
    let topped = info
        .get("topped_up_balance")
        .and_then(|v| v.as_str())
        .and_then(parse_f64)
        .unwrap_or(0.0);

    let total = granted + topped;
    let used_percent = if total > 0.0 {
        (((total - remaining) / total) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let note = if granted > 0.0 || topped > 0.0 {
        Some(format!("赠 {} · 充 {}", money(&currency, granted), money(&currency, topped)))
    } else {
        None
    };

    Ok(BalanceState {
        remaining,
        total,
        used_percent,
        currency,
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"code":0,"status":true,"data":{"balance_infos":[{"currency":"CNY","total_balance":"55.00","granted_balance":"0.00","topped_up_balance":"55.00"}]},"scode":"0x0"}"#;

    fn sample_value() -> serde_json::Value {
        serde_json::from_str(SAMPLE).unwrap()
    }

    #[test]
    fn parse_balance_happy_path() {
        let state = parse_balance(&sample_value()).unwrap();
        assert_eq!(state.remaining, 55.00);
        assert_eq!(state.total, 55.00);
        assert_eq!(state.used_percent, 0.0);
        assert_eq!(state.currency, "CNY");
        assert!(state.note.as_ref().unwrap().contains("充"));
    }

    #[test]
    fn parse_balance_empty_infos() {
        let v = serde_json::json!({"data": {"balance_infos": []}});
        assert!(parse_balance(&v).is_err());
    }

    #[test]
    fn parse_balance_missing_data() {
        let v = serde_json::json!({"code": 0});
        assert!(parse_balance(&v).is_err());
    }

    #[test]
    fn fetch_rejects_empty_api_key() {
        let acct = AccountConfig {
            id: "x".into(),
            vendor_id: "kimi".into(),
            label: "".into(),
            api_key: "   ".into(),
            platform_token: "".into(),
            access_key: "".into(),
            secret_key: "".into(),
            base_url: "".into(),
            budget: None,
            budget_reset_day: None,
            enabled: true,
        };
        let err = fetch(&acct).unwrap_err();
        assert_eq!(err, no_key_error("kimi"));
    }
}
