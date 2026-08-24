use anyhow::Result;
use chrono::{DateTime, Datelike, Utc};
use serde::Serialize;

use crate::account::AccountIdentity;
use crate::{claude, codex, plans};

#[derive(Debug, Serialize)]
pub struct UsageSnapshot {
    pub claude: Option<BrandSnapshot>,
    pub codex: Option<BrandSnapshot>,
    pub claude_available: bool,
    pub codex_available: bool,
    /// Pay-as-you-go balance / subscription-window providers (opencode Go,
    /// DeepSeek, Kimi, SiliconFlow, StepFun, OpenAI, ...). Empty when none
    /// configured. Rendered as additional cards alongside Claude/Codex.
    pub providers: Vec<crate::provider::ProviderSnapshot>,
    /// Normalized subscription-window groups (Claude, Codex, opencode Go).
    /// Each is a single "group" of 5h / weekly / monthly remaining + resets.
    pub subscriptions: Vec<SubscriptionView>,
    /// Balance-only entries (DeepSeek, Kimi, SiliconFlow, StepFun, OpenAI).
    /// Each shows remaining money (or spend for OpenAI).
    pub balances: Vec<BalanceView>,
    /// Combined today + month-to-date spend in USD (CNY converted at fixed rate).
    pub summary: SummaryView,
    pub roi: RoiBlock,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Clone)]
pub struct SubscriptionView {
    pub name: String,
    pub color: String,
    pub tier: String,
    pub five_hour: WindowState,
    pub weekly: WindowState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monthly: Option<WindowState>,
    pub today_usd: f64,
    pub mtd_usd: f64,
}

#[derive(Debug, Serialize, Clone)]
pub struct BalanceView {
    pub name: String,
    pub color: String,
    pub remaining: f64,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub today_usd: f64,
    pub mtd_usd: f64,
}

#[derive(Debug, Serialize, Clone, Default)]
pub struct SummaryView {
    pub today_usd: f64,
    pub mtd_usd: f64,
}

#[derive(Debug, Serialize)]
pub struct BrandSnapshot {
    pub name: String,
    pub tier: String,
    pub account: Option<AccountIdentity>,
    pub color: String,
    pub data_source: Option<String>,
    pub data_updated_at: Option<DateTime<Utc>>,
    pub five_hour: WindowState,
    pub weekly: WindowState,
    pub periods: std::collections::HashMap<String, PeriodView>,
    pub last_event_at: Option<DateTime<Utc>>,
    /// Additional weekly quotas (Fable / Opus / Sonnet / Cowork / Claude Design).
    /// Only populated for Claude. Empty array for Codex.
    pub sub_quotas: Vec<SubQuotaView>,
    /// Anthropic extra-usage $ tracker. Null when not enabled.
    pub extra_usage: Option<ExtraUsageView>,
}

#[derive(Debug, Serialize)]
pub struct SubQuotaView {
    pub label: String,
    pub used_percent: f64,
    pub resets_at: Option<DateTime<Utc>>,
    /// 7-day $ cost attributed to this sub-quota (when computable from JSONL).
    /// 0.0 if no per-entrypoint match exists.
    pub cost_7d: f64,
}

#[derive(Debug, Serialize)]
pub struct ExtraUsageView {
    pub enabled: bool,
    pub used: f64,
    pub limit: f64,
    pub used_percent: f64,
    pub currency: String,
}

#[derive(Debug, Serialize, Default, Clone)]
pub struct PeriodView {
    pub tokens: TokenBreakdown,
    pub requests: u64,
    pub api_equiv: f64,
}

#[derive(Debug, Serialize, Clone)]
pub struct WindowState {
    pub used_percent: f64,
    pub resets_at: Option<DateTime<Utc>>,
    pub resets_label: String,
}

#[derive(Debug, Serialize, Default, Clone)]
pub struct TokenBreakdown {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub cached_input: u64,
    pub reasoning: u64,
}

