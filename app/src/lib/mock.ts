// Browser-preview data only. Never used inside the desktop app.
import type {
  AiStatus, AppInfo, Approval, AssistantReply, ChatEvent, CleanReport, Finding, Health, History, Inbox,
  OptimizePlan, OptimizeReport, ScanReport, Settings, StartupItem,
} from "./types";

const GB = 1024 ** 3, MB = 1024 ** 2;
const now = Date.now();
const iso = (minsAgo: number) => new Date(now - minsAgo * 60000).toISOString();

const health: Health = {
  taken_at: iso(0), os: "Windows 11 Home 24H2", host_name: "AMIT-LAPTOP", uptime_secs: 9 * 86400 + 4 * 3600,
  is_admin: false, cpu_brand: "Intel Core i5-1135G7", cpu_cores: 8, cpu_percent: 23, memory_total: 8 * GB,
  memory_used: 6.9 * GB, swap_total: 4 * GB, swap_used: 1.2 * GB, process_count: 214,
  disks: [
    { mount: "C:\\", name: "Windows", file_system: "NTFS", kind: "SSD", total_bytes: 237 * GB, free_bytes: 21.4 * GB, removable: false, is_system: true },
    { mount: "D:\\", name: "Data", file_system: "NTFS", kind: "HDD", total_bytes: 931 * GB, free_bytes: 402 * GB, removable: false, is_system: false },
  ],
  gpus: [{ name: "Intel Iris Xe Graphics", memory_bytes: null, dedicated: false }],
  top_memory: [
    { name: "chrome", processes: 24, memory_bytes: 2.4 * GB, cpu_percent: 6.1, system: false },
    { name: "Teams", processes: 7, memory_bytes: 1.1 * GB, cpu_percent: 2.3, system: false },
    { name: "MsMpEng", processes: 1, memory_bytes: 310 * MB, cpu_percent: 0.4, system: true },
    { name: "Code", processes: 11, memory_bytes: 820 * MB, cpu_percent: 1.2, system: false },
    { name: "explorer", processes: 1, memory_bytes: 190 * MB, cpu_percent: 0.3, system: true },
    { name: "Spotify", processes: 5, memory_bytes: 340 * MB, cpu_percent: 0.8, system: false },
  ],
  top_cpu: [
    { name: "chrome", processes: 24, memory_bytes: 2.4 * GB, cpu_percent: 6.1, system: false },
    { name: "Teams", processes: 7, memory_bytes: 1.1 * GB, cpu_percent: 2.3, system: false },
  ],
  temperatures: [{ label: "CPU", celsius: 61 }, { label: "Motherboard sensor (ACPI\\ThermalZone\\TZ00_0)", celsius: 41 }],
  battery: { percent: 76, charging: false, on_ac_power: false, design_capacity_mwh: 56000, full_charge_capacity_mwh: 43100 },
  security: { defender_antivirus_enabled: true, defender_realtime_enabled: true, defender_signature_age_days: 1,
    other_antivirus: null, other_firewall: null, firewall_profiles: [["Domain", true], ["Private", true], ["Public", true]] },
  physical_disks: [{ name: "NVMe WDC SN530 256GB", media: "SSD", health: "Healthy", size_bytes: 256 * GB }],
};

const findings: Finding[] = [
  { id: "ram.high", severity: "warning", topics: ["performance"], title: "RAM 86% bhari hai",
    detail: "Sabse zyada RAM: chrome (2.4 GB), Teams (1.1 GB), Code (820 MB). Jo kaam mein nahi hai use band kar dein.",
    action: { kind: "close_apps", apps: ["chrome", "Teams", "Code"] } },
  { id: "junk.found", severity: "info", topics: ["storage"], title: "3.2 GB bekaar files mili",
    detail: "Temp files, cache aur purane logs. Personal files ko kuch nahi hoga.", action: { kind: "clean" } },
  { id: "startup.many", severity: "warning", topics: ["performance"], title: "11 startup apps chalu hain",
    detail: "Inhe band karna safe hai: Spotify, Discord, Microsoft Teams.", action: { kind: "review_startup" } },
  { id: "uptime.long", severity: "info", topics: ["performance"], title: "PC 9 din se restart nahi hua",
    detail: "Restart karne se atki memory saaf hoti hai aur updates install hote hain.", action: { kind: "restart" } },
];

