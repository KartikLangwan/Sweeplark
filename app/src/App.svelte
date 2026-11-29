<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "./components/Icon.svelte";
  import mark from "./assets/mark.svg";
  import { api, on } from "./lib/api";
  import { applyTheme, dismissToast, go, refreshInbox, showError, t, t as tr, ui, type Page } from "./lib/state.svelte";
  import Home from "./pages/Home.svelte";
  import Clean from "./pages/Clean.svelte";
  import Startup from "./pages/Startup.svelte";
  import Health from "./pages/Health.svelte";
  import Assistant from "./pages/Assistant.svelte";
  import Inbox from "./pages/Inbox.svelte";
  import History from "./pages/History.svelte";
  import SettingsPage from "./pages/Settings.svelte";
  import Optimizer from "./pages/Optimizer.svelte";
  import Boost from "./pages/Boost.svelte";
  import Monitor from "./pages/Monitor.svelte";
  import Storage from "./pages/Storage.svelte";
  import Tools from "./pages/Tools.svelte";
  import UpdateModal from "./components/UpdateModal.svelte";
  import JobDock from "./components/JobDock.svelte";
  import Apps from "./pages/Apps.svelte";
  import Auto from "./pages/Auto.svelte";
  import { listenJobs } from "./lib/jobs.svelte";

  type NavItem = { id: Page; label: string; icon: string };
  const groups = $derived<{ title: string | null; items: NavItem[] }[]>([
    { title: null, items: [
      { id: "home", label: t("Home", "Home"), icon: "home" },
      { id: "auto", label: t("Auto", "Auto"), icon: "restart" },
    ] },
    { title: t("Speed up", "Tez karein"), items: [
      { id: "boost", label: t("Boost", "Boost"), icon: "rocket" },
      { id: "optimizer", label: t("Optimizer", "Optimizer"), icon: "sparkle" },
      { id: "startup", label: t("Startup", "Startup"), icon: "leaf" },
    ] },
    { title: t("Clean up", "Safai"), items: [
      { id: "clean", label: t("Clean", "Safai"), icon: "broom" },
      { id: "storage", label: t("Storage", "Storage"), icon: "disk" },
      { id: "apps", label: t("Apps", "Apps"), icon: "apps" },
    ] },
    { title: t("Your PC", "Aapka PC"), items: [
      { id: "monitor", label: t("Monitor", "Monitor"), icon: "pulse" },
      { id: "health", label: t("Health", "Sehat"), icon: "shield" },
      { id: "tools", label: t("Tools", "Tools"), icon: "settings" },
    ] },
    { title: t("Assistant", "Assistant"), items: [
      { id: "assistant", label: t("Chat", "Chat"), icon: "chat" },
      { id: "ai", label: t("AI models", "AI models"), icon: "bird" },
      { id: "inbox", label: t("Messages", "Messages"), icon: "inbox" },
    ] },
    { title: t("More", "Aur"), items: [
      { id: "history", label: t("History", "Hisaab"), icon: "history" },
      { id: "settings", label: t("Settings", "Settings"), icon: "info" },
    ] },
  ]);

  onMount(() => {
    // A failing call must not leave an unhandled error behind; each part works on its own.
    api.appInfo().then((i) => (ui.info = i)).catch(() => {});
    api.settings().then((s) => (ui.settings = s)).catch(() => {});
    api.pendingPage().then((p) => { if (p) go(p as Page); }).catch(() => {});
    refreshInbox().catch(() => {});
    listenJobs();
    // Anything that fails without being handled is shown in full, never swallowed.
    const onRejection = (ev: PromiseRejectionEvent) => { ev.preventDefault?.(); showError(t("Something went wrong", "Kuch galat hua"), ev.reason); };
    const onError = (ev: ErrorEvent) => showError(t("Something went wrong", "Kuch galat hua"), ev.error ?? ev.message);
    window.addEventListener("unhandledrejection", onRejection);
    window.addEventListener("error", onError);
    const unsubs: Promise<() => void>[] = [
      on<string>("navigate", (p) => go(p as Page)),
      on("inbox-changed", () => { refreshInbox().catch(() => {}); }),
      on("settings-changed", () => { api.settings().then((s) => (ui.settings = s)).catch(() => {}); }),
    ];
    const timer = setInterval(() => refreshInbox().catch(() => {}), 60000);
    return () => { window.removeEventListener("unhandledrejection", onRejection); window.removeEventListener("error", onError); clearInterval(timer); unsubs.forEach((u) => u.then((f) => f())); };
  });

  function cycleTheme() {
    applyTheme(ui.theme === "dark" ? "light" : "dark");
  }
</script>