#[derive(Debug, Serialize)]
pub struct RoiBlock {
    /// Per-period combined api equivalent (Claude + Codex). Keys:
    /// "today", "1d", "7d", "14d", "30d", "mtd"
    pub period_api_equiv: std::collections::HashMap<String, f64>,
    pub today_api_equiv: f64, // legacy alias for today
    pub mtd_api_equiv: f64,   // always MTD (the right side cell)
    pub subscriptions: f64,
    pub claude_monthly: f64,
    pub codex_monthly: f64,
    pub leverage: f64,
    pub saved_mtd: f64,
    pub mtd_days_elapsed: u32,
}

pub fn build(refresh_ms: u64) -> Result<UsageSnapshot> {
    let claude_available = claude::is_available();
    let codex_available = codex::is_available();

    let claude_stats = if claude_available {
        claude::collect(refresh_ms)?
    } else {
        claude::ClaudeStats::default()
    };
    let codex_stats = if codex_available {
        codex::collect(refresh_ms)?
    } else {
        codex::CodexStats::default()
    };

    // Auto-detect plans from API. Fall back to sensible defaults if calls fail.
    let claude_plan = if claude_available {
        claude::fetch_plan_tier()
            .map(|tier| plans::claude_plan(&tier))
            .unwrap_or_else(|_| plans::claude_plan("default_claude_max_5x"))
    } else {
        plans::PlanInfo {
            label: String::new(),
            monthly_cost: 0.0,
        }
    };
    let codex_plan = if codex_available {
        plans::codex_plan(if codex_stats.plan_label_raw.is_empty() {
            "prolite"
        } else {
            &codex_stats.plan_label_raw
        })
    } else {
        plans::PlanInfo {
            label: String::new(),
            monthly_cost: 0.0,
        }
    };

    // Per-model accurate costs — accumulated during JSONL walk using each
    // message/session's actual model rate, not a blended fallback.
    let now = Utc::now();
    let history_periods = crate::history::load_daily_periods(now).unwrap_or_else(|e| {
        eprintln!("[tally] daily history rollup failed: {e}");
        std::collections::HashMap::new()
    });
    let claude_history = history_periods.get("claude");
    let codex_history = history_periods.get("codex");

    let period_cost = |key: &str| -> f64 {
        let c = claude_history
            .and_then(|h| h.get(key))
            .map(|u| u.api_equiv)
            .unwrap_or_else(|| claude_stats_period_cost(&claude_stats, key));
        let x = codex_history
            .and_then(|h| h.get(key))
            .map(|u| u.api_equiv)
            .unwrap_or_else(|| codex_stats_period_cost(&codex_stats, key));
        c + x
    };
    let today_api_equiv = period_cost("today");
    let mtd_api_equiv = period_cost("mtd");
    // Subscriptions sourced from auto-detected plans, not hardcoded.
    let subscriptions = claude_plan.monthly_cost + codex_plan.monthly_cost;
    let leverage = if subscriptions > 0.0 {
        mtd_api_equiv / subscriptions
    } else {
        0.0
    };
    let saved_mtd = (mtd_api_equiv - subscriptions).max(0.0);

    // Build per-period views for both brands.
    let claude_periods = {
        let mut m = std::collections::HashMap::new();
        for (key, p) in [
            ("today", &claude_stats.today),
            ("1d", &claude_stats.d1),
            ("7d", &claude_stats.d7),
            ("14d", &claude_stats.d14),
            ("30d", &claude_stats.d30),
            ("mtd", &claude_stats.mtd),
        ] {
            let view = claude_history
                .and_then(|h| h.get(key))
                .map(claude_period_view_from_history)
                .unwrap_or_else(|| claude_period_view_from_stats(p));
            m.insert(key.to_string(), view);
        }
        m
    };
    let codex_periods = {
        let mut m = std::collections::HashMap::new();
        for (key, p) in [
            ("today", &codex_stats.today),
            ("1d", &codex_stats.d1),
            ("7d", &codex_stats.d7),
            ("14d", &codex_stats.d14),
            ("30d", &codex_stats.d30),
            ("mtd", &codex_stats.mtd),
        ] {
            let view = codex_history
                .and_then(|h| h.get(key))
                .map(codex_period_view_from_history)
                .unwrap_or_else(|| codex_period_view_from_stats(p));
            m.insert(key.to_string(), view);
        }
        m
    };

    let claude_snap = if claude_available {
        Some(BrandSnapshot {
            name: "Claude Code".to_string(),
            tier: claude_plan.label.clone(),
            account: claude_stats.account.clone(),
            color: "#D97757".to_string(),
            data_source: claude_stats.limit_source.map(|s| s.label().to_string()),
            data_updated_at: claude_stats.limit_fetched_at,
            five_hour: build_window(
                claude_stats.five_hour_percent,
                claude_stats.next_5h_reset,
                short_time,
            ),
            weekly: build_window(
                claude_stats.weekly_percent,
                claude_stats.next_weekly_reset,
                short_date_time,
            ),
            periods: claude_periods,
            last_event_at: claude_stats.last_event_at,
            sub_quotas: {
                let mut views: Vec<SubQuotaView> = claude_stats
                    .sub_quotas
                    .iter()
                    .map(|q| {
                        let label_lc = q.label.to_lowercase();
                        let cost = if label_lc.contains("cowork") {
                            claude_stats.cowork_cost_7d
                        } else {
                            claude_stats
                                .cost_by_entrypoint_7d
                                .iter()
                                .filter(|(ep, _)| ep.to_lowercase().contains(&label_lc))
                                .map(|(_, c)| *c)
                                .sum::<f64>()
                        };
                        SubQuotaView {
                            label: q.label.clone(),
                            used_percent: q.utilization,
                            resets_at: q.resets_at,
                            cost_7d: cost,
                        }
                    })
                    .collect();
                // Synthesize a Cowork row if we have local Cowork session $ but the
                // API returned null for seven_day_cowork (older usage outside the 7d
                // window, or API didn't include it). Use 0% utilization in that case.
                let has_cowork_row = views.iter().any(|v| v.label.eq_ignore_ascii_case("cowork"));
                if !has_cowork_row && claude_stats.cowork_cost_7d > 0.0 {
                    views.push(SubQuotaView {
                        label: "Cowork".to_string(),
                        used_percent: 0.0,
                        resets_at: None,
                        cost_7d: claude_stats.cowork_cost_7d,
                    });
                }
                views
            },
            extra_usage: claude_stats.extra_usage.as_ref().map(|e| ExtraUsageView {
                enabled: e.enabled,
                used: e.used,
                limit: e.limit,
                used_percent: e.utilization,
                currency: e.currency.clone(),
            }),
        })
    } else {
        None
    };

    let codex_snap = if codex_available {
        Some(BrandSnapshot {
            name: "Codex".to_string(),
            tier: codex_plan.label.clone(),
            account: codex_stats.account.clone(),
            color: "#10A37F".to_string(),
            data_source: None,
            data_updated_at: None,
            five_hour: build_window(
                codex_stats.rate_limits.primary_used_percent,
                codex_stats.rate_limits.primary_resets_at,
                short_time,
            ),
            weekly: build_window(
                codex_stats.rate_limits.secondary_used_percent,
                codex_stats.rate_limits.secondary_resets_at,
                short_date_time,
            ),
            periods: codex_periods,
            last_event_at: codex_stats.last_event_at,
            sub_quotas: Vec::new(),
            extra_usage: None,
        })
    } else {
        None
    };

    // Combined api equivalents per period (Claude + Codex)
    let combined_period = |key: &str| -> f64 {
        let c = claude_history
            .and_then(|h| h.get(key))
            .map(|u| u.api_equiv)
            .unwrap_or_else(|| claude_stats_period_cost(&claude_stats, key));
        let x = codex_history
            .and_then(|h| h.get(key))
            .map(|u| u.api_equiv)
            .unwrap_or_else(|| codex_stats_period_cost(&codex_stats, key));
        c + x
    };
    let mut period_api_equiv = std::collections::HashMap::new();
    for k in ["today", "1d", "7d", "14d", "30d", "mtd"] {
        period_api_equiv.insert(k.to_string(), combined_period(k));
    }

    let roi = RoiBlock {
        period_api_equiv,
        today_api_equiv,
        mtd_api_equiv,
        subscriptions,
        claude_monthly: claude_plan.monthly_cost,
        codex_monthly: codex_plan.monthly_cost,
        leverage,
        saved_mtd,
        mtd_days_elapsed: now.day(),
    };

    let providers = crate::provider::collect(refresh_ms);
    let (subscriptions, balances) = build_views(&claude_snap, &codex_snap, &providers);
    let summary = SummaryView {
        today_usd: subscriptions.iter().map(|s| s.today_usd).sum::<f64>()
            + balances.iter().map(|b| b.today_usd).sum::<f64>(),
        mtd_usd: subscriptions.iter().map(|s| s.mtd_usd).sum::<f64>()
            + balances.iter().map(|b| b.mtd_usd).sum::<f64>(),
    };

    Ok(UsageSnapshot {
        claude: claude_snap,
        codex: codex_snap,
        claude_available,
        codex_available,
        providers,
        subscriptions,
        balances,
        summary,
        roi,
        updated_at: now,
    })
}