const cleaner = (id: string, name: string, cat: string, risk: "safe" | "ask", bytes: number, files: number, extra: Partial<ScanReport["cleaners"][0]> = {}) => ({
  id, name, description: "", category: cat, risk, needs_admin: false, privacy: false, note: null,
  status: { kind: "ready" as const }, files, bytes,
  sample: [{ path: `C:\\Users\\amit\\AppData\\Local\\${name.replace(/ /g, "")}\\data_${files}`, bytes: Math.round(bytes / 6) }],
  blocked: [], flagged: [], flagged_bytes: 0, ...extra,
});

const scan: ScanReport = {
  duration_ms: 1840, total_files: 18342, total_bytes: 3.2 * GB,
  cleaners: [
    cleaner("windows.temp.user", "Temp files (aapke)", "system", "safe", 1.21 * GB, 5230, {
      description: "Apps ki chhodi hui temporary files.",
      flagged: [
        { path: "C:\\Users\\amit\\AppData\\Local\\Temp\\Rar$EXa12\\Invoice_March.pdf", bytes: 1.2 * MB, kind: "document", review: null },
        { path: "C:\\Users\\amit\\AppData\\Local\\Temp\\WhatsApp\\IMG_2041.jpg", bytes: 3.1 * MB, kind: "photo", review: "Photo user ki apni ho sakti hai" },
      ], flagged_bytes: 4.3 * MB }),
    cleaner("chrome.cache", "Google Chrome cache", "browser", "safe", 940 * MB, 9120, { description: "Websites ki cached files. Login aur history safe rahenge." }),
    cleaner("windows.thumbnails", "Thumbnail cache", "system", "safe", 212 * MB, 6),
    cleaner("discord.cache", "Discord cache", "apps", "safe", 388 * MB, 2210, { status: { kind: "app_running", apps: ["discord.exe"] } }),
    cleaner("gpu.shader_cache.directx", "DirectX shader cache", "games", "ask", 296 * MB, 801, { note: "Pehli baar game kholne par thodi der atak aa sakti hai." }),
    cleaner("windows.recycle_bin", "Recycle Bin (purani cheezein)", "recycle_bin", "ask", 180 * MB, 41, { note: "Recycle Bin se hatayi files wapas nahi aatin." }),
    cleaner("windows.update.downloads", "Windows Update ka bacha data", "system", "ask", 0, 0, { needs_admin: true, status: { kind: "needs_admin" } }),
    cleaner("edge.cache", "Microsoft Edge cache", "browser", "safe", 0, 0, { status: { kind: "empty" } }),
  ],
};

const startup: StartupItem[] = [
  { id: "run-user:Spotify", name: "Spotify", command: "C:\\Users\\amit\\AppData\\Roaming\\Spotify\\Spotify.exe /background", source: "run_user", source_label: "Registry (sirf aap)", enabled: true, needs_admin: false, advice: "disable", advice_note: "Spotify zarurat par khud khol sakte hain." },
  { id: "run-user:Discord", name: "Discord", command: "Update.exe --processStart Discord.exe", source: "run_user", source_label: "Registry (sirf aap)", enabled: true, needs_admin: false, advice: "disable", advice_note: "Discord zarurat par khud khol sakte hain." },
  { id: "run-machine:SecurityHealth", name: "SecurityHealth", command: "%windir%\\system32\\SecurityHealthSystray.exe", source: "run_machine", source_label: "Registry (sab users)", enabled: true, needs_admin: true, advice: "keep", advice_note: "Windows Security ka icon aur alerts. Chalu rakhein." },
  { id: "run-user:MicrosoftEdgeAutoLaunch", name: "MicrosoftEdgeAutoLaunch", command: "msedge.exe --no-startup-window", source: "run_user", source_label: "Registry (sirf aap)", enabled: true, needs_admin: false, advice: "disable", advice_note: "Edge ko pehle se chalu rakhta hai. Band karne se PC jaldi start hoga." },
  { id: "run-machine:RtkAudUService", name: "RtkAudUService", command: "RtkAudUService64.exe -background", source: "run_machine", source_label: "Registry (sab users)", enabled: true, needs_admin: true, advice: "keep", advice_note: "Realtek audio driver." },
  { id: "folder-user:Notion.lnk", name: "Notion", command: "C:\\...\\Startup\\Notion.lnk", source: "folder_user", source_label: "Startup folder (sirf aap)", enabled: false, needs_admin: false, advice: "neutral", advice_note: null },
  { id: "run-user:OneDrive", name: "OneDrive", command: "OneDrive.exe /background", source: "run_user", source_label: "Registry (sirf aap)", enabled: true, needs_admin: false, advice: "disable", advice_note: "Band karne par files tab tak sync nahi hongi jab tak OneDrive khud na kholein." },
];

