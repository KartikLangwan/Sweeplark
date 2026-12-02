<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Ring from "../components/Ring.svelte";
  import Modal from "../components/Modal.svelte";
  import FindingCard from "../components/FindingCard.svelte";
  import { api } from "../lib/api";
  import { bytes, pct, uptime } from "../lib/format";
  import { go, toast, ui, t } from "../lib/state.svelte";
  import type { Health, Message, OptimizeChoice, OptimizeProfile } from "../lib/types";
  import { jobs, results, runJob } from "../lib/jobs.svelte";
  import { tipAt } from "../lib/tips";

  let health = $state<Health | null>(null);
  // Kept in the shared store: One-Click keeps going when you open another page.
  const plan = $derived(results.plan);
  const report = $derived(results.optimized);
  const phase = $derived(results.homePhase);
  let latest = $state<Message | null>(null);
  let showPlan = $state(false);
  let tipN = $state(Math.floor(Math.random() * 40));
  const quick = $derived([
    { page: "boost" as const, icon: "rocket" as const, title: t("Boost", "Boost"), desc: t("Calm down heavy apps when RAM runs low", "RAM kam ho to bhari apps ko shant karein") },
    { page: "clean" as const, icon: "broom" as const, title: t("Clean", "Safai"), desc: t("Remove junk, caches and temp files", "Junk, cache aur temp files hatayein") },
    { page: "optimizer" as const, icon: "sparkle" as const, title: t("Optimizer", "Optimizer"), desc: t("Tune startup and Windows settings", "Startup aur Windows settings sudharein") },
    { page: "storage" as const, icon: "disk" as const, title: t("Storage", "Storage"), desc: t("See what fills your drives", "Dekhein drive mein kya bhara hai") },
    { page: "apps" as const, icon: "apps" as const, title: t("Apps", "Apps"), desc: t("Manage installed apps and updates", "Installed apps aur updates sambhalein") },
    { page: "assistant" as const, icon: "chat" as const, title: t("Assistant", "Assistant"), desc: t("Ask why your PC feels slow", "Poochein PC slow kyun hai") },
  ]);

  onMount(() => {
    // The first health snapshot has no CPU baseline yet: replace its CPU/RAM with the live (Task Manager-style) numbers right away.
    api.health(true).then(async (h) => {
      health = h;
      try { const l = await api.live(); health = { ...h, memory_used: l.ram_used, memory_total: l.ram_total, cpu_percent: l.cpu_percent }; } catch { /* keep the snapshot */ }
    });
    api.inbox().then((b) => (latest = b.messages.find((m) => m.kind === "daily" || m.kind === "weekly") ?? null));
    const tips = setInterval(() => (tipN += 1), 6000);
    // Light refresh: the shared live monitor, not a full health snapshot.
    const t = setInterval(() => api.live().then((l) => { if (health) health = { ...health, memory_used: l.ram_used, memory_total: l.ram_total, cpu_percent: l.cpu_percent }; }).catch(() => {}), 5000);
    return () => { clearInterval(t); clearInterval(tips); };
  });

  const ram = $derived(health ? (health.memory_used / health.memory_total) * 100 : 0);
  const sys = $derived(health?.disks.find((d) => d.is_system));
  const diskUsed = $derived(sys ? (1 - sys.free_bytes / sys.total_bytes) * 100 : 0);
  const score = $derived.by(() => {
    if (!health) return 0;
    let s = 100;
    s -= Math.max(0, ram - 70) * 0.9;
    s -= Math.max(0, diskUsed - 80) * 1.2;
    s -= Math.max(0, health.cpu_percent - 70) * 0.4;
    if (health.uptime_secs > 7 * 86400) s -= 6;
    if (health.security && !health.security.other_antivirus && health.security.defender_realtime_enabled === false) s -= 25;
    if (plan) s -= Math.min(10, plan.auto_fix_bytes / 1024 ** 3 * 2);
    return Math.max(5, Math.round(s));
  });
  const mood = $derived(score >= 85 ? t("Looking great", "Bahut badhiya") : score >= 65 ? t("Doing okay, needs a little care", "Theek hai, thoda dhyan chahiye") : t("Needs attention", "Dhyan chahiye"));

  // What "Max Optimize" does is chosen by profile; every item can still be unticked on the plan screen.
  const PROFILES: { id: OptimizeProfile; en: string; hi: string; descEn: string; descHi: string }[] = [
    { id: "balanced", en: "Balanced", hi: "Balanced", descEn: "Safe cleaning plus every recommended tweak.", descHi: "Safe safai aur saare recommended tweaks." },
    { id: "max_performance", en: "Max performance", hi: "Max performance", descEn: "Adds faster shutdown, lighter effects, background apps off, high-performance power plan on desktops.", descHi: "Tez shutdown, halke effects, background apps band, desktop par high-performance power plan." },
    { id: "gaming", en: "Gaming", hi: "Gaming", descEn: "Steadier frame timing, network and mouse tweaks, background apps calmed.", descHi: "Steady frame timing, network aur mouse tweaks, background apps shaant." },
    { id: "battery", en: "Battery", hi: "Battery", descEn: "Longer battery: fewer background apps and lighter effects.", descHi: "Zyada battery: kam background apps aur halke effects." },
  ];
  let profile = $state<OptimizeProfile>("balanced");
  let selClean = $state(true);
  let selRam = $state(true);
  let selTweaks = $state<Record<string, boolean>>({});
  let selStartup = $state<Record<string, boolean>>({});
  let undoing = $state(false);
  let restartHint = $state<"" | "explorer" | "signout" | "reboot">("");

  // A new plan starts with everything the app recommends ticked; blocked items stay off.
  $effect(() => {
    const p = results.plan;
    if (!p) return;
    selClean = p.auto_fix_ids.length > 0;
    selRam = true;
    selTweaks = Object.fromEntries(p.tweaks.map((x) => [x.id, !x.blocked]));
    selStartup = Object.fromEntries(p.startup_actions.map((x) => [x.id, true]));
  });
  const chosen = $derived.by(() => {
    const p = plan;
    if (!p) return { tweaks: 0, startup: 0 };
    return { tweaks: p.tweaks.filter((x) => selTweaks[x.id] && !x.blocked).length, startup: p.startup_actions.filter((x) => selStartup[x.id]).length };
  });
  const RANK = { "": 0, explorer: 1, signout: 2, reboot: 3 } as const;

  async function optimize(p: OptimizeProfile = profile) {
    profile = p;
    results.homePhase = "scanning";
    results.optimized = null;
    const r = await runJob("optimize", t("One-Click check", "One-Click jaanch"), "home", () => api.optimizePlan(p));
    if (!r) { results.homePhase = "idle"; return; }
    results.plan = r;
    health = r.health;
    results.homePhase = "planned";
  }

  async function fix() {
    const p = plan;
    if (!p) return;
    const choice: OptimizeChoice = {
      clean: selClean && p.auto_fix_ids.length > 0,
      tweak_ids: p.tweaks.filter((x) => selTweaks[x.id] && !x.blocked).map((x) => x.id),
      startup_ids: p.startup_actions.filter((x) => selStartup[x.id]).map((x) => x.id),
      trim_ram: selRam,
    };
    results.homePhase = "fixing";
    const r = await runJob("optimize", t("Optimizing", "Optimize ho raha hai"), "home", () => api.optimizeApply(choice));
    if (!r) { results.homePhase = "planned"; return; }
    // Which restart the applied tweaks need, so the result screen can say so.
    let need: keyof typeof RANK = "";
    for (const st of r.steps) {
      const tw = p.tweaks.find((x) => x.id === st.id);
      if (st.ok && tw?.restart && RANK[tw.restart] > RANK[need]) need = tw.restart;
    }
    restartHint = need;
    results.optimized = r;
    results.plan = null; // cleaned: its junk numbers no longer apply
    results.homePhase = "done";
    const failed = r.steps.filter((x) => !x.ok).length;
    toast(failed ? t(`Done, ${failed} item(s) could not be changed`, `Ho gaya, ${failed} item badle nahi ja sake`) : t(`Done! Freed ${bytes(r.clean.freed_bytes)}`, `Ho gaya! ${bytes(r.clean.freed_bytes)} khaali`), failed ? "warn" : "good");
    api.health(false).then((h) => (health = { ...h, security: health?.security ?? null, battery: health?.battery ?? null }));
  }

  async function undoAll() {
    const r = results.optimized;
    if (!r || r.undoable_ids.length === 0) return;
    undoing = true;
    try {
      const u = await api.optimizeUndo(r.undoable_ids);
      results.optimized = { ...r, undoable_ids: [] };
      toast(u.errors.length ? t(`Undid ${u.undone}, ${u.errors.length} failed: ${u.errors[0]}`, `${u.undone} wapas hue, ${u.errors.length} fail: ${u.errors[0]}`) : t(`Undid ${u.undone} changes`, `${u.undone} badlav wapas hue`), u.errors.length ? "warn" : "good");
    } catch (e) { toast(String(e), "warn"); }
    finally { undoing = false; }
  }
  const stepsOk = $derived((report?.steps ?? []).filter((x) => x.ok && x.kind !== "memory"));
  const stepsFailed = $derived((report?.steps ?? []).filter((x) => !x.ok));
  const ramFreed = $derived(Number((report?.steps ?? []).find((x) => x.kind === "memory" && x.ok)?.detail ?? 0) || 0);
