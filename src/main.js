// Tally strip: single-line thin widget. Subscription = 3 concentric rings
// (inner 5h / mid week / outer month), center shows 5h remaining %.
// Balance = logo + remaining money. Trailing = today/month token totals.
// Localized via window.I18N (en + zh-CN).
const invoke = window.__TAURI__?.core?.invoke ||
  (() => Promise.reject(new Error("Tauri invoke unavailable")));

const SETTINGS_KEY = "usage-widget:settings:v2";
const PIN_KEY = "tally:pin";
const DEFAULT_SETTINGS = { refreshMs: 120_000, autostart: false };
const ALLOWED_REFRESH_MS = new Set([60_000, 120_000, 300_000, 600_000]);

const I18N = window.I18N || { t: (k) => k, set: () => {}, code: "zh-CN" };
function T(key, vars) { return I18N.t(key, vars); }
function esc(s) { return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c])); }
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
  if (n == null || isNaN(n)) return "—";
  if (n >= 1_000_000_000) return (n / 1_000_000_000).toFixed(2).replace(/\.?0+$/, "") + "B";
  if (n >= 1_000_000) return (n / 1_000_000).toFixed(2).replace(/\.?0+$/, "") + "M";
  if (n >= 1_000) return (n / 1_000).toFixed(1).replace(/\.0$/, "") + "K";
  return String(n);
}

function normalizeSettings(s) {
  const next = { ...DEFAULT_SETTINGS, ...s };
  next.refreshMs = ALLOWED_REFRESH_MS.has(Number(next.refreshMs)) ? Number(next.refreshMs) : DEFAULT_SETTINGS.refreshMs;
  return next;
}
function loadSettings() { try { return normalizeSettings(JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}")); } catch { return normalizeSettings({}); } }
function saveSettings() { try { localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings)); } catch {} }

let settings = loadSettings();
let pinned = localStorage.getItem(PIN_KEY) === "true";
let refreshTimer = null;
let refreshInFlight = false;
let refreshQueued = false;
let lastSnapshot = null;
let providerVendors = [];

// ── helpers ──
function remPct(w) { return w ? Math.max(0, Math.round(100 - (w.used_percent || 0))) : 0; }
function countdown(w) {
  if (!w || !w.resets_at) return "—";
  const diff = new Date(w.resets_at).getTime() - Date.now();
  if (diff <= 0) return "0m";
  const mins = diff / 60000, hrs = mins / 60, days = hrs / 24;
  if (hrs < 1) return Math.max(1, Math.round(mins)) + "m";
  if (days < 1) return Math.round(hrs) + "h";
  if (days < 30) return Math.round(days) + "d";
  return Math.round(days / 30) + "M";
}

function ringGauge(s) {
  const r5 = remPct(s.five_hour), rw = remPct(s.weekly), rm = s.monthly ? remPct(s.monthly) : 0;
  const C = 2 * Math.PI;
  const arc = (r, pct, color, width) => {
    const len = C * r;
    return `<circle cx="52" cy="52" r="${r}" fill="none" stroke="${esc(color)}" stroke-width="${width}" stroke-linecap="round"
      stroke-dasharray="${len.toFixed(2)}" stroke-dashoffset="${(len * (1 - pct / 100)).toFixed(2)}" transform="rotate(-90 52 52)"/>`;
  };
  // Three distinct colors: inner = 5h (brightest), mid = week, outer = month.
  const col5 = s.color;             // 5h  -> brand color
  const colW = "#F5B84B";           // week -> amber
  const colM = "#7aa2ff";           // month -> blue
  return `<svg class="ring" width="80" height="80" viewBox="0 0 104 104" aria-hidden="true">
    <circle cx="52" cy="52" r="34" fill="none" stroke="rgba(255,255,255,0.14)" stroke-width="7"/>
    <circle cx="52" cy="52" r="27" fill="none" stroke="rgba(255,255,255,0.14)" stroke-width="7"/>
    <circle cx="52" cy="52" r="20" fill="none" stroke="rgba(255,255,255,0.20)" stroke-width="8"/>
    ${arc(34, rm, colM, 7)}
    ${arc(27, rw, colW, 8)}
    ${arc(20, r5, col5, 9)}
    <text x="52" y="61" text-anchor="middle" fill="#fff" font-size="22" font-weight="800">${r5}%</text>
  </svg>`;
}

function subSegment(s) {
  const cd = (w) => countdown(w);
  const monthly = s.monthly ? cd(s.monthly) : "—";
  return `<span class="seg sub" style="--c:${esc(s.color)}">
    ${ringGauge(s)}
    <span class="sub-info">
      <span class="nm">${esc(s.name)}</span>
      <span class="sub-reset">5h ${cd(s.five_hour)} · ${T("provider.weekly")} ${cd(s.weekly)} · ${T("provider.monthly")} ${monthly}</span>
    </span>
  </span>`;
}