let settings: Settings = {
  trust_level: "ask", whitelist: [], recycle_bin_min_age_days: 7, privacy_consent: false, disabled_cleaners: [],
  enabled_cleaners: [], language: "en",
  agent: {
    enabled: true, start_with_windows: true, sample_minutes: 5, daily_summary: "21:00",
    weekly_summary: { weekday: 6, time: "20:00" }, smart_alerts: true,
    auto_clean: { frequency: "daily", time: "13:00", weekday: 6, only_when_idle: true, when_disk_low: true },
    approval: "ask_always",
    notify: { enabled: true, sound: true, max_per_day: 4, quiet_from: "22:30", quiet_to: "08:00" },
  },
  ai: { enabled: true, tier: "balanced", use_gpu: true, unload_after_secs: 120, review_files: true, write_summaries: true, provider: "local", api: { preset: "gemini", base_url: "", model: "", tool_calling: true }, tool_calling: true },
  check_updates: true, skipped_version: null,
  boost: { never: [], auto_game: false, ram_guard: false, ram_guard_percent: 88 },
  auto: { enabled: false, interval_minutes: 10, ram_limit_percent: 85, free_ram: true, clean_junk: true, cleaners: ["windows.temp.user", "windows.thumbnails"], notify: true, eco_cpu: false, cpu_limit_percent: 90, eco_gpu: false, gpu_limit_percent: 90, purge_standby: false, use_ai: false, ai_tier: null,
    clean_schedule: { mode: "interval", every_hours: 6, time: "13:00", weekdays: [6] },
    clean_conditions: { only_idle_minutes: 3, skip_on_battery: false, skip_when_fullscreen: true, run_missed_on_start: true, disk_low_percent: 10 },
    clean_limits: { max_gb_per_run: 0, min_age_hours_floor: 0, preview_only: false }, extra_cleaners: [] },
  restore_point_before_tweaks: true, rev: 0,
};

const approvals: Approval[] = [{
  id: 7, at: iso(18), status: "pending", title: "1.6 GB saaf karne ki ijazat chahiye (2 files aapki ho sakti hain)",
  detail: {
    total_bytes: 1.6 * GB, ai_reviewed: 6,
    cleaners: [
      { id: "windows.temp.user", name: "Temp files (aapke)", bytes: 1.2 * GB, files: 5228, risk: "safe", note: null },
      { id: "chrome.cache", name: "Google Chrome cache", bytes: 410 * MB, files: 3120, risk: "safe", note: null },
    ],
    risky_files: scan.cleaners[0].flagged,
  },
}];

