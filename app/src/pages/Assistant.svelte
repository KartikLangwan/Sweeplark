<script lang="ts">
  import { onMount, tick } from "svelte";
  import Icon from "../components/Icon.svelte";
  import FindingCard from "../components/FindingCard.svelte";
  import ProposalList from "../components/ProposalList.svelte";
  import mark from "../assets/mark.svg";
  import { api } from "../lib/api";
  import { actionIcon, actionLabel, runAction } from "../lib/actions";
  import { ask, chat, clearChat } from "../lib/chat.svelte";
  import { go, ui , t } from "../lib/state.svelte";
  import type { AiStatus } from "../lib/types";

  let input = $state("");
  let status = $state<AiStatus | null>(null);
  let scroller: HTMLDivElement;
  let inputEl = $state<HTMLInputElement | null>(null);
  const msgs = $derived(chat.msgs);
  const busy = $derived(chat.busy);

  const suggestions = $derived(ui.settings?.language === "hinglish"
    ? ["Mera PC slow kyun hai?", "RAM kaise khaali karoon?", "Kaunse optimizations baaki hain?", "C drive kyun bhar rahi hai?", "Sabse badi apps kaunsi hain?", "Mera GPU kitna use ho raha hai?", "Kya mera PC virus se safe hai?", "Aaj tumne kya kiya?"]
    : ["Why is my PC slow?", "How do I free up RAM?", "Which optimizations are still off?", "Why is my C drive filling up?", "What are my biggest apps?", "How busy is my graphics card?", "Is my PC protected from viruses?", "What did you do today?"]);

  onMount(() => {
    api.aiStatus().then((s) => (status = s)).catch(() => {});
    // Startup round: load the model now, so the first answer doesn't wait for it.
    api.aiWarmup().catch(() => {});
    scrollDown(true);
  });

  const usingApi = $derived(status?.provider === "api" && !!status.enabled && !!status.api.model);
  const localSpec = $derived(status?.models.find((m) => m.tier === status?.tier));
  const modelName = $derived(usingApi ? status?.api.model : localSpec?.name);
  const aiReady = $derived(usingApi || (!!status?.enabled && !!status.tier && status.install.installed_tiers.includes(status.tier) && status.install.runtime_installed));
  const toolsOn = $derived(!!status?.tool_calling && (usingApi ? !!status?.api.tool_calling : !!localSpec?.tool_calling));

  // Follow new text only while the user is at the bottom; scrolling up to read stays put.
  let atBottom = $state(true);
  function onScroll() {
    if (!scroller) return;
    atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 60;
  }
  let pending = false;
  async function scrollDown(force = false) {
    if (pending) return;
    pending = true;
    await tick();
    pending = false;
    if (!scroller || !(force || atBottom)) return;
    scroller.scrollTop = scroller.scrollHeight;
    atBottom = true;
  }

  async function send(q = input) {
    if (!q.trim() || busy) return;
    input = "";
    atBottom = true;
    await ask(q, () => scrollDown());
    await tick();
    inputEl?.focus();
    api.aiStatus().then((s) => (status = s)).catch(() => {});
  }
</script>