/// Convert a currency amount to USD at a fixed rate. CNY/RMB -> /rate, else identity.
const USD_CNY_RATE: f64 = 7.2;
fn to_usd(value: f64, currency: &str) -> f64 {
    if matches!(currency, "CNY" | "RMB" | "cny") {
        value / USD_CNY_RATE
    } else {
        value
    }
}

fn period_usd(p: &crate::provider::ProviderSnapshot, key: &str) -> f64 {
    p.periods
        .get(key)
        .map(|v| v.api_equiv)
        .unwrap_or(0.0)
}

fn brand_period_usd(s: &BrandSnapshot, key: &str) -> f64 {
    s.periods
        .get(key)
        .map(|v| v.api_equiv)
        .unwrap_or(0.0)
}

fn build_views(
    claude: &Option<BrandSnapshot>,
    codex: &Option<BrandSnapshot>,
    providers: &[crate::provider::ProviderSnapshot],
) -> (Vec<SubscriptionView>, Vec<BalanceView>) {
    let mut subs = Vec::new();
    let mut bals = Vec::new();

    if let Some(c) = claude {
        subs.push(SubscriptionView {
            name: "Claude Code".to_string(),
            color: "#D97757".to_string(),
            tier: c.tier.clone(),
            five_hour: c.five_hour.clone(),
            weekly: c.weekly.clone(),
            monthly: None,
            today_usd: brand_period_usd(c, "today"),
            mtd_usd: brand_period_usd(c, "mtd"),
        });
    }
    if let Some(x) = codex {
        subs.push(SubscriptionView {
            name: "Codex".to_string(),
            color: "#10A37F".to_string(),
            tier: x.tier.clone(),
            five_hour: x.five_hour.clone(),
            weekly: x.weekly.clone(),
            monthly: None,
            today_usd: brand_period_usd(x, "today"),
            mtd_usd: brand_period_usd(x, "mtd"),
        });
    }

    for p in providers {
        match p.kind {
            crate::provider::ProviderKind::Subscription => {
                if let Some(w) = &p.windows {
                    subs.push(SubscriptionView {
                        name: p.label.clone(),
                        color: p.color.clone(),
                        tier: p.plan_label.clone().unwrap_or_default(),
                        five_hour: w.rolling.clone(),
                        weekly: w.weekly.clone(),
                        monthly: Some(w.monthly.clone()),
                        today_usd: period_usd(p, "today"),
                        mtd_usd: period_usd(p, "mtd"),
                    });
                }
            }
            crate::provider::ProviderKind::Balance => {
                let (remaining, currency, note) = match &p.balance {
                    Some(b) => (b.remaining, b.currency.clone(), b.note.clone()),
                    None => (0.0, "USD".to_string(), None),
                };
                bals.push(BalanceView {
                    name: p.label.clone(),
                    color: p.color.clone(),
                    remaining,
                    currency: currency.clone(),
                    note,
                    today_usd: to_usd(period_usd(p, "today"), &currency),
                    mtd_usd: to_usd(period_usd(p, "mtd"), &currency),
                });
            }
        }
    }

    (subs, bals)
}