const inbox: Inbox = {
  unread: 2, pending_approvals: 1,
  messages: [
    { id: 12, at: iso(18), kind: "approval", title: approvals[0].title, body: "2 files documents/photos jaisi lagti hain; unhe aap ek-ek karke chun sakte hain.", ai_body: null, read: false, data: { approval_id: 7 } },
    { id: 11, at: iso(60 * 15), kind: "daily", title: "Aaj ki report", body: "• Aaj 1.4 GB jagah khaali hui (1 safai)\n• RAM ausat 71%, sabse zyada 93% (chrome sabse bhari)\n• CPU ausat 18%, sabse zyada 64%\n• System drive mein 21.4 GB khaali hai", ai_body: "Aaj PC ne theek kaam kiya: 1.4 GB jagah khaali hui. Shaam ko RAM 93% tak gayi thi, zyada tar chrome ki wajah se; kam tabs rakhne se PC aur tez chalega.", read: false, data: {} },
    { id: 10, at: iso(60 * 26), kind: "alert", title: "Nayi startup app: Notion", body: "Notion ab Windows ke saath apne aap chalegi. Agar roz zarurat nahi, toh Startup mein band kar sakte hain.", ai_body: null, read: true, data: {} },
    { id: 9, at: iso(60 * 50), kind: "alert", title: "RAM 92% bhari hai", body: "15 minute se RAM lagbhag poori bhari hai. Sabse zyada chrome (2.8 GB) le raha hai.", ai_body: null, read: true, data: {} },
  ],
};

const history: History = {
  summary: { changes: 6, bytes_freed: 7.8 * GB, undoable: 2 },
  rows: [
    { id: 6, at: iso(60 * 15), category: "clean", title: "Cleaned 1.4 GB (6120 files)", risk: "safe", status: "applied", bytes_freed: 1.4 * GB, items: 6120, can_undo: false },
    { id: 5, at: iso(60 * 30), category: "startup", title: "Startup se band kiya: Notion", risk: "ask", status: "applied", bytes_freed: 0, items: 1, can_undo: true },
    { id: 4, at: iso(60 * 72), category: "optimize", title: "Efficiency mode on: Teams (7 process)", risk: "ask", status: "applied", bytes_freed: 0, items: 7, can_undo: false },
    { id: 3, at: iso(60 * 100), category: "startup", title: "Startup se band kiya: Skype", risk: "ask", status: "applied", bytes_freed: 0, items: 1, can_undo: true },
    { id: 2, at: iso(60 * 150), category: "clean", title: "Cleaned 6.4 GB (31002 files)", risk: "ask", status: "applied", bytes_freed: 6.4 * GB, items: 31002, can_undo: false },
  ],
};