<div class="chat-page">
  <header class="head">
    <div><h1>Assistant</h1>
      <p class="muted row small">
        {#if usingApi}<Icon name="info" size={14} />{t("Your AI service", "Aapki AI service")}{:else}<Icon name="lock" size={14} />{t("Fully offline", "Poori tarah offline")}{/if} ·
        {#if aiReady}{modelName}{#if !usingApi && localSpec?.moe && !localSpec.name.includes("MoE")} · MoE{/if} · {toolsOn ? t("checks & suggests itself", "khud check aur salah") : t("tool calling not supported on this model", "is model par tool calling nahi")}{#if !usingApi} · {status?.loaded ? t("loaded", "load hai") : t("loads when needed", "zarurat par load")}{/if}{:else}{t("No AI model installed: you get the app's own answers", "AI model nahi laga: app ke apne jawab milenge")}{/if}
      </p>
    </div>
    <div class="row">
      {#if msgs.length}<button class="btn ghost small" onclick={clearChat} disabled={busy}><Icon name="restart" size={14} />{t("New chat", "Nayi baat")}</button>{/if}
      {#if !aiReady}<button class="btn" onclick={() => go("settings")}><Icon name="download" size={17} />{t("Install AI model", "AI model lagayein")}</button>{/if}
    </div>
  </header>

  <div class="chat card" bind:this={scroller} onscroll={onScroll}>
    {#if !msgs.length}
      <div class="welcome">
        <img src={mark} alt="" width="64" height="64" />
        <h2>{t(`I'm ${ui.info?.name ?? "Sweeplark"}. Ask me anything about your PC.`, `Main ${ui.info?.name ?? "Sweeplark"} hoon. PC ke baare mein kuch bhi poochiye.`)}</h2>
        <p class="muted">{t("I answer from your PC's real data: RAM, CPU, graphics card, disks, background apps, startup, Optimizer tweaks, installed apps and security. I never change anything myself; I suggest and give you a button to do it.", "Main aapke PC ki asli jaankari dekh kar jawab deta hoon: RAM, CPU, graphics card, disk, background apps, startup, Optimizer tweaks, installed apps aur security. Main khud kuch nahi badalta; salah aur button deta hoon.")}</p>
        <div class="sugs">{#each suggestions as s}<button class="btn small" onclick={() => send(s)}>{s}</button>{/each}</div>
      </div>
    {/if}
    {#each msgs as m}
      {#if m.role === "user"}
        <div class="bubble user selectable fade">{m.text}</div>
      {:else}
        <div class="ai fade">
          <img src={mark} alt="" width="30" height="30" class="avatar" />
          <div class="col grow" style="gap:8px">
            {#if m.pending && !m.text}<div class="row muted small"><div class="spin"></div>{m.status}</div>{/if}
            {#if m.text}<div class="bubble bot selectable">{m.text}</div>{/if}
            {#if m.reply}
              {#if m.reply.key_points.length && m.reply.source === "model"}
                <div class="col points">{#each m.reply.key_points.slice(0, 3) as f}<FindingCard finding={f} compact />{/each}</div>
              {/if}
              {#if m.reply.proposals?.length}<ProposalList proposals={m.reply.proposals} />{/if}
              {#if m.reply.actions.length}
                <div class="row wrap acts">{#each m.reply.actions as a}<button class="btn small" onclick={() => runAction(a)}><Icon name={actionIcon(a)} size={14} />{actionLabel(a)}</button>{/each}</div>
              {/if}
              <span class="meta">{m.reply.source === "model" ? t(`Written by ${m.reply.model} · `, `${m.reply.model} ne likha · `) : t("App answer · ", "App ka jawab · ")}{t("checked:", "dekha:")} {m.reply.tools.join(", ")}</span>
            {/if}
          </div>
        </div>
      {/if}
    {/each}
  </div>

  {#if !atBottom && msgs.length}
    <button class="btn small jump" onclick={() => scrollDown(true)}><Icon name="chevron" size={14} />{t("Latest", "Naya")}</button>
  {/if}

  <form class="composer card" onsubmit={(e) => { e.preventDefault(); send(); }}>
    <input type="text" bind:this={inputEl} bind:value={input} placeholder={t("e.g. Why is my PC getting hot?", "Jaise: mera PC garam kyun ho raha hai?")} disabled={busy} aria-label={t("Question", "Sawaal")} />
    <button class="btn primary" type="submit" disabled={busy || !input.trim()} aria-label={t("Send", "Bhejein")}><Icon name="send" size={18} /></button>
  </form>
</div>

<style>
  /* The page has 80px of padding: the chat fills the rest, so only the chat scrolls. */
  .chat-page { display: flex; flex-direction: column; height: calc(100vh - 80px); min-height: 420px; position: relative; }
  .jump { position: absolute; right: 24px; bottom: 76px; z-index: 5; box-shadow: var(--shadow); }
  .jump :global(svg) { transform: rotate(90deg); }
  .head { display: flex; align-items: flex-end; justify-content: space-between; margin-bottom: 14px; }
  .chat { flex: 1; min-height: 0; overflow: auto; overscroll-behavior: contain; display: flex; flex-direction: column; gap: 14px; padding: 22px; }
  .welcome { margin: auto; max-width: 560px; text-align: center; display: flex; flex-direction: column; align-items: center; gap: 12px; }
  .sugs { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 6px; }
  .bubble { padding: 11px 15px; border-radius: 16px; max-width: 78%; white-space: pre-wrap; line-height: 1.5; }
  .bubble.user { align-self: flex-end; background: var(--primary-bg); color: var(--on-primary); border-bottom-right-radius: 5px; }
  .bubble.bot { background: var(--surface-3); border-bottom-left-radius: 5px; max-width: 100%; }
  .ai { display: flex; gap: 10px; align-items: flex-start; max-width: 86%; }
  .avatar { flex: none; margin-top: 2px; }
  .grow { flex: 1; min-width: 0; }
  .meta { font-size: 11.5px; color: var(--slate); }
  .acts { gap: 6px; }
  .composer { display: flex; gap: 10px; padding: 10px; margin-top: 12px; }
  .composer input { flex: 1; border: 0; background: transparent; height: 40px; }
  .composer input:focus-visible { outline: none; }
</style>