<div class="shell">
  <aside>
    <div class="brand">
      <img src={mark} alt="" width="34" height="34" />
      <div><strong>Sweep<span>lark</span></strong><small>Small bird. Clean PC.</small></div>
    </div>
    <nav aria-label={t("Main menu", "Main menu")}>
      {#each groups as g}
        {#if g.title}<div class="group-title">{g.title}</div>{/if}
        {#each g.items as n}
          <button class="nav-item" class:active={ui.page === n.id} aria-current={ui.page === n.id ? "page" : undefined} onclick={() => go(n.id)}>
            <Icon name={n.icon} size={19} />
            <span>{n.label}</span>
            {#if n.id === "inbox" && ui.pendingApprovals + ui.unread > 0}
              <em class:amber={ui.pendingApprovals > 0}>{ui.pendingApprovals || ui.unread}</em>
            {:else if n.id === "auto" && ui.settings?.auto.enabled}
              <em class="on" title={t("Auto is on", "Auto chalu hai")}>{t("ON", "ON")}</em>
            {/if}
          </button>
        {/each}
      {/each}
    </nav>
    <div class="foot">
      <JobDock />
      <div class="local"><Icon name="lock" size={14} /><span>{t("Offline · no tracking", "Offline · koi tracking nahi")}</span></div>
      <div class="row">
        <span class="muted small">v{ui.info?.version ?? "1.4.1"}</span>
        <span class="spacer"></span>
        <button class="btn ghost small" onclick={cycleTheme} title={ui.theme === "dark" ? t("Switch to light", "Light theme") : t("Switch to dark", "Dark theme")} aria-label={ui.theme === "dark" ? t("Switch to light theme", "Light theme lagayein") : t("Switch to dark theme", "Dark theme lagayein")}>
          <Icon name={ui.theme === "dark" ? "sun" : "moon"} size={16} />
        </button>
      </div>
    </div>
  </aside>

  <main>
    {#key ui.page}
      <div class="page fade">
        {#if ui.page === "home"}<Home />
        {:else if ui.page === "auto"}<Auto />
        {:else if ui.page === "ai"}<SettingsPage group="ai" />
        {:else if ui.page === "boost"}<Boost />
        {:else if ui.page === "optimizer"}<Optimizer />
        {:else if ui.page === "monitor"}<Monitor />
        {:else if ui.page === "storage"}<Storage />
        {:else if ui.page === "apps"}<Apps />
        {:else if ui.page === "tools"}<Tools />
        {:else if ui.page === "clean"}<Clean />
        {:else if ui.page === "startup"}<Startup />
        {:else if ui.page === "health"}<Health />
        {:else if ui.page === "assistant"}<Assistant />
        {:else if ui.page === "inbox"}<Inbox />
        {:else if ui.page === "history"}<History />
        {:else}<SettingsPage group="settings" />{/if}
      </div>
    {/key}
  </main>

  <UpdateModal />

  <div class="toasts" aria-live="polite">
    {#each ui.toasts as t (t.id)}
      <div class="toast fade {t.tone}" role={t.tone === "warn" ? "alert" : "status"}>
        <Icon name={t.tone === "good" ? "check" : t.tone === "warn" ? "alert" : "info"} size={17} />
        <span class="msg selectable">{#if t.tone === "warn"}<b>{tr("Problem", "Problem")}: </b>{/if}{t.text}</span>
        {#if t.tone === "warn"}<button class="x" aria-label={tr("Close", "Band karein")} onclick={() => dismissToast(t.id)}><Icon name="x" size={15} /></button>{/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .shell { display: grid; grid-template-columns: 232px 1fr; height: 100vh; }
  aside {
    display: flex; flex-direction: column; gap: 18px; padding: 20px 14px 14px;
    background: var(--bg); border-right: 1px solid var(--line);
  }
  .brand { display: flex; align-items: center; gap: 10px; padding: 0 8px 4px; }
  .brand strong { display: block; font-size: 21px; font-weight: 700; letter-spacing: -0.02em; line-height: 1.05; }
  .brand strong span { color: var(--teal); }
  .brand small { color: var(--slate); font-size: 11.5px; }
  nav { display: flex; flex-direction: column; gap: 1px; overflow: auto; min-height: 0; }
  .group-title { font-size: 10.5px; font-weight: 700; letter-spacing: .07em; text-transform: uppercase; color: var(--slate); padding: 12px 12px 4px; }
  .nav-item {
    display: flex; align-items: center; gap: 12px; height: 34px; padding: 0 12px; border: 0; border-radius: 10px;
    background: transparent; color: var(--ink-2); cursor: pointer; font-weight: 520; text-align: left; position: relative;
  }
  .nav-item:hover { background: var(--surface-3); }
  .nav-item { border: 1px solid transparent; }
  .nav-item.active { background: var(--surface); color: var(--ink); font-weight: 600; box-shadow: var(--shadow); border: 1px solid var(--line); }
  .nav-item.active :global(svg) { color: var(--teal); }
  .nav-item em { margin-left: auto; font-style: normal; font-size: 11px; font-weight: 700; min-width: 20px; height: 20px; padding: 0 6px; border-radius: 999px; display: grid; place-items: center; background: var(--primary-bg); color: var(--on-primary); }
  .nav-item em.on { background: var(--teal-soft); color: var(--teal-text); font-size: 10px; }
  .nav-item em.amber { background: var(--amber); color: #3a2500; }
  .foot { margin-top: auto; display: flex; flex-direction: column; gap: 8px; padding: 0 6px; }
  .local { display: flex; align-items: center; gap: 7px; font-size: 12px; color: var(--slate); padding: 4px 6px; }
  main {
    overflow: auto; position: relative;
    background: var(--surface-2);
  }
  .page { max-width: 1080px; margin: 0 auto; padding: 32px 36px 48px; }
  .toasts { position: fixed; right: 20px; bottom: 20px; display: flex; flex-direction: column; gap: 8px; z-index: 60; }
  .toast .msg { overflow-wrap: anywhere; user-select: text; }
  .toast .x { margin-left: 6px; border: 0; background: transparent; color: inherit; cursor: pointer; padding: 2px; flex: none; opacity: .8; }
  .toast.warn { background: #5a1d17; color: #fff; align-items: flex-start; max-width: 520px; }
  .toast { display: flex; align-items: center; gap: 9px; padding: 11px 16px; border-radius: 12px; background: var(--ink); color: var(--bg); box-shadow: var(--shadow-lg); font-weight: 520; max-width: 420px; }
  .toast.good :global(svg) { color: var(--mint); }
  .toast.warn :global(svg) { color: var(--amber); }
</style>