fn claude_stats_period_cost(s: &claude::ClaudeStats, key: &str) -> f64 {
    match key {
        "today" => s.today.cost,
        "1d" => s.d1.cost,
        "7d" => s.d7.cost,
        "14d" => s.d14.cost,
        "30d" => s.d30.cost,
        "mtd" => s.mtd.cost,
        _ => 0.0,
    }
}

fn claude_period_view_from_stats(p: &claude::PeriodStats) -> PeriodView {
    PeriodView {
        tokens: TokenBreakdown {
            input: p.tokens.input,
            output: p.tokens.output,
            cache_read: p.tokens.cache_read,
            cache_write: p.tokens.cache_write,
            ..Default::default()
        },
        requests: p.requests,
        api_equiv: p.cost,
    }
}

fn codex_period_view_from_stats(p: &codex::CodexPeriodStats) -> PeriodView {
    PeriodView {
        tokens: TokenBreakdown {
            input: p.tokens.input,
            cached_input: p.tokens.cached_input,
            output: p.tokens.output,
            reasoning: p.tokens.reasoning,
            ..Default::default()
        },
        requests: p.requests,
        api_equiv: p.cost,
    }
}

fn claude_period_view_from_history(p: &crate::history::DailyUsage) -> PeriodView {
    PeriodView {
        tokens: TokenBreakdown {
            input: p.tokens.input,
            output: p.tokens.output,
            cache_read: p.tokens.cache_read,
            cache_write: p.tokens.cache_write,
            ..Default::default()
        },
        requests: p.requests,
        api_equiv: p.api_equiv,
    }
}