const aiStatus: AiStatus = {
  enabled: true, tier: "balanced", recommended: "balanced", ram_total: 8 * GB, has_gpu: false, loaded: null, progress: null,
  install: { runtime_installed: true, runtime_gpu: false, installed_tiers: ["balanced"], disk_bytes: 4.3 * GB },
  provider: "local", api: { preset: "gemini", base_url: "", model: "", tool_calling: true }, api_key_set: false, tool_calling: true,
  models: [
    { tier: "lite", name: "Qwen3.5 2B", repo: "unsloth/Qwen3.5-2B-GGUF", file: "Qwen3.5-2B-Q4_K_M.gguf", size: 1280835840, license: "Apache-2.0", context: 4096, style: "brief", description: "Lightest and quick. For older PCs with 4–8 GB RAM. Short answers; no tool calling.", installed: false, fits: true, moe: false, params: "2B", active_params: "2B", tool_calling: false },
    { tier: "balanced", name: "Granite 4.0 H Tiny (MoE)", repo: "unsloth/granite-4.0-h-tiny-GGUF", file: "granite-4.0-h-tiny-Q4_K_M.gguf", size: 4254815392, license: "Apache-2.0", context: 8192, style: "full", description: "Mixture-of-experts: 7B knowledge at 1B speed. Calls PC checks itself. For PCs with 8–16 GB RAM.", installed: true, fits: true, moe: true, params: "7B", active_params: "1B", tool_calling: true },
    { tier: "power", name: "LFM2 8B-A1B (MoE)", repo: "LiquidAI/LFM2-8B-A1B-GGUF", file: "LFM2-8B-A1B-Q4_K_M.gguf", size: 5044779712, license: "LFM Open License v1.0", context: 8192, style: "full", description: "Mixture-of-experts: 8.3B model with 1.5B active, built for fast on-device use and tool calling. For PCs with 12 GB+ RAM.", installed: false, fits: false, moe: true, params: "8.3B", active_params: "1.5B", tool_calling: true },
  ],
};

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function mock<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  await wait(cmd === "scan" || cmd === "optimize_plan" ? 900 : 120);
  const table: Record<string, unknown> = {
    app_info: { name: "Sweeplark", tagline: "Small bird. Clean PC.", tagline_hi: "Saaf PC, tez PC, aur control aapke haath mein.", version: "1.4.1", is_admin: false, os: "windows", developer: "Kartik Langwan", developer_title: "Independent developer · Delhi, India", developer_tagline: "I make websites, tools, apps and Discord bots that feel good to use.", developer_url: "https://kartiklangwan.runs-on.dev", repo: "KartikLangwan/sweeplark", portable: false } satisfies AppInfo,
    get_health: health,
    scan,
    clean: { freed_bytes: 2.36 * GB, deleted_files: 16541, ledger_id: 7,
      outcomes: [{ id: "windows.temp.user", name: "Temp files (aapke)", deleted_files: 5221, freed_bytes: 1.2 * GB, in_use: 7, changed: 0, kept_for_approval: 2, recycled: 0, skipped_reason: null, errors: [] }] } satisfies CleanReport,
    startup_list: startup,
    startup_set: 8,
    history,
    undo: history.rows[1],
    optimize_plan: { health, scan, startup, findings, auto_fix_ids: ["windows.temp.user", "chrome.cache", "windows.thumbnails"], auto_fix_bytes: 2.36 * GB, startup_suggestions: ["run-user:Spotify", "run-user:Discord"],
      profile: "balanced",
      tweaks: [
        { id: "perf.multimedia_scheduler", name: "Smoother multimedia scheduling", description: "Gives games and video steadier frame timing.", risk: "safe", restart: "reboot", note: null, needs_admin: true, blocked: null },
        { id: "perf.startup_delay", name: "No delay before startup apps", description: "Startup apps begin right away instead of after a wait.", risk: "safe", restart: null, note: null, needs_admin: false, blocked: null },
        { id: "perf.foreground_priority", name: "Favor the app you are using", description: "The window in front gets more CPU time.", risk: "ask", restart: "reboot", note: null, needs_admin: true, blocked: "above_trust_level" },
      ],
      startup_actions: [{ id: "run-user:Spotify", name: "Spotify", note: "Starts music at sign-in" }, { id: "run-user:Discord", name: "Discord", note: null }],
    } satisfies OptimizePlan,
    optimize_apply: { clean: { freed_bytes: 2.36 * GB, deleted_files: 14352, ledger_id: 7, outcomes: [] }, system_free_before: 21.4 * GB, system_free_after: 23.8 * GB, left_for_you: findings.filter((f) => f.id !== "junk.found"),
      steps: [
        { kind: "tweak", id: "perf.multimedia_scheduler", name: "Smoother multimedia scheduling", ok: true, detail: null },
        { kind: "tweak", id: "perf.startup_delay", name: "No delay before startup apps", ok: true, detail: null },
        { kind: "startup", id: "run-user:Spotify", name: "Spotify", ok: true, detail: null },
        { kind: "startup", id: "run-user:Discord", name: "Discord", ok: false, detail: "Access is denied." },
        { kind: "memory", id: "trim_ram", name: "Free RAM", ok: true, detail: String(310 * MB) },
      ],
      undoable_ids: [41, 42, 43], restore_point: "restore_point_ok" } satisfies OptimizeReport,
    optimize_undo: { undone: 3, errors: [] },
    settings_get: settings,
    auto_status: { last_at: iso(4), last_ram_percent: 71, last_ram_freed: 0, last_junk_freed: 180 * MB, last_eco_apps: 0, total_ram_freed: 1.2 * GB, total_junk_freed: 2.4 * GB, runs: 6, running: false, next_in_secs: 380, last_error: null, last_clean_at: iso(40), clean_skip: null, last_preview_bytes: 0 },
    auto_run_now: { last_at: iso(0), last_ram_percent: 74, last_ram_freed: 0, last_junk_freed: 40 * MB, last_eco_apps: 0, total_ram_freed: 1.2 * GB, total_junk_freed: 2.44 * GB, runs: 7, running: false, next_in_secs: 600, last_error: null, last_clean_at: iso(0), clean_skip: null, last_preview_bytes: 0 },
    cleaner_catalog: [
      { id: "windows.temp.user", name: "Temporary files (yours)", description: "Leftover temp files from apps", risk: "safe", note: null, needs_admin: false },
      { id: "windows.thumbnails", name: "Thumbnail cache", description: "Picture previews Windows rebuilds", risk: "safe", note: null, needs_admin: false },
      { id: "windows.crash_dumps.user", name: "Crash dumps (apps)", description: "Memory dumps after app crashes", risk: "safe", note: null, needs_admin: false },
      { id: "windows.error_reports.user", name: "Error reports (yours)", description: "Old Windows error reports", risk: "safe", note: null, needs_admin: false },
      { id: "windows.inet_cache", name: "Windows internet cache", description: "Cached web content", risk: "safe", note: null, needs_admin: false },
      { id: "office.file_cache", name: "Microsoft Office file cache", description: "Local copies of cloud documents", risk: "ask", note: "Unsaved edits in an open Office file are lost. Close Office first.", needs_admin: false },
    ],
    inbox_list: inbox,
    approvals_list: approvals,
    approval_decide: { freed_bytes: 1.6 * GB, deleted_files: 8348, ledger_id: 8, outcomes: [] },
    ai_status: aiStatus,
    ai_providers: [
      { id: "openai", name: "OpenAI", base_url: "https://api.openai.com/v1", needs_key: true, key_url: "https://platform.openai.com/api-keys", default_model: "gpt-4o-mini", note: "Paid. Strong tool calling.", local: false },
      { id: "gemini", name: "Google Gemini", base_url: "https://generativelanguage.googleapis.com/v1beta/openai", needs_key: true, key_url: "https://aistudio.google.com/apikey", default_model: "gemini-2.5-flash", note: "Free tier available. Tool calling.", local: false },
      { id: "ollama", name: "Ollama (on this PC)", base_url: "http://localhost:11434/v1", needs_key: false, key_url: "https://ollama.com/download", default_model: "qwen3:4b", note: "Runs your own models locally.", local: true },
      { id: "custom", name: "Custom (OpenAI-compatible)", base_url: "", needs_key: false, key_url: "", default_model: "", note: "Any server with an OpenAI-compatible /v1 API.", local: false },
    ],
    ai_api_models: ["gemini-2.5-flash", "gemini-2.5-pro"],
    ai_api_test: "OK",
    ai_apply: "Done",
    efficiency_mode: 7,
    boost_plan: { ram_used: 6.9 * GB, ram_total: 8 * GB, cpu_percent: 41, gpu_percent: 37, foreground: "chrome", can_purge_standby: false, on_battery: false, protected: ["Discord", "Spotify"],
      apps: [["Teams", 1.1 * GB, 6.2, 0], ["Code", 820 * MB, 1.1, 0], ["Spotify", 340 * MB, 0.6, 0], ["Discord", 410 * MB, 2.4, 4.8], ["OneDrive", 120 * MB, 3.9, 0], ["steamwebhelper", 380 * MB, 1.2, 6.1]].map(([name, m, c, g]) => ({ name, pids: [1, 2], memory_bytes: m, cpu_percent: c, gpu_percent: g })) },
    boost_apply: { ram_before: 6.9 * GB, ram_after: 5.6 * GB, trimmed: 31, standby_purged: false, eco: ["Teams", "Discord", "OneDrive"], power_plan: "High performance", previous_plan: "381b4222-f694-41f0-9685-ff5bb260df2e", errors: [], ledger_id: 9 },
    boost_restore: true,
    duplicates_find: { root: "C:\\Users\\amit", wasted_bytes: 3.2 * GB, scanned_files: 18211, complete: true, duration_ms: 9100,
      groups: [["wedding-4k.mp4", 2.1 * GB], ["setup.exe", 640 * MB], ["IMG_2041.jpg", 6 * MB]].map(([n, b]) => ({ bytes: Number(b), files: ["Videos", "Downloads\\old", "Desktop"].slice(0, n === "setup.exe" ? 3 : 2).map((d, i) => ({ path: `C:\\Users\\amit\\${d}\\${n}`, bytes: Number(b), files: 1, modified: 1700000000 + i * 86400 * 30 })) })) },
    apps_list: [["Google Chrome", "Google LLC", 620], ["Spotify", "Spotify AB", 410], ["Zoom Workplace", "Zoom", 280], ["7-Zip 23.01 (x64)", "Igor Pavlov", 6], ["Steam", "Valve", 1200]].map(([name, publisher, mb], i) => ({ id: `m:64:${i}`, name: String(name), publisher: String(publisher), version: "1.0", size_bytes: Number(mb) * MB, install_date: "20250102", location: null, for_all_users: i % 2 === 0 })),
    app_updates: [{ name: "Mozilla Firefox", id: "Mozilla.Firefox", current: "120.0", available: "121.0" }, { name: "7-Zip", id: "7zip.7zip", current: "22.01", available: "23.01" }],
    app_leftovers: [{ path: "C:\\Users\\amit\\AppData\\Roaming\\Zoom", bytes: 48 * MB, files: 120, partial: false }],
    app_leftovers_remove: 1,
    settings_export: JSON.stringify(settings, null, 2),
    take_pending_page: null,
    bug_report: "Sweeplark 1.4.1\nWindows: Windows 11 Home\n\nWhat happened:\n",
    tweaks_list: [
      ["perf.background_apps", "Stop apps running in the background", "performance", "ask", true, false, null, false],
      ["perf.multimedia_scheduler", "Optimize the multimedia scheduler", "performance", "safe", true, false, "reboot", true],
      ["perf.startup_delay", "Remove the startup app delay", "performance", "safe", true, false, null, true],
      ["gaming.game_mode", "Game Mode", "gaming", "safe", true, true, null, true],
      ["gaming.game_dvr", "Turn off Game Bar recording", "gaming", "safe", true, false, null, false],
      ["gaming.hags", "Hardware-accelerated GPU scheduling", "gaming", "ask", false, true, "reboot", true],
      ["privacy.telemetry", "Turn off telemetry", "privacy", "ask", true, false, "reboot", true],
      ["privacy.advertising", "Turn off ads and suggestions", "privacy", "safe", true, false, null, false],
      ["ai.recall", "Turn off Recall", "ai", "safe", true, false, null, false],
      ["ai.copilot", "Turn off Windows Copilot", "ai", "safe", true, false, "explorer", false],
      ["power.fast_startup_off", "Turn off Fast Startup", "power", "safe", true, false, "reboot", false],
      ["explorer.file_extensions", "Show file extensions", "explorer", "safe", true, true, "explorer", false],
      ["taskbar.end_task", "'End task' in taskbar right-click", "taskbar", "safe", true, true, null, true],
    ].map(([id, name, category, risk, recommended, setting, restart, applied]) => ({ id, name, description: "Example description for the browser preview.", category, risk, recommended, setting, restart, note: null, source: null, needs_admin: String(id).startsWith("privacy") || String(id).startsWith("power"), available: true, applied, can_undo: applied })),
    live_stats: { cpu_percent: 18 + Math.random() * 30, per_core: Array.from({ length: 8 }, () => Math.random() * 70), cpu_mhz: 2800, cpu_temp: 58, board_temp: 41, ram_used: 6.9 * GB, ram_total: 8 * GB, swap_used: 1.2 * GB, swap_total: 4 * GB, gpu_name: "NVIDIA GeForce RTX 3060", gpu_percent: 10 + Math.random() * 40, gpu_temp: 54 + Math.random() * 5, vram_used: 2.1 * GB, vram_total: 12 * GB, net_down_bps: Math.random() * 3 * MB, net_up_bps: Math.random() * 300 * 1024, disk_read_bps: Math.random() * 20 * MB, disk_write_bps: Math.random() * 5 * MB, processes: 214 },
    process_list: health.top_memory.map((a) => ({ name: a.name, pids: Array.from({ length: a.processes }, (_, i) => 1000 + i), cpu_percent: a.cpu_percent, memory_bytes: a.memory_bytes, system: a.system })),
    storage_analyze: { root: "C:\\Users\\amit", total_bytes: 88 * GB, total_files: 214332, complete: true, duration_ms: 6100,
      folders: [["Videos", 31], ["Downloads", 22], ["AppData", 18], ["Pictures", 9], ["Documents", 5], ["Desktop", 2]].map(([n, g]) => ({ path: `C:\\Users\\amit\\${n}`, bytes: Number(g) * GB, files: 1000 })),
      big_files: [["Videos\\wedding-4k.mp4", 7.4], ["Downloads\\ubuntu-24.04.iso", 5.8], ["Downloads\\GTA-setup.exe", 3.1], ["Videos\\trip.mov", 2.2]].map(([n, g]) => ({ path: `C:\\Users\\amit\\${n}`, bytes: Number(g) * GB, files: 1 })),
      by_kind: [["video", 38 * GB], ["temp / cache", 14 * GB], ["archive", 11 * GB], ["installer", 8 * GB], ["photo", 7 * GB], ["document", 4 * GB], ["other", 6 * GB]] },
    hardware_info: { items: [["Windows", "Windows 11 Home 24H2"], ["Processor", "Intel Core i5-1135G7 (8 threads)"], ["Memory", "8.0 GB"], ["RAM sticks", "4.0 GB @ 3200 MT/s + 4.0 GB @ 3200 MT/s"], ["Graphics", "NVIDIA GeForce RTX 3060 · 12.0 GB"], ["Motherboard", "ASUSTeK PRIME B560M-A"], ["Drive C:", "SSD 237 GB · NTFS"]] },
    power_plans: [{ guid: "381b4222-f694-41f0-9685-ff5bb260df2e", name: "Balanced", active: true }, { guid: "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c", name: "High performance", active: false }],
    update_check: { version: "1.5.0", notes: "• Faster scans\n• New cleaners for WhatsApp Desktop and Zoom\n• Smaller installer", published_at: iso(60 * 5), page_url: "https://github.com/KartikLangwan/sweeplark/releases", setup_url: "x", setup_size: 4.1 * MB, setup_sha256: "x" },
  };
  if (cmd === "settings_set") { settings = { ...(args.settings as Settings), rev: (args.settings as Settings).rev + 1 }; return settings as T; }
  if (cmd === "startup_set") {
    const it = startup.find((s) => s.id === args.id);
    if (it) it.enabled = args.enabled as boolean;
  }
  return (table[cmd] ?? null) as T;
}

