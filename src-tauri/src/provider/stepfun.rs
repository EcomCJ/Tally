use crate::provider::{
    AccountConfig, BalanceState, ProviderSnapshot, empty_periods, http_get_json, money,
    no_key_error, parse_f64,
};
use chrono::Utc;

const ACCOUNTS_URL: &str = "https://api.stepfun.com/v1/accounts";
const CURRENCY: &str = "CNY";

fn needs_key(api_key: &str) -> std::result::Result<(), String> {
    if api_key.trim().is_empty() {
        return Err(no_key_error("stepfun"));
    }
    Ok(())
}

// The StepFun response schema is unconfirmed, so accept numbers or numeric
// strings and try multiple field names (snake_case and camelCase).
fn num(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => parse_f64(s),
        _ => None,
    }
}

fn get_cash(c: &serde_json::Value) -> Option<f64> {
    c.get("cash_balance")
        .and_then(num)
        .or_else(|| c.get("cashBalance").and_then(num))
}

fn get_voucher(c: &serde_json::Value) -> Option<f64> {
    c.get("voucher_balance")
        .and_then(num)
        .or_else(|| c.get("voucherBalance").and_then(num))
}

// Available balance, in priority: available_balance, availableBalance, then
// the cash+voucher sum.
fn find_remaining(c: &serde_json::Value) -> Option<f64> {
    c.get("available_balance")
        .and_then(num)
        .or_else(|| c.get("availableBalance").and_then(num))
        .or_else(|| {
            let cash = get_cash(c)?;
            let voucher = get_voucher(c)?;
            Some(cash + voucher)
        })
}

// Total: prefer the cash+voucher recharge baseline, else total_balance /
// charge_balance, else fall back to `fallback` so used_percent is 0.
fn find_total(c: &serde_json::Value, fallback: f64) -> f64 {
    get_cash(c)
        .zip(get_voucher(c))
        .map(|(cash, voucher)| cash + voucher)
        .or_else(|| {
            c.get("total_balance")
                .and_then(num)
                .or_else(|| c.get("charge_balance").and_then(num))
                .or_else(|| c.get("totalBalance").and_then(num))
                .or_else(|| c.get("chargeBalance").and_then(num))
        })
        .unwrap_or(fallback)
}

fn parse_account(value: &serde_json::Value) -> std::result::Result<BalanceState, String> {
    let data = value.get("data");
    let containers: Vec<&serde_json::Value> = match data {
        Some(d) if d.is_object() => vec![d, value],
        _ => vec![value],
    };

    let mut chosen: Option<(&serde_json::Value, f64)> = None;
    for c in containers {
        if let Some(rem) = find_remaining(c) {
            chosen = Some((c, rem));
            break;
        }
    }

    let (container, remaining) =
        chosen.ok_or_else(|| "接口未返回余额".to_string())?;

    let total = find_total(container, remaining);
    let cash = get_cash(container);
    let voucher = get_voucher(container);

    let used_percent = if total > 0.0 {
        ((total - remaining) / total * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let note = match (cash, voucher) {
        (Some(c), Some(v)) => Some(format!(
            "现金 {} · 代金券 {}",
            money(CURRENCY, c),
            money(CURRENCY, v)
        )),
        _ => None,
    };

    Ok(BalanceState {
        remaining,
        total,
        used_percent,
        currency: CURRENCY.to_string(),
        note,
    })
}

pub fn fetch(acct: &AccountConfig) -> std::result::Result<ProviderSnapshot, String> {
    needs_key(&acct.api_key)?;

    let json = http_get_json(ACCOUNTS_URL, &acct.api_key)?;
    let balance = parse_account(&json)?;

    Ok(ProviderSnapshot {
        id: String::new(),
        vendor_id: "stepfun".into(),
        label: acct.label.clone(),
        color: "#888888".into(),
        kind: crate::provider::ProviderKind::Balance,
        status: "ok".into(),
        windows: None,
        balance: Some(balance),
        periods: empty_periods(),
        data_source: Some("StepFun accounts API".into()),
        data_updated_at: Some(Utc::now()),
        plan_label: None,
        error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_account_numeric_fields() {
        let value: serde_json::Value = serde_json::from_str(
            r#"{"code":0,"data":{"available_balance":150.00,"cash_balance":200.00,"voucher_balance":50.00}}"#,
        )
        .unwrap();

        let b = parse_account(&value).unwrap();
        assert_eq!(b.remaining, 150.00);
        assert_eq!(b.total, 250.00);
        assert!((b.used_percent - 40.0).abs() < 0.5);
        assert_eq!(b.currency, "CNY");
    }

    #[test]
    fn parse_account_wrapped_string_fields() {
        let value: serde_json::Value = serde_json::from_str(
            r#"{"code":0,"data":{"availableBalance":"3.20","cashBalance":"1.20","voucherBalance":"2.00"}}"#,
        )
        .unwrap();

        let b = parse_account(&value).unwrap();
        assert_eq!(b.remaining, 3.20);
        assert!((b.total - 3.20).abs() < 1e-9);
        assert!((b.used_percent - 0.0).abs() < 0.5);
        assert_eq!(b.currency, "CNY");
    }

    #[test]
    fn parse_account_unknown_shape_errors() {
        let value: serde_json::Value =
            serde_json::from_str(r#"{"code":0,"data":{"foo":1}}"#).unwrap();
        assert!(parse_account(&value).is_err());
    }

    #[test]
    fn empty_api_key_is_rejected() {
        assert!(needs_key("").is_err());
        assert!(needs_key("   ").is_err());
        assert!(needs_key("sk-test").is_ok());
    }
}
