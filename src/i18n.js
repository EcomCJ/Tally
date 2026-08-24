// Lightweight i18n for Tally. en + zh-CN. Defaults to zh-CN ("中文").
// Usage:
//   window.I18N.set("zh-CN" | "en")
//   window.I18N.t("key", vars?)      -> localized string (falls back to en)
//   window.I18N.applyStatic()        -> fill [data-i18n*] elements
(function () {
  const LOCALES = [
    { code: "zh-CN", name: "中文" },
    { code: "en", name: "English" },
  ];

  const STRINGS = {
    "zh-CN": {
      "app.title": "TALLY · AI 用量监控",
      "subtitle": "所有百分比 = 已用占上限 · 来自本地日志的实时数据",
      "live": "在线",
      "title.expand": "展开",
      "title.refresh": "立即刷新",
      "title.settings": "设置",
      "title.compact": "紧凑仪表",
      "title.fullView": "完整视图",
      "title.collapse": "收起",
      "title.hide": "隐藏",
      "title.back": "返回",

      "empty.title": "未连接订阅",
      "empty.body": "安装并认证至少一个 CLI 后即可查看用量。",
      "empty.installClaude": "安装 Claude Code",
      "empty.installCodex": "安装 Codex CLI",
      "empty.hint": "安装后运行 <code>claude setup-token</code> 或 <code>codex login</code>，然后刷新。",

      "ring.5h": "5 小时",
      "ring.weekly": "每周",
      "cap.resets": "重置", // followed by time

      "stat.in": "输入 Token",
      "stat.out": "输出 Token",
      "stat.cacheR": "缓存读",
      "stat.cacheW": "缓存写",
      "stat.reasoning": "推理",
      "stat.cached": "缓存输入",
      "stat.requests": "请求数",
      "stat.apiEquiv": "API 等价",

      "roi.vs": "对比按量付费",
      "roi.mtd": "本月 · API 等价",
      "roi.subs": "订阅",
      "roi.leverage": "ROI · 杠杆",
      "roi.saved": "已节省", // "<n> loaded ... saved <label>"
      "roi.daysAvg": "{d} 天 · 日均 {v}", // "<d> days · <v>/day avg"

      "period.now": "当前",
      "period.today": "今天",
      "period.mtd": "本月",
      "pill.weekly": "每周",
      "dataview.label": "数据视图",
      "data.never": "数据：—",
      "roi.apiEquiv": "API 等价",

      "set.title": "设置",
      "set.autostart": "开机自启动",
      "set.interval": "刷新间隔",
      "set.minute": "{n} 分钟",
      "set.opacity": "玻璃不透明度",
      "set.theme": "主题",
      "theme.dark": "深色",
      "theme.light": "浅色",
      "theme.auto": "自动",
      "set.presence": "应用入口",
      "presence.trayOn": "显示托盘",
      "presence.trayOff": "隐藏托盘",
      "presence.tbOn": "显示任务栏",
      "presence.tbOff": "隐藏任务栏",
      "hint.presence": "Tally 至少保留一个入口以确保应用可恢复。",
      "set.updates": "更新",
      "updates.auto": "自动检查",
      "updates.manual": "手动",
      "updates.checkNow": "立即检查",
      "updates.openRelease": "打开发布页",
      "set.compact": "紧凑数据视图",
      "compact.hide": "隐藏",
      "compact.show": "显示",
      "hint.compact": "开启后在紧凑仪表下显示日期区间选择器。",
      "set.roiDenom": "ROI 分母",
      "roi.prorated": "按比例",
      "roi.monthly": "整月",
      "hint.roiDenom": "按比例：时段花费 ÷ 按时段折算的订阅（如 7 天 ÷ 7/30×月费）。整月：总是除以整月订阅。",
      "set.planNotes": "套餐备注",
      "ph.planClaude": "Claude 备注（徽章保持自动）",
      "ph.planCodex": "Codex 备注（徽章保持自动）",
      "set.actualCost": "实际月费",
      "cost.claude": "Claude",
      "cost.codex": "Codex",
      "ph.auto": "自动",
      "hint.actualCost": "留空使用检测到的官方价格；填入你的折扣月费用于 ROI。",
      "set.resetDefaults": "恢复默认",
      "set.save": "保存",
      "set.lang": "界面语言",
      "saved": "✓ 已保存",
      "reset": "✓ 已重置",
      "current": "✓ 已是最新",
      "update.checking": "正在检查 GitHub 更新…",
      "update.failed": "更新检查失败",
      "update.available": "发现新版本：{v}",
      "update.upToDate": "已是最新：{v}",
      "update.cannotOpen": "无法打开更新链接",
      "download.asset": "下载 {n}",
      "download.open": "打开发布页",
      "data.prefix": "数据：",
      "age.justNow": "刚刚",
      "age.minute": "{n} 分钟前",
      "age.hour": "{n} 小时前",
      "age.day": "{n} 天前",
      "age.never": "从未见过",
      "state.ready": "就绪",
      "state.pending": "重置中",
      "subs.breakdown": "{c} Claude + {x} Codex",
      "error": "错误",

      "provider.title": "API 提供商",
      "provider.add": "添加账号",
      "provider.addFor": "添加{name}",
      "provider.noAccounts": "尚未添加提供商账号",
      "provider.label": "名称",
      "provider.apiKey": "API Key",
      "provider.platformToken": "平台会话 Token",
      "provider.budget": "月预算",
      "provider.remove": "移除",
      "provider.save": "保存",
      "provider.cancel": "取消",
      "provider.vendor": "厂商",
      "provider.balance": "余额",
      "provider.spendMtd": "本月花费",
      "provider.requests": "请求",
      "provider.error": "出错",
      "provider.plan": "套餐",
      "provider.rolling": "5 小时",
      "provider.weekly": "每周",
      "provider.monthly": "每月",
      "provider.noKey": "未配置",
      "provider.ok": "正常",
      "provider.help": "余额环 = 已用占充值总额；时段数据来自官方接口。",
    },
    en: {
      "app.title": "TALLY · AI Usage Monitor",
      "subtitle": "All percentages = used of cap · live from local logs",
      "live": "LIVE",
      "title.expand": "Expand",
      "title.refresh": "Refresh now",
      "title.settings": "Settings",
      "title.compact": "Compact gauges",
      "title.fullView": "Full view",
      "title.collapse": "Collapse",
      "title.hide": "Hide",
      "title.back": "Back",

      "empty.title": "No subscription connected",
      "empty.body": "Install + authenticate at least one CLI to see your usage.",
      "empty.installClaude": "Install Claude Code",
      "empty.installCodex": "Install Codex CLI",
      "empty.hint": "After install: run <code>claude setup-token</code> or <code>codex login</code>, then refresh.",

      "ring.5h": "5-HOUR",
      "ring.weekly": "WEEKLY",
      "cap.resets": "resets",

      "stat.in": "tokens in",
      "stat.out": "tokens out",
      "stat.cacheR": "cache read",
      "stat.cacheW": "cache write",
      "stat.reasoning": "reasoning",
      "stat.cached": "cached",
      "stat.requests": "requests",
      "stat.apiEquiv": "api equiv",

      "roi.vs": "vs pay-as-you-go",
      "roi.mtd": "MTD · API equiv",
      "roi.subs": "Subscriptions",
      "roi.leverage": "ROI · leverage",
      "roi.saved": "saved",
      "roi.daysAvg": "{d} days · {v}/day avg",

      "period.now": "Now",
      "period.today": "Today",
      "period.mtd": "MTD",
      "pill.weekly": "Weekly",
      "dataview.label": "Data view",
      "data.never": "data: —",
      "roi.apiEquiv": "API EQUIV",

      "set.title": "Settings",
      "set.autostart": "Autostart on boot",
      "set.interval": "Refresh interval",
      "set.minute": "{n} minute",
      "set.opacity": "Glass opacity",
      "set.theme": "Theme",
      "theme.dark": "Dark",
      "theme.light": "Light",
      "theme.auto": "Auto",
      "set.presence": "App presence",
      "presence.trayOn": "Tray on",
      "presence.trayOff": "Tray off",
      "presence.tbOn": "Taskbar on",
      "presence.tbOff": "Taskbar off",
      "hint.presence": "Tally keeps at least one surface enabled so the app stays recoverable.",
      "set.updates": "Updates",
      "updates.auto": "Auto-check",
      "updates.manual": "Manual",
      "updates.checkNow": "Check now",
      "updates.openRelease": "Open release",
      "set.compact": "Compact data view",
      "compact.hide": "Hide",
      "compact.show": "Show",
      "hint.compact": "Shows the date-range picker under compact gauges when enabled.",
      "set.roiDenom": "ROI denominator",
      "roi.prorated": "Prorated",
      "roi.monthly": "Full monthly",
      "hint.roiDenom": "Prorated: period spend ÷ period-scaled sub (e.g. 7D ÷ 7/30 × monthly). Full monthly: always ÷ full monthly sub.",
      "set.planNotes": "Plan notes",
      "ph.planClaude": "Claude note (badge stays auto)",
      "ph.planCodex": "Codex note (badge stays auto)",
      "set.actualCost": "Actual monthly cost",
      "cost.claude": "Claude",
      "cost.codex": "Codex",
      "ph.auto": "Auto",
      "hint.actualCost": "Leave blank to use detected list price. Enter your discounted monthly price for ROI.",
      "set.resetDefaults": "Reset defaults",
      "set.save": "Save",
      "set.lang": "Language",
      "saved": "✓ Saved",
      "reset": "✓ Reset",
      "current": "✓ Current",
      "update.checking": "Checking GitHub Releases...",
      "update.failed": "Update check failed",
      "update.available": "Update available: {v}",
      "update.upToDate": "Up to date: {v}",
      "update.cannotOpen": "Could not open update link",
      "download.asset": "Download {n}",
      "download.open": "Open release",
      "data.prefix": "data: ",
      "age.justNow": "just now",
      "age.minute": "{n}m ago",
      "age.hour": "{n}h ago",
      "age.day": "{n}d ago",
      "age.never": "never seen",
      "state.ready": "ready",
      "state.pending": "pending",
      "subs.breakdown": "{c} Claude + {x} Codex",
      "error": "error",

      "provider.title": "API providers",
      "provider.add": "Add account",
      "provider.addFor": "Add {name}",
      "provider.noAccounts": "No provider accounts yet",
      "provider.label": "Label",
      "provider.apiKey": "API Key",
      "provider.platformToken": "Platform token",
      "provider.budget": "Monthly budget",
      "provider.remove": "Remove",
      "provider.save": "Save",
      "provider.cancel": "Cancel",
      "provider.vendor": "Vendor",
      "provider.balance": "Balance",
      "provider.spendMtd": "Spent MTD",
      "provider.requests": "Requests",
      "provider.error": "Error",
      "provider.plan": "Plan",
      "provider.rolling": "5h",
      "provider.weekly": "Weekly",
      "provider.monthly": "Monthly",
      "provider.noKey": "not configured",
      "provider.ok": "OK",
      "provider.help": "Balance ring = used vs funded total; period data from official APIs.",
    },
  };

  function interpolate(str, vars) {
    if (!vars) return str;
    return str.replace(/\{(\w+)\}/g, (m, k) => (vars[k] !== undefined ? vars[k] : m));
  }

  const storageKey = "tally:locale";
  const current = { code: "zh-CN" };

  function detect() {
    try {
      const stored = localStorage.getItem(storageKey);
      if (stored === "en" || stored === "zh-CN") return stored;
    } catch (e) {}
    return "zh-CN";
  }

  function t(key, vars) {
    const table = STRINGS[current.code] || {};
    let s = table[key];
    if (s === undefined) {
      s = (STRINGS.en || {})[key];
      if (s === undefined) return key;
    }
    return interpolate(s, vars);
  }

  function applyStatic() {
    document.documentElement.lang = current.code;
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const n = el.getAttribute("data-i18n-n");
      el.textContent = t(el.getAttribute("data-i18n"), n ? { n } : undefined);
    });
    document.querySelectorAll("[data-i18n-html]").forEach((el) => {
      el.innerHTML = t(el.getAttribute("data-i18n-html"));
    });
    document.querySelectorAll("[data-i18n-title]").forEach((el) => {
      el.setAttribute("title", t(el.getAttribute("data-i18n-title")));
    });
    document.querySelectorAll("[data-i18n-placeholder]").forEach((el) => {
      el.setAttribute("placeholder", t(el.getAttribute("data-i18n-placeholder")));
    });
  }

  function set(code) {
    current.code = code === "en" ? "en" : "zh-CN";
    try {
      localStorage.setItem(storageKey, current.code);
    } catch (e) {}
    applyStatic();
  }

  window.I18N = {
    locales: LOCALES,
    t,
    applyStatic,
    set,
    get code() {
      return current.code;
    },
  };

  set(detect());
})();
