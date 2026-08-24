use chrono::Utc;

use crate::provider::{
    empty_periods, http_get_json, money, no_key_error, parse_f64, AccountConfig, BalanceState,
    ProviderKind, ProviderSnapshot,
};

const USER_INFO_URL: &str = "https://api.siliconflow.cn/v1/user/info";
pub const OK_CODE: i64 = 20000;

pub fn fetch(acct: &AccountConfig) -> std::result::Result<ProviderSnapshot, String> {
    if acct.api_key.trim().is_empty() {
        return Err(no_key_error("siliconflow"));
    }
    let json = http_get_json(USER_INFO_URL, &acct.api_key)?;
    let balance = parse_balance(&json)?;
    Ok(ProviderSnapshot {
        id: String::new(),
        vendor_id: "siliconflow".into(),
        label: String::new(),
        color: "#888888".into(),
        kind: ProviderKind::Balance,
        status: "ok".into(),
        plan_label: None,
        data_source: Some("SiliconFlow user info".into()),
        data_updated_at: Some(Utc::now()),
        windows: None,
        balance: Some(balance),
        periods: empty_periods(),
        error: None,
    })
}

fn parse_balance(value: &serde_json::Value) -> std::result::Result<BalanceState, String> {
    let code = value.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
    if code != OK_CODE {
        let msg = value
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("unknown");
        return Err(if code == -1 {
            msg.to_string()
        } else {
            format!("{msg} (code {code})")
        });
    }
    let data = value.get("data").ok_or("缺少 data 字段")?;
    let remaining = data
        .get("balance")
        .and_then(|b| b.as_str())
        .and_then(parse_f64)
        .ok_or("balance 无效")?;
    let total = data
        .get("totalBalance")
        .and_then(|b| b.as_str())
        .and_then(parse_f64)
        .ok_or("totalBalance 无效")?;
    let used_percent = if total > 0.0 {
        (((total - remaining) / total) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let note = data
        .get("chargeBalance")
        .and_then(|b| b.as_str())
        .and_then(parse_f64)
        .map(|charge| format!("充值{}", money("CNY", charge)));
    Ok(BalanceState {
        remaining,
        total,
        used_percent,
        currency: "CNY".into(),
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> serde_json::Value {
        json!({
            "code": 20000,
            "message": "OK",
            "status": true,
            "data": {
                "id": "u1",
                "balance": "0.88",
                "chargeBalance": "88.00",
                "totalBalance": "88.88"
            }
        })
    }

    #[test]
    fn parse_balance_happy() {
        let b = parse_balance(&sample()).expect("should parse");
        assert!((b.remaining - 0.88).abs() < 1e-9, "remaining {}", b.remaining);
        assert!((b.total - 88.88).abs() < 1e-9, "total {}", b.total);
        let expect = 88.0 / 88.88 * 100.0;
        assert!(
            (b.used_percent - expect).abs() < 0.5,
            "used_percent {} vs {expect}",
            b.used_percent
        );
        assert!(b.used_percent > 0.0, "used_percent positive");
        assert_eq!(b.currency, "CNY");
        let note = b.note.expect("note present");
        assert!(note.contains("充值"), "note {note}");
    }

    #[test]
    fn fetch_empty_key_errors() {
        let acct = AccountConfig {
            id: "a".into(),
            vendor_id: "siliconflow".into(),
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
        let err = fetch(&acct).expect_err("empty key should error");
        assert!(err.contains("未配置 API Key"), "err {err}");
    }

    #[test]
    fn parse_balance_wrong_code_errors() {
        let mut v = sample();
        v["code"] = json!(401);
        let err = parse_balance(&v).expect_err("wrong code should error");
        assert!(err.contains("401"), "err {err}");
    }
}
