<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Toggle from "../components/Toggle.svelte";
  import { api } from "../lib/api";
  import { ago, bytes } from "../lib/format";
  import { go, saveSettings, t, toast, ui } from "../lib/state.svelte";
  import type { AiStatus, AutoSettings, AutoStatus, CleanerInfo, Settings, Tier } from "../lib/types";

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
    <div class="card-title"><Icon name="clock" /><h2>{t("How often", "Kitni baar")}</h2></div>
    <div class="setting"><div><strong>{t("Check every", "Check karein har")}</strong><p class="muted small">{t("Each check looks at RAM and cleans the junk you picked below.", "Har check RAM dekhta hai aur neeche chuna kachra saaf karta hai.")}</p></div>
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
    <div class="card-title"><Icon name="broom" /><h2>{t("Clean junk", "Kachra saaf")}</h2></div>
    <div class="setting"><div><strong>{t("Clean the safe junk below", "Neeche ka safe kachra saaf karein")}</strong><p class="muted small">{t("Only items marked Safe. Files that look like your own (documents, photos) are never removed.", "Sirf Safe items. Aapki apni jaisi files (documents, photos) kabhi nahi hatati.")}</p></div>
      <Toggle controlled checked={a.clean_junk} onchange={(v) => set({ clean_junk: v })} label={t("Clean the safe junk below", "Neeche ka safe kachra saaf karein")} /></div>
    {#if a.clean_junk}
      <div class="list" role="group" aria-label={t("Junk Auto may clean", "Auto kya saaf kar sakta hai")}>
        {#each catalog as c}
          <label class="pick"><input type="checkbox" checked={a.cleaners.includes(c.id)} onchange={(e) => toggleCleaner(c.id, (e.target as HTMLInputElement).checked)} />
            <span><strong>{c.name}</strong><span class="muted small">{c.description}</span></span></label>
        {:else}
          <p class="muted small">{loadFailed ? t("Could not load the list.", "List load nahi hui.") : t("Loading…", "Load ho raha hai…")}</p>
        {/each}
      </div>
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
</style>
