// Tally strip: single-line thin widget. Renders subscriptions / balances /
// summary from the backend snapshot. Localized via window.I18N (en + zh-CN).
const invoke = window.__TAURI__?.core?.invoke ||
  (() => Promise.reject(new Error("Tauri invoke unavailable")));

const SETTINGS_KEY = "usage-widget:settings:v2";
const DEFAULT_SETTINGS = {
  refreshMs: 120_000,
  theme: "dark",
  locale: "zh-CN",
  autoCheckUpdates: false,
};
const ALLOWED_REFRESH_MS = new Set([60_000, 120_000, 300_000, 600_000]);

const I18N = window.I18N || { t: (k) => k, set: () => {}, code: "zh-CN" };
function T(key, vars) { return I18N.t(key, vars); }
function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}
const el = (id) => document.getElementById(id);

function fmtMoney(n, digits = 2) {
  if (n == null) return "—";
  return "$" + Number(n).toLocaleString("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits });
}
function fmtCurrency(n, cur, digits = 2) {
  if (n == null) return "—";
  const sym = (cur === "CNY" || cur === "RMB") ? "¥" : (cur === "USD" || cur === "usd") ? "$" : `${cur} `;
  return sym + Number(n).toLocaleString("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits });
}
function fmtTokens(n) {
  if (n == null) return "—";
  if (n >= 1_000_000_000) return (n / 1_000_000_000).toFixed(2).replace(/\.?0+$/, "") + "B";
  if (n >= 1_000_000) return (n / 1_000_000).toFixed(2).replace(/\.?0+$/, "") + "M";
  if (n >= 1_000) return (n / 1_000).toFixed(1).replace(/\.0$/, "") + "K";
  return String(n);
}
function fmtPct(p) { return p == null ? "—" : Math.round(p) + "%"; }

function normalizeSettings(s) {
  const next = { ...DEFAULT_SETTINGS, ...s };
  next.refreshMs = ALLOWED_REFRESH_MS.has(Number(next.refreshMs)) ? Number(next.refreshMs) : DEFAULT_SETTINGS.refreshMs;
  if (!["dark", "light", "auto"].includes(next.theme)) next.theme = DEFAULT_SETTINGS.theme;
  return next;
}
function loadSettings() {
  try { return normalizeSettings(JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}")); }
  catch { return normalizeSettings({}); }
}
function saveSettings() { try { localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings)); } catch {} }

let settings = loadSettings();
let refreshTimer = null;
let refreshInFlight = false;
let refreshQueued = false;
let lastSnapshot = null;
let providerVendors = [];

// ── strip segments ──
function subSegment(s) {
  const rem = (w) => (w ? Math.max(0, Math.round(100 - (w.used_percent || 0))) : null);
  const reset = (w) => (w && w.resets_label ? T("cap.resets") + " " + (w.resets_label === "ready" ? T("state.ready") : w.resets_label) : "");
  const win = (label, w) => {
    if (!w) return "";
    const r = rem(w);
    return `<span class="seg-win"><span class="wlabel">${esc(label)}</span><span class="wval">${r == null ? "—" : "剩" + r + "%"}</span>${reset(w) ? `<span class="wreset">${esc(reset(w))}</span>` : ""}</span>`;
  };
  const monthly = s.monthly ? win(T("provider.monthly"), s.monthly) : `<span class="seg-win muted">月 —</span>`;
  return `<span class="seg sub" style="--c:${esc(s.color)}">
    <span class="dot"></span><span class="nm">${esc(s.name)}</span>
    <span class="wins">${win(T("provider.rolling"), s.five_hour)}${win(T("provider.weekly"), s.weekly)}${monthly}</span>
  </span>`;
}

function balSegment(b) {
  const amt = (b.remaining > 0) ? "剩" + fmtCurrency(b.remaining, b.currency) : (b.note || "");
  return `<span class="seg bal" style="--c:${esc(b.color)}">
    <span class="dot"></span><span class="nm">${esc(b.name)}</span><span class="amt">${esc(amt || "—")}</span>
  </span>`;
}

function render(snap) {
  if (!snap) return;
  lastSnapshot = snap;
  const subs = snap.subscriptions || [];
  const bals = snap.balances || [];
  const sum = snap.summary || {};
  const track = el("stripTrack");
  if (track) {
    track.innerHTML =
      subs.map(subSegment).join("") +
      bals.map(balSegment).join("") ||
      `<span class="seg muted">${esc(T("provider.noAccounts"))}</span>`;
  }
  const s = el("stripSummary");
  if (s) s.textContent = `${T("period.today")} ${fmtMoney(sum.today_usd, 0)} · ${T("period.mtd")} ${fmtMoney(sum.mtd_usd, 0)}`;
  fit();
}

async function refresh() {
  if (refreshInFlight) { refreshQueued = true; return; }
  refreshInFlight = true;
  try {
    const snap = await invoke("get_snapshot", { refreshMs: settings.refreshMs });
    render(snap);
  } catch (err) {
    console.error("[tally-strip] snapshot error:", err);
    const s = el("stripSummary");
    if (s) s.textContent = T("error");
  } finally {
    refreshInFlight = false;
    if (refreshQueued) { refreshQueued = false; setTimeout(refresh, 250); }
  }
}

// ── window fit / positioning ──
function fit() {
  const st = el("settings");
  const settingsOpen = st && st.style.display !== "none";
  if (settingsOpen) {
    void invoke("set_window_size", { width: Math.max(340, st.scrollWidth + 28), height: Math.max(140, st.scrollHeight + 28) }).catch(() => {});
    void invoke("dock_shell_bottom_right", {}).catch(() => {});
    return;
  }
  const track = el("stripTrack");
  const summary = el("stripSummary");
  const btns = document.querySelector(".strip-btns");
  const w = (track?.scrollWidth || 200) + (summary?.offsetWidth || 0) + (btns?.offsetWidth || 40) + 16;
  void invoke("set_window_size", { width: Math.max(220, w), height: 46 }).catch(() => {});
  void invoke("dock_shell_bottom_right", {}).catch(() => {});
}

// ── provider settings ──
async function renderProviderSettings() {
  const list = el("providerList");
  if (!list) return;
  let cfg = { accounts: [] };
  try { providerVendors = await invoke("get_provider_vendors"); } catch (err) { console.error("[tally-strip] vendors error:", err); }
  try { cfg = await invoke("get_provider_config"); } catch (err) { console.error("[tally-strip] providers error:", err); }
  const rows = (cfg.accounts || []).map((a) => {
    const v = providerVendors.find((x) => x.id === a.vendor_id) || { name: a.vendor_id, color: "#888888" };
    const hasKey = !!(a.api_key && a.api_key.length > 0);
    return `<div class="provider-acct">
      <span class="swatch" style="background:${esc(v.color)}; box-shadow:0 0 6px ${esc(v.color)};"></span>
      <span class="name">${esc(a.label || v.name)}</span>
      <span class="sub">${esc(v.name)} · ${esc(T(hasKey ? "provider.ok" : "provider.noKey"))}</span>
      <button class="btn-secondary inline-action" data-del="${esc(a.id)}">${esc(T("provider.remove"))}</button>
    </div>`;
  }).join("");
  const add = `<div class="provider-add">
    <select id="pvVendor">${providerVendors.map((v) => `<option value="${esc(v.id)}">${esc(v.name)}</option>`).join("")}</select>
    <input id="pvLabel" placeholder="${esc(T("provider.label"))}" />
    <input id="pvKey" type="password" placeholder="${esc(T("provider.apiKey"))}" />
    <button class="btn-primary" id="pvAdd">${esc(T("provider.add"))}</button>
  </div>`;
  const empty = rows ? "" : `<div class="provider-empty">${esc(T("provider.noAccounts"))}</div>`;
  list.innerHTML = rows + add + empty;
  list.querySelectorAll("[data-del]").forEach((b) => b.addEventListener("click", async () => {
    try { await invoke("delete_provider_account", { id: b.dataset.del }); } catch (e) { console.error(e); }
    renderProviderSettings(); refresh(); fit();
  }));
  el("pvAdd")?.addEventListener("click", async () => {
    const v = el("pvVendor").value;
    const label = el("pvLabel").value.trim();
    const key = el("pvKey").value.trim();
    if (!key) return;
    try {
      await invoke("save_provider_account", {
        acct: { id: v + ":" + Date.now(), vendor_id: v, label, api_key: key, platform_token: "", access_key: "", secret_key: "", base_url: "", budget: null, budget_reset_day: null, enabled: true },
      });
    } catch (e) { console.error(e); }
    renderProviderSettings(); refresh(); fit();
  });
  fit();
}

// ── settings UI ──
function applySettings() {
  document.body.classList.remove("theme-dark", "theme-light", "theme-auto");
  document.body.classList.add(`theme-${settings.theme}`);
  if (refreshTimer) clearInterval(refreshTimer);
  refreshTimer = setInterval(refresh, settings.refreshMs);
  const intervalEl = el("optInterval");
  if (intervalEl) intervalEl.value = String(settings.refreshMs);
  document.querySelectorAll(".theme-btn[data-lang]").forEach((b) => b.setAttribute("data-active", b.dataset.lang === I18N.code ? "true" : "false"));
}

function wireSettings() {
  el("btnSettings")?.addEventListener("click", showSettings);
  el("btnSettingsBack")?.addEventListener("click", hideSettings);
  el("optInterval")?.addEventListener("change", (e) => { settings.refreshMs = parseInt(e.target.value, 10); saveSettings(); applySettings(); });
  document.querySelectorAll(".theme-btn[data-lang]").forEach((b) => b.addEventListener("click", () => {
    I18N.set(b.dataset.lang); applySettings(); if (lastSnapshot) render(lastSnapshot); renderProviderSettings();
  }));
  el("btnResetDefaults")?.addEventListener("click", () => { settings = normalizeSettings({}); saveSettings(); applySettings(); });
  el("btnSaveSettings")?.addEventListener("click", () => { saveSettings(); applySettings(); flashSaved(); });
}

function flashSaved(msg) {
  const ind = el("savedIndicator"); const btn = el("btnSaveSettings");
  const txt = msg || T("saved");
  if (ind) { ind.textContent = txt; ind.classList.add("show"); clearTimeout(flashSaved._t); flashSaved._t = setTimeout(() => ind.classList.remove("show"), 1500); }
  if (btn) { const old = btn.textContent; btn.textContent = txt; clearTimeout(flashSaved._b); flashSaved._b = setTimeout(() => { btn.textContent = old; }, 1400); }
}

function showSettings() {
  const st = el("settings"); if (st) st.style.display = ""; fit();
}
function hideSettings() { const st = el("settings"); if (st) st.style.display = "none"; fit(); }

window.addEventListener("DOMContentLoaded", () => {
  el("btnRefresh")?.addEventListener("click", refresh);
  wireSettings();
  applySettings();
  renderProviderSettings();
  refresh();
});
