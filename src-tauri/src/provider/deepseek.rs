use crate::provider::{
    AccountConfig, BalanceState, ProviderSnapshot, empty_periods, http_get_json, money,
    no_key_error, parse_f64,
};
use chrono::Utc;

const BALANCE_URL: &str = "https://api.deepseek.com/user/balance";

fn needs_key(api_key: &str) -> std::result::Result<(), String> {
    if api_key.trim().is_empty() {
        return Err(no_key_error("deepseek"));
    }
    Ok(())
}

// Parse the DeepSeek balance payload into a BalanceState. The money fields are
// strings that must be parsed with parse_f64. Returns an error when there is no
// usable balance row.
fn parse_balance(value: &serde_json::Value) -> std::result::Result<BalanceState, String> {
    let infos = value
        .get("balance_infos")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "余额不可用".to_string())?;
    let row = infos.first().ok_or_else(|| "余额不可用".to_string())?;

    let currency = row
        .get("currency")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "余额不可用".to_string())?
        .to_string();

    let remaining = row
        .get("total_balance")
        .and_then(|v| v.as_str())
        .and_then(parse_f64)
        .ok_or_else(|| "余额不可用".to_string())?;

    let granted = row
        .get("granted_balance")
        .and_then(|v| v.as_str())
        .and_then(parse_f64);
    let topped = row
        .get("topped_up_balance")
        .and_then(|v| v.as_str())
        .and_then(parse_f64);

    let total = match (granted, topped) {
        (Some(g), Some(t)) => g + t,
        _ => remaining,
    };

    let used_percent = if total > 0.0 {
        ((total - remaining) / total * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let note = match (granted, topped) {
        (Some(g), Some(t)) => {
            Some(format!("赠 {} · 充 {}", money(&currency, g), money(&currency, t)))
        }
        _ => None,
    };

    Ok(BalanceState {
        remaining,
        total,
        used_percent,
        currency,
        note,
    })
}

pub fn fetch(acct: &AccountConfig) -> std::result::Result<ProviderSnapshot, String> {
    needs_key(&acct.api_key)?;

    let json = http_get_json(BALANCE_URL, &acct.api_key)?;
    let balance = parse_balance(&json)?;

    Ok(ProviderSnapshot {
        id: String::new(),
        vendor_id: "deepseek".into(),
        label: acct.label.clone(),
        color: "#888888".into(),
        kind: crate::provider::ProviderKind::Balance,
        status: "ok".into(),
        windows: None,
        balance: Some(balance),
        periods: empty_periods(),
        data_source: Some("official balance API".into()),
        data_updated_at: Some(Utc::now()),
        plan_label: None,
        error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_balance_merges_granted_and_topped() {
        let value: serde_json::Value = serde_json::from_str(
            r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"110.00","granted_balance":"10.00","topped_up_balance":"100.00"}]}"#,
        )
        .unwrap();

        let b = parse_balance(&value).unwrap();
        assert_eq!(b.remaining, 110.00);
        assert_eq!(b.total, 110.00);
        assert_eq!(b.used_percent, 0.0);
        assert_eq!(b.currency, "CNY");
        let note = b.note.expect("note present");
        assert!(note.contains("赠"));
        assert!(note.contains("充"));
    }

    #[test]
    fn empty_api_key_is_rejected() {
        assert!(needs_key("").is_err());
        assert!(needs_key("   ").is_err());
        assert!(needs_key("sk-test").is_ok());
    }
}