export async function mockChat(question: string, onEvent: (e: ChatEvent) => void): Promise<AssistantReply> {
  onEvent({ event: "status", data: "PC ki jaankari dekh raha hoon…" });
  await wait(500);
  const text = question.toLowerCase().includes("kaun")
    ? "Main Sweeplark hoon, aapke PC ka offline assistant. Main PC ki sehat dekhta hoon aur safai ki salah deta hoon; aapki ijazat ke bina kuch nahi karta."
    : "Aapka PC sabse zyada RAM ki wajah se dheema hai: RAM 86% bhari hai aur chrome akela 2.4 GB le raha hai.\n- Jo tabs kaam mein nahi hain unhe band karein.\n- Startup mein Spotify aur Discord band karna safe hai.\n- 9 din se restart nahi hua; aaj ek baar restart karein.";
  for (const w of text.split(/(?<= )/)) {
    onEvent({ event: "token", data: w });
    await wait(18);
  }
  return { text, source: "model", key_points: findings.slice(0, 3), tools: ["specs", "performance", "problems"],
    actions: [{ kind: "close_apps", apps: ["chrome", "Teams"] }, { kind: "review_startup" }], model: "Granite 4.0 H Tiny (MoE)",
    proposals: [
      { action: { kind: "boost" }, title: "Run Boost (free RAM, calm background apps)", why: "RAM is 86% full", risk: "safe", preselected: true },
      { action: { kind: "disable_startup", id: "run:spotify" }, title: "Stop Spotify starting with Windows", why: "Not needed at start", risk: "safe", preselected: true },
      { action: { kind: "end_app", name: "chrome" }, title: "End chrome (unsaved work in it is lost)", why: "Uses 2.4 GB", risk: "ask", preselected: false },
    ] };
}