function balSegment(b) {
  const glyph = (b.name || "?").charAt(0).toUpperCase();
  const amt = b.remaining > 0 ? "剩" + fmtCurrency(b.remaining, b.currency) : (b.note || "—");
  return `<span class="seg bal" style="--c:${esc(b.color)}">
    <span class="logo" style="background:${esc(b.color)}2a; border:1px solid ${esc(b.color)};">${esc(glyph)}</span>
    <span class="nm">${esc(b.name)}</span><span class="amt">${esc(amt)}</span>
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
    const html = subs.map(subSegment).join("") + bals.map(balSegment).join("");
    track.innerHTML = html || `<span class="seg muted">${esc(T("provider.noAccounts"))}</span>`;
  }
  const s = el("stripSummary");
  if (s) s.textContent = `${T("period.today")} ${fmtTokens(sum.today_tokens)} · ${T("period.mtd")} ${fmtTokens(sum.mtd_tokens)}`;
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

// ── window fit / position ──
function fit() {
  const st = el("settings");
  const settingsOpen = st && st.style.display !== "none";
  if (settingsOpen) {
    void invoke("set_resizable", { resizable: true }).catch(() => {});
    void invoke("set_window_size", { width: SEARCH_SETTINGS_W, height: SEARCH_SETTINGS_H }).catch(() => {});
    void position();
    return;
  }
  void invoke("set_resizable", { resizable: false }).catch(() => {});
  if (pinned) return; // pinned = frozen (no auto resize / auto-dock back)
  const track = el("stripTrack");
  const summary = el("stripSummary");
  const btns = document.querySelector(".strip-btns");
  const w = (track?.scrollWidth || 200) + (summary?.offsetWidth || 0) + (btns?.offsetWidth || 60) + 16;
  void invoke("set_window_size", { width: Math.max(260, w), height: 92 }).catch(() => {});
  position();
}
function position() {
  if (pinned) return; // pinned = keep user position, don't auto-dock
  void invoke("dock_shell_bottom_right", {}).catch(() => {});
}

// ── pin ──
function reflectPin() { const b = el("btnPin"); if (b) b.classList.toggle("pinned", pinned); }
function setPin(v) { pinned = v; localStorage.setItem(PIN_KEY, v ? "true" : "false"); reflectPin(); }

// ── provider settings ──
async function renderProviderSettings() {
  const list = el("providerList");
  if (!list) return;
  let cfg = { accounts: [] };
  try { providerVendors = await invoke("get_provider_vendors"); } catch (e) { console.error("[tally-strip] vendors error:", e); }
  try { cfg = await invoke("get_provider_config"); } catch (e) { console.error("[tally-strip] providers error:", e); }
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
      await invoke("save_provider_account", { acct: { id: v + ":" + Date.now(), vendor_id: v, label, api_key: key, platform_token: "", access_key: "", secret_key: "", base_url: "", budget: null, budget_reset_day: null, enabled: true } });
    } catch (e) { console.error(e); }
    renderProviderSettings(); refresh(); fit();
  });
}

// ── settings UI ──
const SEARCH_SETTINGS_W = 560, SEARCH_SETTINGS_H = 460;
function applySettings() {
  if (refreshTimer) clearInterval(refreshTimer);
  refreshTimer = setInterval(refresh, settings.refreshMs);
  const intervalEl = el("optInterval");
  if (intervalEl) intervalEl.value = String(settings.refreshMs);
  document.querySelectorAll(".theme-btn[data-lang]").forEach((b) => b.setAttribute("data-active", b.dataset.lang === I18N.code ? "true" : "false"));
  reflectPin();
}

async function refreshAutostartUI() {
  let on = false;
  try { on = await invoke("get_autostart"); } catch (e) { console.error("[tally-strip] autostart err:", e); }
  const onBtn = el("btnAutoOn"), offBtn = el("btnAutoOff");
  if (onBtn) onBtn.setAttribute("data-active", on ? "true" : "false");
  if (offBtn) offBtn.setAttribute("data-active", on ? "false" : "true");
}

function wireSettings() {
  el("btnSettings")?.addEventListener("click", showSettings);
  el("btnSettingsBack")?.addEventListener("click", hideSettings);
  el("btnPin")?.addEventListener("click", () => setPin(!pinned));
  el("optInterval")?.addEventListener("change", (e) => { settings.refreshMs = parseInt(e.target.value, 10); saveSettings(); applySettings(); });
  document.querySelectorAll(".theme-btn[data-lang]").forEach((b) => b.addEventListener("click", () => {
    I18N.set(b.dataset.lang); applySettings(); if (lastSnapshot) render(lastSnapshot); renderProviderSettings();
  }));
  el("btnAutoOn")?.addEventListener("click", async () => { await invoke("set_autostart", { enabled: true }); refreshAutostartUI(); });
  el("btnAutoOff")?.addEventListener("click", async () => { await invoke("set_autostart", { enabled: false }); refreshAutostartUI(); });
  el("btnResetDefaults")?.addEventListener("click", () => { settings = normalizeSettings({}); saveSettings(); applySettings(); });
  el("btnSaveSettings")?.addEventListener("click", () => { saveSettings(); applySettings(); });
}

function flashSaved() { /* kept for parity; unused */ }

function showSettings() { const st = el("settings"); if (st) st.style.display = ""; fit(); }
function hideSettings() { const st = el("settings"); if (st) st.style.display = "none"; fit(); }

window.addEventListener("DOMContentLoaded", () => {
  el("btnRefresh")?.addEventListener("click", refresh);
  wireSettings();
  applySettings();
  renderProviderSettings();
  refreshAutostartUI();
  refresh();
});