</script>

<div class="page">
<header class="head">
  <div>
    <h1>{t("Hello", "Namaste")}</h1>
    <p class="muted">{health ? `${health.os} · ${health.cpu_brand}` : t("Reading your PC…", "PC ki jaankari aa rahi hai…")}</p>
  </div>
</header>

<button class="card auto-strip" onclick={() => go("auto")} aria-label={t("Open Auto settings", "Auto settings kholein")}>
  <span class="dot" class:on={ui.settings?.auto.enabled}></span>
  <span class="grow"><strong>{ui.settings?.auto.enabled ? t("Auto is on", "Auto chalu hai") : t("Auto is off", "Auto band hai")}</strong>
    <span class="muted small">{ui.settings?.auto.enabled
      ? t(`Keeps RAM and junk in check every ${ui.settings.auto.interval_minutes} min.`, `Har ${ui.settings.auto.interval_minutes} min mein RAM aur kachra sambhalta hai.`)
      : t("Turn it on to let Sweeplark keep your PC tidy by itself.", "Chalu karein, Sweeplark khud PC saaf rakhega.")}</span></span>
  <Icon name="chevron" size={16} />
</button>

<section class="hero card">
  <Ring value={score} size={150} stroke={13} label={health ? String(score) : "–"} sub={t("health score", "sehat score")} tone={score < 50 ? "red" : score < 70 ? "amber" : "teal"} />
  <div class="hero-text">
    {#if phase === "idle"}
      <h2>{health ? mood : t("One moment…", "Ek pal…")}</h2>
      <p class="muted">{t("One click checks junk, startup, storage, health and security. You see the results first; only safe items are fixed.", "Ek click mein junk, startup, storage, sehat aur security sab check hoga. Pehle result dikhega, phir sirf safe cheezein theek hongi.")}</p>
      <div class="chips" role="group" aria-label={t("Optimize profile", "Optimize profile")}>
        {#each PROFILES as p}<button class="chip" class:active={profile === p.id} aria-pressed={profile === p.id} onclick={() => (profile = p.id)}>{t(p.en, p.hi)}</button>{/each}
      </div>
      <p class="muted small">{t(PROFILES.find((x) => x.id === profile)!.descEn, PROFILES.find((x) => x.id === profile)!.descHi)}</p>
      <div class="row"><button class="btn primary big" onclick={() => optimize()}><Icon name="sparkle" />{t("Max Optimize", "Max Optimize")}</button></div>
    {:else if phase === "scanning"}
      <h2>{t("Scanning…", "Scan ho raha hai…")}</h2>
      <p class="muted">{t("Checking temp files, browser caches, startup apps, RAM, disks and security. Nothing is being changed.", "Temp files, browser cache, startup apps, RAM, disk aur security dekh raha hoon. Kuch bhi badla nahi ja raha.")}</p>
      <div class="row"><div class="spin"></div><span class="muted">{t("Just a moment…", "Thoda sa intezaar…")}{#if jobs.optimize?.text} · {jobs.optimize.text}{/if}</span></div>
      <p class="tip small"><Icon name="sparkle" size={13} />{tipAt(tipN, ui.settings?.language === "hinglish")}</p>
    {:else if phase === "planned" && plan}
      <h2>{t(`Ready: ${bytes(plan.auto_fix_bytes)} junk, ${chosen.tweaks} tweaks, ${chosen.startup} startup apps`, `Taiyaar: ${bytes(plan.auto_fix_bytes)} kachra, ${chosen.tweaks} tweaks, ${chosen.startup} startup apps`)}</h2>
      <p class="muted">
        {t("Nothing has changed yet. Review the list, untick anything you do not want, then press Optimize. Documents and photos are never touched, and the tweaks and startup changes can be undone with one click.", "Abhi kuch nahi badla. List dekhein, jo nahi chahiye uska tick hatayein, phir Optimize dabayein. Documents ya photos nahi chhui jayengi, aur tweaks aur startup badlav ek click mein wapas ho sakte hain.")}
      </p>
      <div class="chips" role="group" aria-label={t("Optimize profile", "Optimize profile")}>
        {#each PROFILES as p}<button class="chip" class:active={plan.profile === p.id} aria-pressed={plan.profile === p.id} onclick={() => optimize(p.id)}>{t(p.en, p.hi)}</button>{/each}
      </div>
      <div class="row">
        <button class="btn primary big" onclick={fix} disabled={!selClean && chosen.tweaks === 0 && chosen.startup === 0 && !selRam}><Icon name="check" />{t("Optimize now", "Abhi optimize karo")}</button>
        <button class="btn" onclick={() => (showPlan = true)}>{t("Review and choose", "Dekhein aur chunein")}</button>
      </div>
    {:else if phase === "fixing"}
      <h2>{t("Optimizing…", "Optimize ho raha hai…")}</h2>
      <div class="row"><div class="spin"></div><span class="muted">{t("Every change is being recorded, so it can be undone.", "Har badlav hisaab mein likha ja raha hai, taaki wapas ho sake.")}</span></div>
    {:else if phase === "done" && report}
      <h2>{t(`Done! ${bytes(report.clean.freed_bytes)} freed`, `Ho gaya! ${bytes(report.clean.freed_bytes)} khaali`)}</h2>
      <p class="muted">
        {t(`${report.clean.deleted_files.toLocaleString()} junk files removed · ${stepsOk.filter((x) => x.kind === "tweak").length} tweaks applied · ${stepsOk.filter((x) => x.kind === "startup").length} startup apps switched off${ramFreed > 0 ? ` · ${bytes(ramFreed)} RAM freed` : ""}.`, `${report.clean.deleted_files.toLocaleString()} bekaar files hatayi · ${stepsOk.filter((x) => x.kind === "tweak").length} tweaks lage · ${stepsOk.filter((x) => x.kind === "startup").length} startup apps band${ramFreed > 0 ? ` · ${bytes(ramFreed)} RAM khaali` : ""}.`)}
        {#if report.system_free_before != null && report.system_free_after != null}
          {t("System drive free:", "System drive khaali:")} {bytes(report.system_free_before)} → <strong>{bytes(report.system_free_after)}</strong>.
        {/if}
      </p>
      {#if restartHint}<p class="small restart"><Icon name="restart" size={14} />{restartHint === "reboot" ? t("Restart the PC for all changes to take effect.", "Saare badlav lagne ke liye PC restart karein.") : restartHint === "signout" ? t("Sign out and back in for all changes to take effect.", "Saare badlav lagne ke liye sign out karke wapas aayein.") : t("Explorer restarts to apply some changes.", "Kuch badlav ke liye Explorer restart hoga.")}</p>{/if}
      {#if report.restore_point && report.restore_point !== "restore_point_ok"}<p class="small warn">{t("Restore point not created:", "Restore point nahi bana:")} {report.restore_point}</p>{/if}
      {#if stepsFailed.length}
        <div class="failed" role="alert">
          <strong>{t(`${stepsFailed.length} could not be changed`, `${stepsFailed.length} badle nahi ja sake`)}</strong>
          {#each stepsFailed as f}<span class="small selectable">{f.name}: {f.detail === "above_trust_level" ? t("above your trust level", "aapke trust level se upar") : f.detail}</span>{/each}
        </div>
      {/if}
      <div class="row">
        {#if report.undoable_ids.length}<button class="btn" onclick={undoAll} disabled={undoing}>{#if undoing}<div class="spin"></div>{:else}<Icon name="history" />{/if}{t("Undo all of this", "Yeh sab wapas karein")}</button>{/if}
        <button class="btn" onclick={() => go("history")}><Icon name="history" />{t("View history", "Report dekhein")}</button>
        <button class="btn ghost" onclick={() => (results.homePhase = "idle")}>{t("OK", "Theek hai")}</button>
      </div>
    {/if}
  </div>
</section>

<section class="stats">
  <div class="card stat">
    <div class="row"><span class="ic"><Icon name="ram" /></span><span class="muted">RAM</span></div>
    <strong class="num">{health ? pct(ram) : "–"}</strong>
    <div class="bar" class:amber={ram > 80} class:red={ram > 92}><span style="width:{ram}%"></span></div>
    <span class="muted small">{health ? `${bytes(health.memory_used)} / ${bytes(health.memory_total)}` : ""}</span>
  </div>
  <div class="card stat">
    <div class="row"><span class="ic"><Icon name="cpu" /></span><span class="muted">CPU</span></div>
    <strong class="num">{health ? pct(health.cpu_percent) : "–"}</strong>
    <div class="bar" class:amber={(health?.cpu_percent ?? 0) > 80}><span style="width:{health?.cpu_percent ?? 0}%"></span></div>
    <span class="muted small">{health ? `${health.cpu_cores} threads · ${health.process_count} processes` : ""}</span>
  </div>
  <div class="card stat">
    <div class="row"><span class="ic"><Icon name="disk" /></span><span class="muted">{sys ? sys.mount.replace("\\", "") : "Disk"} {t("free", "khaali")}</span></div>
    <strong class="num">{sys ? bytes(sys.free_bytes) : "–"}</strong>
    <div class="bar" class:amber={diskUsed > 85} class:red={diskUsed > 92}><span style="width:{diskUsed}%"></span></div>
    <span class="muted small">{sys ? t(`${sys.kind} · of ${bytes(sys.total_bytes)}`, `${sys.kind} · ${bytes(sys.total_bytes)} mein se`) : ""}</span>
  </div>
  <div class="card stat">
    <div class="row"><span class="ic"><Icon name="shield" /></span><span class="muted">{t("Security", "Suraksha")}</span></div>
    {#if health?.security}
      {@const sec = health.security}
      {@const avOk = !!sec.other_antivirus || sec.defender_realtime_enabled !== false}
      {@const fwOk = !!sec.other_firewall || sec.firewall_profiles.every(([, on]) => on)}
      <strong class:warn={!(avOk && fwOk)}>{avOk && fwOk ? t("Protected", "Surakshit") : t("Check this", "Dhyan dein")}</strong>
      <span class="muted small">{sec.other_antivirus ?? "Defender"} {avOk ? t("on", "chalu") : t("off", "band")} · Firewall {fwOk ? t("on", "chalu") : t("off", "band")}</span>
    {:else}
      <strong>–</strong><span class="muted small">{health ? t("Not available", "Jaankari nahi mili") : ""}</span>
    {/if}
    <span class="muted small">Uptime {health ? uptime(health.uptime_secs) : "–"}</span>
  </div>
</section>

<section class="quick-head"><h3>{t("Quick actions", "Jaldi kaam")}</h3></section>
<section class="actions">
  {#each quick as q (q.page)}
    <button class="card qa" onclick={() => go(q.page)}>
      <span class="ic"><Icon name={q.icon} /></span>
      <span class="qa-text"><strong>{q.title}</strong><span class="muted small">{q.desc}</span></span>
      <Icon name="chevron" size={15} />
    </button>
  {/each}
</section>

<section class="two">
  <div class="card">
    <div class="card-title"><h3>{t("Worth a look", "Kya dhyan dena hai")}</h3><span class="spacer"></span>
      <button class="btn ghost small" onclick={() => go("assistant")}><Icon name="chat" size={16} />{t("Ask the assistant", "AI se poochein")}</button></div>
    {#if plan}
      <div class="col">{#each plan.findings.slice(0, 5) as f}<FindingCard finding={f} />{/each}</div>
    {:else}
      <div class="empty"><Icon name="sparkle" size={28} /><p>{t("Run One-Click Optimize to see everything here.", "One-Click Optimize chalayein; saari baatein yahan dikhengi.")}</p></div>
    {/if}
  </div>
  <div class="card summary">
    <div class="card-title"><span class="ic"><Icon name="bird" /></span><h3>{latest?.title ?? t("Today's report", "Aaj ki report")}</h3></div>
    {#if latest}
      {#if latest.ai_body}<p class="ai selectable">{latest.ai_body}</p>{/if}
      <pre class="selectable">{latest.body}</pre>
      <button class="btn small" onclick={() => go("inbox")}>{t("All messages", "Saare messages")}</button>
    {:else if !ui.settings?.agent.daily_summary}
      <p class="muted">{t("Daily reports are off. Turn them on in Settings > Automation.", "Daily report band hai. Settings > Automatic kaam mein chalu karein.")}</p>
    {:else}
      <p class="muted">{t(`Every evening at ${ui.settings?.agent.daily_summary ?? "21:00"} Sweeplark sends a short report: space freed, when RAM was full, and the heaviest app.`, `Har shaam ${ui.settings?.agent.daily_summary ?? "21:00"} baje Sweeplark aapko din ki chhoti si report dega: kitni jagah bachi, RAM kab bhari, kaun si app sabse bhari rahi.`)}</p>
    {/if}
  </div>
</section>

<Modal bind:open={showPlan} title={t("What Max Optimize will do", "Max Optimize kya karega")} wide>
  {#if plan}
    <p class="muted" style="margin-bottom:12px">{t("Tick what you want. Items above your trust level are shown but cannot run (change the trust level in Settings).", "Jo chahiye woh tick karein. Trust level se upar wali cheezein dikhti hain par chalti nahi (Settings mein trust level badlein).")}</p>

    <h4 class="grp">{t("Clean junk", "Kachra saaf")}</h4>
    <label class="item pickrow"><input type="checkbox" bind:checked={selClean} disabled={!plan.auto_fix_ids.length} /><span><strong>{t(`Safe cleaners (${plan.auto_fix_ids.length})`, `Safe cleaners (${plan.auto_fix_ids.length})`)}</strong><span class="muted small">{t("Caches and temp files. Files that look like yours are kept.", "Cache aur temp files. Aapki apni jaisi files bachi rehti hain.")}</span></span><span class="spacer"></span><strong class="num">{bytes(plan.auto_fix_bytes)}</strong></label>
    {#each plan.scan.cleaners.filter((c) => plan!.auto_fix_ids.includes(c.id)) as c}
      <div class="item sub"><Icon name="check" size={14} /><span>{c.name}</span><span class="spacer"></span>
        {#if c.flagged.length}<span class="chip ask">{t(`${c.flagged.length} files kept`, `${c.flagged.length} files chhodi jayengi`)}</span>{/if}
        <span class="num">{bytes(c.bytes - c.flagged_bytes)}</span></div>
    {/each}

    {#if plan.tweaks.length}
      <h4 class="grp">{t(`Windows tweaks (${plan.tweaks.length})`, `Windows tweaks (${plan.tweaks.length})`)}</h4>
      {#each plan.tweaks as x}
        <label class="item pickrow" class:blocked={!!x.blocked}><input type="checkbox" bind:checked={selTweaks[x.id]} disabled={!!x.blocked} />
          <span><strong>{x.name}</strong><span class="muted small">{x.description}</span>
            {#if x.note}<span class="small warn">{x.note}</span>{/if}
            {#if x.blocked}<span class="small warn">{t("Above your trust level.", "Aapke trust level se upar.")}</span>{/if}</span>
          <span class="spacer"></span><span class="chip" class:ask={x.risk === "ask"}>{x.risk === "safe" ? t("Safe", "Safe") : t("Check first", "Pehle dekhein")}</span></label>
      {/each}
    {/if}

    {#if plan.startup_actions.length}
      <h4 class="grp">{t(`Startup apps to switch off (${plan.startup_actions.length})`, `Startup apps band karne ke liye (${plan.startup_actions.length})`)}</h4>
      {#each plan.startup_actions as x}
        <label class="item pickrow"><input type="checkbox" bind:checked={selStartup[x.id]} /><span><strong>{x.name}</strong>{#if x.note}<span class="muted small">{x.note}</span>{/if}</span></label>
      {/each}
    {/if}

    <h4 class="grp">{t("Memory", "Memory")}</h4>
    <label class="item pickrow"><input type="checkbox" bind:checked={selRam} /><span><strong>{t("Free RAM from background apps", "Background apps se RAM khaali")}</strong><span class="muted small">{t("Apps give back memory they are not using. The app you use is left alone.", "Apps wo memory lautati hain jo kaam nahi aa rahi. Jo app aap use kar rahe hain use nahi chhuta.")}</span></span></label>
  {/if}
  {#snippet footer()}<button class="btn primary" onclick={() => { showPlan = false; fix(); }}>{t("Optimize now", "Abhi optimize karo")}</button>{/snippet}
</Modal>
</div>

<style>
  .page { max-width: 1080px; margin: 0 auto; }
  .tip { display: flex; gap: 7px; align-items: flex-start; padding: 9px 11px; border-radius: 10px; background: var(--teal-soft); color: var(--teal-text); margin-top: 8px; }
  .head { display: flex; align-items: flex-end; justify-content: space-between; margin-bottom: 18px; }
  .hero { display: flex; align-items: center; gap: 32px; padding: 28px 32px; margin-bottom: 16px; }
  .hero-text { display: flex; flex-direction: column; gap: 12px; flex: 1; min-width: 0; }
  .hero-text > p { max-width: 560px; }
  .hero-text h2 { font-size: 24px; }
  .stats { display: grid; grid-template-columns: repeat(4, 1fr); gap: 14px; margin-bottom: 22px; }
  .stat { display: flex; flex-direction: column; gap: 8px; padding: 16px; }
  .stat strong { font-size: 24px; font-weight: 650; }
  .stat strong.warn { color: var(--amber-text); }
  .ic { display: grid; place-items: center; width: 28px; height: 28px; border-radius: 8px; background: var(--teal-soft); color: var(--teal-text); flex: none; }
  .quick-head { margin-bottom: 10px; }
  .actions { display: grid; grid-template-columns: repeat(3, 1fr); gap: 14px; margin-bottom: 22px; }
  .qa { display: flex; align-items: center; gap: 13px; padding: 14px 16px; width: 100%; text-align: left; cursor: pointer; color: var(--ink); transition: border-color 0.15s, background 0.15s; }
  .qa:hover { border-color: var(--line-strong); background: var(--surface-2); }
  .qa:active { transform: translateY(1px); }
  .qa:focus-visible { outline: 2px solid var(--teal); outline-offset: 2px; }
  .qa-text { display: flex; flex-direction: column; gap: 2px; flex: 1; min-width: 0; }
  .qa > :last-child { color: var(--slate); }
  .two { display: grid; grid-template-columns: 1.4fr 1fr; gap: 14px; align-items: start; }
  .summary { display: flex; flex-direction: column; gap: 10px; align-items: flex-start; }
  .summary .ai { font-size: 14.5px; line-height: 1.55; padding: 12px 14px; border-radius: 10px; background: var(--surface-2); border-left: 3px solid var(--teal); color: var(--ink); }
  pre { font-family: inherit; white-space: pre-wrap; margin: 0; color: var(--ink-2); font-size: 13px; }
  .empty { display: flex; flex-direction: column; align-items: center; gap: 8px; }
  @media (max-width: 1050px) {
    .stats { grid-template-columns: repeat(2, 1fr); }
    .actions { grid-template-columns: repeat(2, 1fr); }
    .two { grid-template-columns: 1fr; }
  }
  .chips { display: flex; flex-wrap: wrap; gap: 8px; }
  .chip.ask { background: var(--amber-soft, var(--surface-2)); color: var(--amber-text); }
  button.chip { padding: 6px 12px; border-radius: 999px; border: 1px solid var(--line); background: var(--surface-2); cursor: pointer; font: inherit; color: inherit; }
  button.chip.active { border-color: var(--teal); background: var(--teal-soft); color: var(--teal-text); }
  .restart { display: flex; gap: 6px; align-items: center; color: var(--teal-text); }
  .failed { display: flex; flex-direction: column; gap: 3px; padding: 10px 12px; border-radius: 10px; background: var(--surface-2); border-left: 3px solid var(--amber-text); }
  .grp { margin: 16px 0 6px; font-size: 13px; text-transform: uppercase; letter-spacing: .04em; color: var(--slate); }
  .pickrow { display: flex; gap: 10px; align-items: flex-start; cursor: pointer; }
  .pickrow > span:not(.spacer):not(.chip) { display: flex; flex-direction: column; gap: 2px; }
  .pickrow.blocked { opacity: .55; cursor: not-allowed; }
  .item.sub { padding-left: 34px; font-size: 13px; color: var(--ink-2); }
  .auto-strip { display: flex; align-items: center; gap: 12px; width: 100%; padding: 12px 16px; margin-bottom: 14px; text-align: left; cursor: pointer; color: inherit; font: inherit; }
  .auto-strip .grow { flex: 1; display: flex; flex-direction: column; gap: 1px; }
  .auto-strip:hover { background: var(--surface-3); }
  .auto-strip .dot { width: 10px; height: 10px; border-radius: 50%; background: var(--line-strong); flex: none; }
  .auto-strip .dot.on { background: var(--teal); box-shadow: 0 0 0 4px var(--teal-soft); }
</style>
