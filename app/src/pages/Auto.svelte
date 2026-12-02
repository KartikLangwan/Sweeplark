<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Toggle from "../components/Toggle.svelte";
  import { api } from "../lib/api";
  import { ago, bytes } from "../lib/format";
  import { go, saveSettings, t, toast, ui } from "../lib/state.svelte";
  import type { AiStatus, AutoSettings, AutoStatus, CleanConditions, CleanLimits, CleanSchedule, CleanerInfo, Settings, Tier } from "../lib/types";

  let status = $state<AutoStatus | null>(null);
  let catalog = $state<CleanerInfo[]>([]);
  let loadFailed = $state(false);
  let ai = $state<AiStatus | null>(null);
  const TIER: Record<Tier, string> = { lite: "Lite", balanced: "Balanced", power: "High" };
  const installed = $derived(ai ? ai.models.filter((m) => m.installed) : []);
  let running = $state(false);
  const a = $derived(ui.settings?.auto ?? null);

  const INTERVALS = [5, 10, 15, 30, 60, 120, 360];
  const intervals = $derived(a && !INTERVALS.includes(a.interval_minutes) ? [...INTERVALS, a.interval_minutes].sort((x, y) => x - y) : INTERVALS);
  function every(m: number): string {
    if (m < 60) return t(`${m} minutes`, `${m} minute`);
    const h = m / 60;
    return Number.isInteger(h) ? t(`${h} ${h === 1 ? "hour" : "hours"}`, `${h} ghanta`) : t(`${m} minutes`, `${m} minute`);
  }


  // Mirrors `clean_schedule::preset` in the core: a preset only fills the fields below.
  const ALL_DAYS = [0, 1, 2, 3, 4, 5, 6];
  const PRESETS: Record<string, { sched: CleanSchedule; cond: CleanConditions }> = {
    light: { sched: { mode: "daily", every_hours: 24, time: "13:00", weekdays: ALL_DAYS }, cond: { only_idle_minutes: 3, skip_on_battery: false, skip_when_fullscreen: true, run_missed_on_start: true, disk_low_percent: 10 } },
    balanced: { sched: { mode: "interval", every_hours: 6, time: "13:00", weekdays: ALL_DAYS }, cond: { only_idle_minutes: 3, skip_on_battery: false, skip_when_fullscreen: true, run_missed_on_start: true, disk_low_percent: 10 } },
    deep: { sched: { mode: "interval", every_hours: 1, time: "13:00", weekdays: ALL_DAYS }, cond: { only_idle_minutes: 5, skip_on_battery: false, skip_when_fullscreen: true, run_missed_on_start: true, disk_low_percent: 15 } },
  };
  const PRESET_NAMES: Record<string, [string, string]> = { light: ["Light · daily", "Halka · roz"], balanced: ["Balanced · every 6 hours", "Balanced · har 6 ghante"], deep: ["Deep · every hour", "Deep · har ghante"] };
  const HOURS = [1, 2, 3, 6, 12, 24, 48, 72, 168];
  const DAYS: [string, string][] = [["Mon", "Som"], ["Tue", "Mangal"], ["Wed", "Budh"], ["Thu", "Guru"], ["Fri", "Shukra"], ["Sat", "Shani"], ["Sun", "Ravi"]];
  const hours = $derived(a && !HOURS.includes(a.clean_schedule.every_hours) ? [...HOURS, a.clean_schedule.every_hours].sort((x, y) => x - y) : HOURS);
  function hoursLabel(h: number): string {
    if (h % 24 === 0) { const d = h / 24; return t(`${d} ${d === 1 ? "day" : "days"}`, `${d} din`); }
    return t(`${h} ${h === 1 ? "hour" : "hours"}`, `${h} ghante`);
  }
  const activePreset = $derived.by(() => {
    if (!a) return "";
    for (const [name, p] of Object.entries(PRESETS)) {
      if (p.sched.mode === a.clean_schedule.mode && p.sched.every_hours === a.clean_schedule.every_hours && JSON.stringify(p.cond) === JSON.stringify(a.clean_conditions)) return name;
    }
    return "";
  });
  function applyPreset(name: string) { const p = PRESETS[name]; set({ clean_schedule: { ...p.sched, time: a?.clean_schedule.time ?? p.sched.time }, clean_conditions: { ...p.cond } }); }
  function setSched(patch: Partial<CleanSchedule>) { if (a) set({ clean_schedule: { ...a.clean_schedule, ...patch } }); }
  function setCond(patch: Partial<CleanConditions>) { if (a) set({ clean_conditions: { ...a.clean_conditions, ...patch } }); }
  function setLimits(patch: Partial<CleanLimits>) { if (a) set({ clean_limits: { ...a.clean_limits, ...patch } }); }
  function num(e: Event, min: number, max: number): number {
    const v = Math.round(Number((e.target as HTMLInputElement).value));
    return Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : min;
  }
  function toggleDay(d: number) {
    if (!a) return;
    const on = a.clean_schedule.weekdays.includes(d);
    const next = on ? a.clean_schedule.weekdays.filter((x) => x !== d) : [...a.clean_schedule.weekdays, d].sort();
    if (next.length > 0) setSched({ weekdays: next }); // at least one day stays picked
  }
  function toggleExtra(id: string, on: boolean) {
    if (!a) return;
    set({ extra_cleaners: on ? [...a.extra_cleaners.filter((c) => c !== id), id] : a.extra_cleaners.filter((c) => c !== id) });
  }
  const safeList = $derived(catalog.filter((c) => c.risk === "safe"));
  const askList = $derived(catalog.filter((c) => c.risk === "ask"));
  const skipText = $derived.by(() => {
    switch (status?.clean_skip) {
      case "not_idle": return t("Waiting: the PC is in use.", "Intezaar: PC use mein hai.");
      case "on_battery": return t("Waiting: running on battery.", "Intezaar: battery par chal raha hai.");
      case "fullscreen": return t("Waiting: a fullscreen app is open.", "Intezaar: fullscreen app khuli hai.");
      default: return "";
    }
  });

  async function refresh() {
    try { status = await api.autoStatus(); } catch { /* keeps the last values */ }
  }
  onMount(() => {
    refresh();
    api.aiStatus().then((x) => (ai = x)).catch(() => {});
    api.cleanerCatalog().then((c) => (catalog = c)).catch(() => (loadFailed = true));
    const id = setInterval(refresh, 5000);
    return () => clearInterval(id);
  });

  async function set(patch: Partial<AutoSettings>) {
    if (!ui.settings) return;
    const s: Settings = { ...($state.snapshot(ui.settings) as Settings), auto: { ...($state.snapshot(ui.settings.auto) as AutoSettings), ...patch } };
    try { await saveSettings(s); refresh(); } catch (e) { toast(e instanceof Error ? e.message : String(e), "warn"); }
  }
  function toggleCleaner(id: string, on: boolean) {
    if (!a) return;
    set({ cleaners: on ? [...a.cleaners.filter((c) => c !== id), id] : a.cleaners.filter((c) => c !== id) });
  }
  async function runNow() {
    running = true;
    try { status = await api.autoRunNow(); toast(t("Check finished", "Check poora hua")); }
    catch (e) { toast(String(e), "warn"); }
    finally { running = false; }
  }
  const next = $derived.by(() => {
    const n = status?.next_in_secs;
    if (n == null) return "";
    if (n < 60) return t("in under a minute", "ek minute se kam mein");
    return t(`in ${Math.ceil(n / 60)} min`, `${Math.ceil(n / 60)} min mein`);
  });
