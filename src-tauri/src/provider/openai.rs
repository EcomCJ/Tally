use crate::provider::{AccountConfig, BalanceState, ProviderSnapshot, http_get_json, money, no_key_error};
use chrono::{Datelike, TimeZone, Utc};
use std::collections::HashMap;

use crate::snapshot::PeriodView;

const COSTS_URL: &str = "https://api.openai.com/v1/organization/costs";

fn needs_key(api_key: &str) -> std::result::Result<(), String> {
    if api_key.trim().is_empty() {
        return Err(no_key_error("openai"));
    }
    Ok(())
}

// Parse the OpenAI organization costs payload into (spent, balance).
// `spent` is the sum of data[].amount.value. `balance` is only built when a
// positive budget is supplied; otherwise None (periods still carry the spend).
fn parse_costs(
    value: &serde_json::Value,
    budget: Option<f64>,
) -> std::result::Result<(f64, Option<BalanceState>), String> {
    let items = value
        .get("data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "接口未返回费用数据".to_string())?;

    let spent = items
        .iter()
        .filter_map(|item| {
            item.get("amount")
                .and_then(|a| a.get("value"))
                .and_then(|v| v.as_f64())
        })
        .sum::<f64>();

    let balance = match budget {
        Some(b) if b > 0.0 => {
            let remaining = (b - spent).max(0.0);
            let used_percent = (spent / b * 100.0).clamp(0.0, 100.0);
            Some(BalanceState {
                remaining,
                total: b,
                used_percent,
                currency: "USD".to_string(),
                note: Some(format!("本月已花 {}", money("$", spent))),
            })
        }
        _ => None,
    };

    Ok((spent, balance))
}

pub fn fetch(acct: &AccountConfig) -> std::result::Result<ProviderSnapshot, String> {
    needs_key(&acct.api_key)?;

    let now_local = chrono::Local::now();
    let start_local = chrono::Local
        .with_ymd_and_hms(now_local.year(), now_local.month(), 1, 0, 0, 0)
        .single()
        .ok_or_else(|| "无法计算月初时间".to_string())?;
    let start_time = start_local.timestamp();
    let end_time = now_local.timestamp() + 60;

    let url = format!(
        "{COSTS_URL}?start_time={start_time}&end_time={end_time}&bucket_width=1d&limit=180"
    );
    let json = http_get_json(&url, &acct.api_key)?;
    let (spent, balance) = parse_costs(&json, acct.budget)?;

    let mut periods: HashMap<String, PeriodView> = HashMap::new();
    let view = PeriodView {
        tokens: Default::default(),
        requests: 0,
        api_equiv: spent,
    };
    periods.insert("today".to_string(), view.clone());
    periods.insert("mtd".to_string(), view);

    Ok(ProviderSnapshot {
        id: String::new(),
        vendor_id: "openai".into(),
        label: acct.label.clone(),
        color: "#888888".into(),
        kind: crate::provider::ProviderKind::Balance,
        status: "ok".into(),
        windows: None,
        balance,
        periods,
        data_source: Some("OpenAI organization costs".into()),
        data_updated_at: Some(Utc::now()),
        plan_label: None,
        error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{"data":[{"amount":{"value":1.25,"currency":"usd"}},{"amount":{"value":0.75,"currency":"usd"}}]}"#;

    #[test]
    fn parse_costs_with_budget() {
        let value: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let (spent, balance) = parse_costs(&value, Some(20.0)).unwrap();

        assert_eq!(spent, 2.0);
        let b = balance.expect("balance should be present");
        assert_eq!(b.remaining, 18.0);
        assert_eq!(b.total, 20.0);
        assert_eq!(b.used_percent, 10.0);
        assert_eq!(b.currency, "USD");
        let note = b.note.expect("note present");
        assert!(note.contains("已花"));
    }

    #[test]
    fn parse_costs_without_budget_still_reports_spend() {
        let value: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let (spent, balance) = parse_costs(&value, None).unwrap();

        assert!(balance.is_none());
        assert_eq!(spent, 2.0);
    }

    #[test]
    fn empty_api_key_is_rejected() {
        assert!(needs_key("").is_err());
        assert!(needs_key("   ").is_err());
        assert!(needs_key("sk-test").is_ok());
    }
}