fn codex_period_view_from_history(p: &crate::history::DailyUsage) -> PeriodView {
    PeriodView {
        tokens: TokenBreakdown {
            input: p.tokens.input,
            cached_input: p.tokens.cached_input,
            output: p.tokens.output,
            reasoning: p.tokens.reasoning,
            ..Default::default()
        },
        requests: p.requests,
        api_equiv: p.api_equiv,
    }
}

fn codex_stats_period_cost(s: &codex::CodexStats, key: &str) -> f64 {
    match key {
        "today" => s.today.cost,
        "1d" => s.d1.cost,
        "7d" => s.d7.cost,
        "14d" => s.d14.cost,
        "30d" => s.d30.cost,
        "mtd" => s.mtd.cost,
        _ => 0.0,
    }
}

fn short_time(dt: DateTime<Utc>) -> String {
    let local: DateTime<chrono::Local> = dt.into();
    local.format("%-I:%M %p").to_string()
}

fn short_date_time(dt: DateTime<Utc>) -> String {
    let local: DateTime<chrono::Local> = dt.into();
    local.format("%a %-I:%M %p").to_string()
}

/// Build a WindowState, normalizing past resets_at windows.
///
/// Claude/Codex rate-limit APIs return a `resets_at` that points at the END
/// of the *current* active window. Once that timestamp passes with no new
/// activity, the server keeps returning the same (now-stale) timestamp until
/// the user sends a new message that starts a fresh window. A stale timestamp
/// means the old window is over, so the active window should read as reset even
/// if cached/provider data still carries the previous utilization.
fn build_window(
    raw_percent: f64,
    resets_at: Option<DateTime<Utc>>,
    fmt: fn(DateTime<Utc>) -> String,
) -> WindowState {
    let now = Utc::now();
    let used_percent = raw_percent.clamp(0.0, 100.0);
    match resets_at {
        Some(t) if t > now => WindowState {
            used_percent,
            resets_at: Some(t),
            resets_label: fmt(t),
        },
        Some(_) => WindowState {
            used_percent: 0.0,
            resets_at: None,
            resets_label: "ready".to_string(),
        },
        _ => WindowState {
            used_percent,
            resets_at: None,
            resets_label: if used_percent > 0.0 {
                "pending".to_string()
            } else {
                "ready".to_string()
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn stale_reset_label_does_not_repeat_reset_prefix() {
        let state = build_window(26.0, Some(Utc::now() - Duration::minutes(5)), short_time);

        assert_eq!(state.used_percent, 0.0);
        assert!(state.resets_at.is_none());
        assert_eq!(state.resets_label, "ready");
    }

    #[test]
    fn missing_reset_keeps_percent_pending() {
        let state = build_window(26.0, None, short_time);

        assert_eq!(state.used_percent, 26.0);
        assert_eq!(state.resets_label, "pending");
    }

    #[test]
    fn empty_window_without_reset_is_ready() {
        let state = build_window(0.0, None, short_time);

        assert_eq!(state.used_percent, 0.0);
        assert_eq!(state.resets_label, "ready");
    }

    #[test]
    fn cny_is_converted_to_usd_at_fixed_rate() {
        // 1 CNY = 1/7.2 USD
        assert!((to_usd(7.2, "CNY") - 1.0).abs() < 1e-9);
        assert!((to_usd(1.0, "CNY") - 1.0 / 7.2).abs() < 1e-9);
        // USD stays identity
        assert_eq!(to_usd(5.0, "USD"), 5.0);
    }

    #[test]
    fn build_views_splits_subscription_and_balance_and_sums_usd() {
        use crate::provider::{empty_periods, ProviderKind, ProviderSnapshot, ProviderWindows};
        use std::collections::HashMap;

        let mk_window = |pct: f64| WindowState {
            used_percent: pct,
            resets_at: None,
            resets_label: "ready".to_string(),
        };

        // A synthetic balance provider (DeepSeek-like, CNY spend) and a
        // subscription provider (opencode Go-like with monthly window).
        let mut bal_periods = HashMap::new();
        bal_periods.insert("today".to_string(), PeriodView { api_equiv: 7.2, ..Default::default() });
        bal_periods.insert("mtd".to_string(), PeriodView { api_equiv: 72.0, ..Default::default() });
        let balance_provider = ProviderSnapshot {
            id: "d:1".into(), vendor_id: "deepseek".into(), label: "DeepSeek".into(),
            color: "#5ad0ff".into(), kind: ProviderKind::Balance, status: "ok".into(),
            plan_label: None, data_source: Some("official".into()), data_updated_at: None,
            windows: None,
            balance: Some(crate::provider::BalanceState {
                remaining: 50.0, total: 130.0, used_percent: 0.0, currency: "CNY".into(), note: None,
            }),
            periods: bal_periods, error: None,
        };
        let sub = ProviderSnapshot {
            id: "go:1".into(), vendor_id: "opencode_go".into(), label: "opencode Go".into(),
            color: "#7aa2ff".into(), kind: ProviderKind::Subscription, status: "ok".into(),
            plan_label: Some("GO · $10".into()), data_source: Some("usage".into()), data_updated_at: None,
            windows: Some(ProviderWindows {
                rolling: mk_window(30.0), weekly: mk_window(50.0), monthly: mk_window(20.0),
            }),
            balance: None, periods: empty_periods(), error: None,
        };

        let (subs, bals) = build_views(&None, &None, &[balance_provider, sub]);

        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].name, "opencode Go");
        assert_eq!(subs[0].monthly.as_ref().map(|w| w.used_percent), Some(20.0));

        assert_eq!(bals.len(), 1);
        assert_eq!(bals[0].name, "DeepSeek");
        assert_eq!(bals[0].currency, "CNY");
        // 7.2 CNY spent today -> 1.0 USD; 72 CNY MTD -> 10.0 USD.
        assert!((bals[0].today_usd - 1.0).abs() < 1e-9);
        assert!((bals[0].mtd_usd - 10.0).abs() < 1e-9);

        let today = subs.iter().map(|s| s.today_usd).sum::<f64>() + bals.iter().map(|b| b.today_usd).sum::<f64>();
        let mtd = subs.iter().map(|s| s.mtd_usd).sum::<f64>() + bals.iter().map(|b| b.mtd_usd).sum::<f64>();
        assert!((today - 1.0).abs() < 1e-9);
        assert!((mtd - 10.0).abs() < 1e-9);
    }
}