</script>

<header class="head">
  <div>
    <h1>{t("Auto", "Auto")}</h1>
    <p class="muted">{t("Set it once. Sweeplark then keeps RAM and junk under control in the background.", "Ek baar set karein. Baaki Sweeplark background mein RAM aur kachra sambhalta rahega.")}</p>
  </div>
</header>

{#if !a}
  <div class="row"><div class="spin"></div><span class="muted">{t("Loading…", "Load ho raha hai…")}</span></div>
{:else}
  <section class="card master" class:on={a.enabled}>
    <span class="big-ic"><Icon name="restart" size={26} /></span>
    <div class="grow">
      <h2>{a.enabled ? t("Auto is on", "Auto chalu hai") : t("Auto is off", "Auto band hai")}</h2>
      <p class="muted">
        {#if a.enabled}
          {t(`Checks every ${every(a.interval_minutes)}${next ? ", next " + next : ""}.`, `Har ${every(a.interval_minutes)} mein check${next ? ", agla " + next : ""}.`)}
        {:else}{t("Turn it on and choose what it may do below.", "Chalu karein aur neeche chunein ki yeh kya kar sakta hai.")}{/if}
      </p>
    </div>
    <Toggle controlled checked={a.enabled} onchange={(v) => set({ enabled: v })} label={t("Auto", "Auto")} />
  </section>

  <section class="card sec" class:dim={!a.enabled}>
    <div class="card-title"><Icon name="clock" /><h2>{t("RAM and CPU checks", "RAM aur CPU ke check")}</h2></div>
    <div class="setting"><div><strong>{t("Check every", "Check karein har")}</strong><p class="muted small">{t("Each check looks at RAM (and CPU/GPU if you turned that on). Junk cleaning has its own schedule below.", "Har check RAM dekhta hai (aur CPU/GPU, agar chalu ho). Kachra saaf karne ka apna schedule neeche hai.")}</p></div>
      <select value={a.interval_minutes} onchange={(e) => set({ interval_minutes: Number((e.target as HTMLSelectElement).value) })} aria-label={t("Check every", "Check karein har")}>
        {#each intervals as m}<option value={m}>{every(m)}</option>{/each}
      </select></div>
  </section>

  <section class="card sec" class:dim={!a.enabled}>
    <div class="card-title"><Icon name="ram" /><h2>{t("Free RAM", "RAM khaali karein")}</h2></div>
    <div class="setting"><div><strong>{t("Free RAM when it is high", "RAM zyada ho toh khaali karein")}</strong><p class="muted small">{t("Background apps give back memory they are not using. The app you are using is left alone.", "Background apps wo memory lautati hain jo kaam nahi aa rahi. Jo app aap use kar rahe hain use nahi chhuta.")}</p></div>
      <Toggle controlled checked={a.free_ram} onchange={(v) => set({ free_ram: v })} label={t("Free RAM when it is high", "RAM zyada ho toh khaali karein")} /></div>
    {#if a.free_ram}
      <div class="setting"><div><strong>{t("Also empty Windows' standby memory", "Windows ki standby memory bhi khaali karein")}</strong><p class="muted small">{t("Cached memory Windows keeps for speed. Needs administrator; without it this does nothing.", "Windows jo cache memory speed ke liye rakhta hai. Admin chahiye; bina admin ke kuch nahi karta.")}{#if !ui.info?.is_admin} <b>{t("Not running as administrator now.", "Abhi admin mode mein nahi.")}</b>{/if}</p></div>
        <Toggle controlled checked={a.purge_standby} onchange={(v) => set({ purge_standby: v })} label={t("Also empty Windows' standby memory", "Windows ki standby memory bhi khaali karein")} /></div>
      <div class="setting"><div><strong>{t("RAM limit", "RAM ki seema")}</strong><p class="muted small">{t(`Acts when RAM use is ${a.ram_limit_percent}% or more.`, `RAM ${a.ram_limit_percent}% ya usse zyada ho toh kaam shuru.`)}</p></div>
        <div class="row"><input type="range" min="60" max="95" step="1" value={a.ram_limit_percent} onchange={(e) => set({ ram_limit_percent: Number((e.target as HTMLInputElement).value) })} aria-label={t("RAM limit", "RAM ki seema")} /><span class="num pct">{a.ram_limit_percent}%</span></div></div>
    {/if}
  </section>

  <section class="card sec" class:dim={!a.enabled}>
    <div class="card-title"><Icon name="broom" /><h2>{t("Auto-clean: when and what", "Auto-clean: kab aur kya")}</h2></div>
    <div class="setting"><div><strong>{t("Clean junk automatically", "Kachra apne aap saaf karein")}</strong><p class="muted small">{t("Files that look like your own (documents, photos) are never removed, and browsing data is never touched.", "Aapki apni jaisi files (documents, photos) kabhi nahi hatati, aur browsing data ko haath nahi lagati.")}</p></div>
      <Toggle controlled checked={a.clean_junk} onchange={(v) => set({ clean_junk: v })} label={t("Clean junk automatically", "Kachra apne aap saaf karein")} /></div>
    {#if a.clean_junk}
      <div class="chips" role="group" aria-label={t("Presets", "Presets")}>
        {#each Object.keys(PRESETS) as name}
          <button class="chip" class:active={activePreset === name} onclick={() => applyPreset(name)}>{t(PRESET_NAMES[name][0], PRESET_NAMES[name][1])}</button>
        {/each}
        {#if !activePreset}<span class="muted small">{t("Custom", "Custom")}</span>{/if}
      </div>
      <div class="setting"><div><strong>{t("Clean", "Saaf karein")}</strong><p class="muted small">{t("Every few hours, once a day, or on the days you pick.", "Har kuch ghante, roz ek baar, ya aapke chune dinon par.")}</p></div>
        <select value={a.clean_schedule.mode} onchange={(e) => setSched({ mode: (e.target as HTMLSelectElement).value as CleanSchedule["mode"] })} aria-label={t("Schedule", "Schedule")}>
          <option value="interval">{t("Every few hours", "Har kuch ghante")}</option>
          <option value="daily">{t("Every day at a time", "Roz ek samay par")}</option>
          <option value="weekly">{t("On chosen days", "Chune hue dinon par")}</option>
        </select></div>
      {#if a.clean_schedule.mode === "interval"}
        <div class="setting"><div><strong>{t("Every", "Har")}</strong></div>
          <select value={a.clean_schedule.every_hours} onchange={(e) => setSched({ every_hours: Number((e.target as HTMLSelectElement).value) })} aria-label={t("Hours between cleans", "Safai ke beech ghante")}>
            {#each hours as h}<option value={h}>{hoursLabel(h)}</option>{/each}
          </select></div>
      {:else}
        <div class="setting"><div><strong>{t("At", "Samay")}</strong></div>
          <input type="time" value={a.clean_schedule.time} onchange={(e) => { const v = (e.target as HTMLInputElement).value; if (v) setSched({ time: v }); }} aria-label={t("Time", "Samay")} /></div>
      {/if}
      {#if a.clean_schedule.mode === "weekly"}
        <div class="setting"><div><strong>{t("On these days", "In dinon par")}</strong></div>
          <div class="chips" role="group" aria-label={t("Days", "Din")}>
            {#each DAYS as d, i}<button class="chip" class:active={a.clean_schedule.weekdays.includes(i)} aria-pressed={a.clean_schedule.weekdays.includes(i)} onclick={() => toggleDay(i)}>{t(d[0], d[1])}</button>{/each}
          </div></div>
      {/if}
      <p class="muted small status-line">
        {#if status?.last_clean_at}{t("Last clean", "Aakhri safai")}: {ago(status.last_clean_at)}.{:else}{t("Not cleaned yet.", "Abhi tak safai nahi hui.")}{/if}
        {#if skipText} {skipText}{/if}
      </p>

      <div class="subhead">{t("Only when", "Sirf tab jab")}</div>
      <div class="setting"><div><strong>{t("The PC has been idle", "PC kuch der se khaali hai")}</strong><p class="muted small">{a.clean_conditions.only_idle_minutes > 0 ? t(`Waits until nobody used the PC for ${a.clean_conditions.only_idle_minutes} min.`, `${a.clean_conditions.only_idle_minutes} min tak PC use na ho, tab tak ruka rehta hai.`) : t("Off: cleans even while you work.", "Band: aap kaam karte hue bhi saaf karega.")}</p></div>
        <div class="row"><input type="number" class="small-num" min="0" max="240" value={a.clean_conditions.only_idle_minutes} onchange={(e) => setCond({ only_idle_minutes: num(e, 0, 240) })} aria-label={t("Idle minutes", "Idle minute")} /><span class="muted small">{t("min (0 = off)", "min (0 = band)")}</span></div></div>
      <div class="setting"><div><strong>{t("Not on battery", "Battery par nahi")}</strong></div>
        <Toggle controlled checked={a.clean_conditions.skip_on_battery} onchange={(v) => setCond({ skip_on_battery: v })} label={t("Not on battery", "Battery par nahi")} /></div>
      <div class="setting"><div><strong>{t("Not during fullscreen apps", "Fullscreen app ke dauraan nahi")}</strong><p class="muted small">{t("Games, videos and presentations are left alone.", "Games, videos aur presentations ko disturb nahi karta.")}</p></div>
        <Toggle controlled checked={a.clean_conditions.skip_when_fullscreen} onchange={(v) => setCond({ skip_when_fullscreen: v })} label={t("Not during fullscreen apps", "Fullscreen app ke dauraan nahi")} /></div>
      <div class="setting"><div><strong>{t("Catch up if the PC was off", "PC band tha toh baad mein kar lein")}</strong></div>
        <Toggle controlled checked={a.clean_conditions.run_missed_on_start} onchange={(v) => setCond({ run_missed_on_start: v })} label={t("Catch up if the PC was off", "PC band tha toh baad mein kar lein")} /></div>
      <div class="setting"><div><strong>{t("Also when the system drive is nearly full", "System drive lagbhag full ho tab bhi")}</strong><p class="muted small">{a.clean_conditions.disk_low_percent > 0 ? t(`Cleans when less than ${a.clean_conditions.disk_low_percent}% is free (at most once an hour).`, `${a.clean_conditions.disk_low_percent}% se kam khaali ho toh saaf karta hai (ghante mein ek baar se zyada nahi).`) : t("Off.", "Band.")}</p></div>
        <div class="row"><input type="number" class="small-num" min="0" max="50" value={a.clean_conditions.disk_low_percent} onchange={(e) => setCond({ disk_low_percent: num(e, 0, 50) })} aria-label={t("Free space percent", "Khaali jagah percent")} /><span class="muted small">% (0 = {t("off", "band")})</span></div></div>

      <div class="subhead">{t("Limits", "Seema")}</div>
      <div class="setting"><div><strong>{t("Preview only", "Sirf preview")}</strong><p class="muted small">{t("Looks and tells you what it found. Deletes nothing.", "Dekhta hai aur batata hai kya mila. Kuch delete nahi karta.")}</p></div>
        <Toggle controlled checked={a.clean_limits.preview_only} onchange={(v) => setLimits({ preview_only: v })} label={t("Preview only", "Sirf preview")} /></div>
      <div class="setting"><div><strong>{t("Most to clean per run", "Ek baar mein zyada se zyada")}</strong><p class="muted small">{t("Smallest items go first. 0 = no limit.", "Chhoti cheezein pehle. 0 = koi seema nahi.")}</p></div>
        <div class="row"><input type="number" class="small-num" min="0" max="1000" value={a.clean_limits.max_gb_per_run} onchange={(e) => setLimits({ max_gb_per_run: num(e, 0, 1000) })} aria-label={t("GB per run", "GB ek baar mein")} /><span class="muted small">GB</span></div></div>
      <div class="setting"><div><strong>{t("Only files older than", "Sirf itni purani files")}</strong><p class="muted small">{t("On top of each item's own minimum age. 0 = use the item's own.", "Har item ki apni minimum umar ke upar. 0 = item ki apni.")}</p></div>
        <div class="row"><input type="number" class="small-num" min="0" max="8760" value={a.clean_limits.min_age_hours_floor} onchange={(e) => setLimits({ min_age_hours_floor: num(e, 0, 8760) })} aria-label={t("Hours", "Ghante")} /><span class="muted small">{t("hours", "ghante")}</span></div></div>

      <div class="subhead">{t("What it may clean (safe)", "Kya saaf kar sakta hai (safe)")}</div>
      <div class="list" role="group" aria-label={t("Junk Auto may clean", "Auto kya saaf kar sakta hai")}>
        {#each safeList as c}
          <label class="pick"><input type="checkbox" checked={a.cleaners.includes(c.id)} onchange={(e) => toggleCleaner(c.id, (e.target as HTMLInputElement).checked)} />
            <span><strong>{c.name}</strong><span class="muted small">{c.description}</span></span></label>
        {:else}
          <p class="muted small">{loadFailed ? t("Could not load the list.", "List load nahi hui.") : t("Loading…", "Load ho raha hai…")}</p>
        {/each}
      </div>
      {#if askList.length > 0}
        <details class="ask">
          <summary>{t(`Ask-first items (${a.extra_cleaners.length} of ${askList.length} allowed)`, `Pehle-poochho items (${askList.length} mein se ${a.extra_cleaners.length} allowed)`)}</summary>
          <p class="muted small">{t("These can slow the next start of an app or lose unsaved work. Tick one only if you accept that: it will then run without asking.", "Inse app agli baar dheere khul sakta hai ya bina save kiya kaam ja sakta hai. Sirf tab tick karein jab manzoor ho: phir yeh bina poochhe chalega.")}</p>
          <div class="list">
            {#each askList as c}
              <label class="pick warnpick"><input type="checkbox" checked={a.extra_cleaners.includes(c.id)} onchange={(e) => toggleExtra(c.id, (e.target as HTMLInputElement).checked)} />
                <span><strong>{c.name}</strong><span class="muted small">{c.description}</span>{#if c.note}<span class="small warn">{c.note}</span>{/if}{#if c.needs_admin}<span class="muted small">{t("Needs administrator.", "Admin chahiye.")}</span>{/if}</span></label>
            {/each}
          </div>
        </details>
      {/if}
    {/if}
  </section>

  <section class="card sec" class:dim={!a.enabled}>
    <div class="card-title"><Icon name="cpu" /><h2>{t("Calm busy apps (CPU and GPU)", "Bhari apps ko shaant karein (CPU aur GPU)")}</h2></div>
    <div class="setting"><div><strong>{t("Calm background apps when the CPU is busy", "CPU busy ho toh background apps shaant")}</strong><p class="muted small">{t("Uses Windows Efficiency mode on the heaviest background apps. It is recorded in History and can be undone. Apps on your never-touch list are skipped.", "Sabse bhari background apps par Windows Efficiency mode. History mein likha jata hai, undo ho sakta hai. Never-touch list wali apps chhodi jaati hain.")}</p></div>
      <Toggle controlled checked={a.eco_cpu} onchange={(v) => set({ eco_cpu: v })} label={t("Calm background apps when the CPU is busy", "CPU busy ho toh background apps shaant")} /></div>
    {#if a.eco_cpu}
      <div class="setting"><div><strong>{t("CPU limit", "CPU ki seema")}</strong><p class="muted small">{t(`Acts when CPU use averages ${a.cpu_limit_percent}% or more over a few seconds.`, `CPU kuch seconds ka average ${a.cpu_limit_percent}% ya zyada ho toh kaam shuru.`)}</p></div>
        <div class="row"><input type="range" min="50" max="99" step="1" value={a.cpu_limit_percent} onchange={(e) => set({ cpu_limit_percent: Number((e.target as HTMLInputElement).value) })} aria-label={t("CPU limit", "CPU ki seema")} /><span class="num pct">{a.cpu_limit_percent}%</span></div></div>
    {/if}
  </section>

  <section class="card sec" class:dim={!a.enabled}>
    <div class="card-title"><Icon name="pulse" /><h2>{t("Calm apps hogging the graphics card", "GPU par bojh daalne wali apps")}</h2></div>
    <div class="setting"><div><strong>{t("Calm background apps when the GPU is busy", "GPU busy ho toh background apps shaant")}</strong><p class="muted small">{t("Same Efficiency mode, for apps using the graphics card in the background. The app in front is never touched. Undoable in History.", "Wahi Efficiency mode, un apps ke liye jo background mein GPU use kar rahi hain. Saamne wali app ko nahi chhuta. History se undo.")}</p></div>
      <Toggle controlled checked={a.eco_gpu} onchange={(v) => set({ eco_gpu: v })} label={t("Calm background apps when the GPU is busy", "GPU busy ho toh background apps shaant")} /></div>
    {#if a.eco_gpu}
      <div class="setting"><div><strong>{t("GPU limit", "GPU ki seema")}</strong><p class="muted small">{t(`Acts when GPU use averages ${a.gpu_limit_percent}% or more.`, `GPU average ${a.gpu_limit_percent}% ya zyada ho toh kaam shuru.`)}</p></div>
        <div class="row"><input type="range" min="50" max="99" step="1" value={a.gpu_limit_percent} onchange={(e) => set({ gpu_limit_percent: Number((e.target as HTMLInputElement).value) })} aria-label={t("GPU limit", "GPU ki seema")} /><span class="num pct">{a.gpu_limit_percent}%</span></div></div>
    {/if}
  </section>

  <section class="card sec" class:dim={!a.enabled}>
    <div class="card-title"><Icon name="bird" /><h2>{t("AI (optional)", "AI (optional)")}</h2></div>
    <div class="setting"><div><strong>{t("Let the offline AI write the message", "Offline AI message likhe")}</strong><p class="muted small">{t("Auto works fully without AI. If you turn this on, the chosen model loads only for a moment after a cleanup, writes a short note, and unloads. It is skipped when RAM is still tight, so it never adds to the problem.", "Auto bina AI ke poora kaam karta hai. Chalu karne par chuna hua model cleanup ke baad sirf thodi der load hoke chhota note likhta hai aur unload ho jata hai. RAM tang ho toh skip, taaki bojh na bane.")}</p></div>
      <Toggle controlled checked={a.use_ai} onchange={(v) => set({ use_ai: v })} label={t("Let the offline AI write the message", "Offline AI message likhe")} /></div>
    {#if a.use_ai}
      <div class="setting"><div><strong>{t("Model for Auto", "Auto ke liye model")}</strong>
        <p class="muted small">{installed.length ? t("A small model is enough and keeps the load low.", "Chhota model kaafi hai aur bojh kam rakhta hai.") : t("No model is downloaded yet.", "Abhi koi model download nahi hai.")}</p></div>
        {#if installed.length}
          <select value={a.ai_tier ?? ""} onchange={(e) => { const v = (e.target as HTMLSelectElement).value; set({ ai_tier: v ? (v as Tier) : null }); }} aria-label={t("Model for Auto", "Auto ke liye model")}>
            <option value="">{t("Same as in AI settings", "AI settings wala")}</option>
            {#each installed as m}<option value={m.tier}>{TIER[m.tier]} · {m.name}</option>{/each}
          </select>
        {:else}
          <button class="btn small primary" onclick={() => go("ai", "ai")}>{t("Get a model", "Model lein")}</button>
        {/if}</div>
    {/if}
  </section>

  <section class="card sec">
    <div class="card-title"><Icon name="inbox" /><h2>{t("Notifications", "Notifications")}</h2></div>
    <div class="setting"><div><strong>{t("Tell me when something was freed", "Kuch khaali hone par batayein")}</strong><p class="muted small">{t("A small pop-up only when a meaningful amount was freed.", "Chhoti si pop-up, sirf jab accha khaasa freed ho.")}</p></div>
      <Toggle controlled checked={a.notify} onchange={(v) => set({ notify: v })} label={t("Tell me when something was freed", "Kuch khaali hone par batayein")} /></div>
  </section>

  <section class="card sec">
    <div class="card-title"><Icon name="history" /><h2>{t("What it did", "Isne kya kiya")}</h2><span class="spacer"></span>
      <button class="btn small" onclick={runNow} disabled={running || status?.running}>
        {#if running || status?.running}<div class="spin"></div>{:else}<Icon name="restart" size={15} />{/if}{t("Run a check now", "Abhi check karein")}</button></div>
    {#if status && status.runs > 0}
      <div class="stats">
        <div><em>{t("Last check", "Aakhri check")}</em><b>{status.last_at ? ago(status.last_at) : "–"}</b></div>
        <div><em>{t("RAM then", "Tab RAM")}</em><b class="num">{status.last_ram_percent != null ? `${Math.round(status.last_ram_percent)}%` : "–"}</b></div>
        <div><em>{t("RAM freed (total)", "RAM khaali (kul)")}</em><b class="num">{bytes(status.total_ram_freed)}</b></div>
        <div><em>{t("Junk cleaned (total)", "Kachra saaf (kul)")}</em><b class="num">{bytes(status.total_junk_freed)}</b></div>
        <div><em>{t("Apps calmed (last check)", "Shaant apps (aakhri check)")}</em><b class="num">{status.last_eco_apps}</b></div>
      </div>
      {#if status.last_preview_bytes > 0}<p class="muted small">{t(`Last preview: ${bytes(status.last_preview_bytes)} could be cleaned (nothing was deleted).`, `Aakhri preview: ${bytes(status.last_preview_bytes)} saaf ho sakta tha (kuch delete nahi hua).`)}</p>{/if}
      {#if status.last_error}<p class="small warn">{status.last_error}</p>{/if}
      <p class="muted small">{t("Each time Auto does something, it leaves a message in Messages. Cleanups are listed in History. Counts restart when the app restarts.", "Safai History mein dikhti hai, jahan ho sake wapas bhi ho sakti hai. App dobara chalne par ginti shuru se.")}</p>
    {:else}
      <p class="muted small">{t("Nothing yet. Press “Run a check now” to try it.", "Abhi kuch nahi. Try karne ke liye “Abhi check karein” dabayein.")}</p>
    {/if}
  </section>
{/if}

<style>
  .head { margin-bottom: 18px; }
  .master { display: flex; align-items: center; gap: 16px; margin-bottom: 16px; }
  .master.on { border-color: var(--teal); box-shadow: 0 0 0 3px var(--teal-soft); }
  .big-ic { display: grid; place-items: center; width: 50px; height: 50px; border-radius: 16px; background: var(--teal-soft); color: var(--teal-text); flex: none; }
  .grow { flex: 1; min-width: 0; }
  .sec { margin-bottom: 16px; }
  .sec.dim { opacity: .6; }
  .setting { display: flex; align-items: center; justify-content: space-between; gap: 24px; padding: 14px 0; border-top: 1px solid var(--line); }
  .card-title + .setting { border-top: 0; padding-top: 6px; }
  .setting > div:first-child { flex: 1; min-width: 0; max-width: 600px; display: flex; flex-direction: column; gap: 2px; }
  .setting > :not(:first-child) { flex: none; }
  .pct { width: 44px; text-align: right; }
  .list { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 8px; padding-top: 12px; border-top: 1px solid var(--line); }
  .pick { display: flex; gap: 10px; align-items: flex-start; padding: 10px 12px; border: 1px solid var(--line); border-radius: 12px; background: var(--surface-2); cursor: pointer; }
  .pick span { display: flex; flex-direction: column; gap: 2px; }
  .stats { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 12px; margin: 8px 0 12px; }
  .stats div { display: flex; flex-direction: column; gap: 2px; padding: 12px; border-radius: 12px; background: var(--surface-2); }
  .stats em { font-style: normal; font-size: 12px; color: var(--slate); }
  .stats b { font-size: 17px; }
  .warn { color: var(--amber-text); }
  .chips { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; padding: 8px 0 12px; }
  .chip { padding: 6px 12px; border-radius: 999px; border: 1px solid var(--line); background: var(--surface-2); cursor: pointer; font: inherit; }
  .chip.active { border-color: var(--teal); background: var(--teal-soft); color: var(--teal-text); }
  .subhead { margin: 16px 0 2px; font-weight: 600; font-size: 13px; color: var(--slate); text-transform: uppercase; letter-spacing: .04em; }
  .small-num { width: 76px; }
  .status-line { padding: 4px 0 10px; }
  .ask { margin-top: 14px; padding-top: 12px; border-top: 1px solid var(--line); }
  .ask summary { cursor: pointer; font-weight: 600; }
  .warnpick { border-color: var(--amber-text); }
</style>
