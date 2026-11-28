<script lang="ts">
  // Changes the AI suggested. Nothing runs until the user ticks and confirms; the risk label
  // comes from the app's own rules, not from the AI.
  import Icon from "./Icon.svelte";
  import { api } from "../lib/api";
  import { t, toast } from "../lib/state.svelte";
  import type { Proposal } from "../lib/types";

  import { untrack } from "svelte";
  let { proposals }: { proposals: Proposal[] } = $props();
  // One list per answer: it never changes after the answer arrived.
  const first = untrack(() => proposals);

  let picked = $state<boolean[]>(first.map((p) => p.preselected));
  let phase = $state<("idle" | "running" | "done" | "failed")[]>(first.map(() => "idle"));
  let notes = $state<string[]>(first.map(() => ""));
  let busy = $state(false);
  const open = $derived(proposals.map((_, i) => phase[i] === "idle" || phase[i] === "failed"));
  const allPicked = $derived(proposals.every((_, i) => !open[i] || picked[i]));
  const count = $derived(proposals.filter((_, i) => open[i] && picked[i]).length);

  const riskLabel = (r: string) => r === "safe" ? t("Safe", "Safe") : r === "ask" ? t("Check first", "Pehle dekhein") : t("Risky", "Risky");

  function toggleAll() {
    const v = !allPicked;
    picked = proposals.map((_, i) => (open[i] ? v : picked[i]));
  }

  async function confirm() {
    busy = true;
    let ok = 0;
    for (let i = 0; i < proposals.length; i++) {
      if (!open[i] || !picked[i]) continue;
      phase[i] = "running";
      try { notes[i] = await api.aiApply(proposals[i].action); phase[i] = "done"; ok++; }
      catch (e) { notes[i] = String(e); phase[i] = "failed"; }
    }
    busy = false;
    if (ok) toast(t(`${ok} change(s) done. Undo is in History.`, `${ok} badlav ho gaye. Undo History mein hai.`));
  }
</script>

<div class="props card">
  <div class="row head">
    <Icon name="sparkle" size={15} /><strong>{t("Suggested changes", "Sujhaye gaye badlav")}</strong>
    <span class="spacer"></span>
    {#if proposals.length > 1}<button class="btn ghost small" onclick={toggleAll} disabled={busy}>{allPicked ? t("Clear all", "Sab hatao") : t("Select all", "Sab chuno")}</button>{/if}
  </div>
  {#each proposals as p, i}
    <label class="item" class:off={!open[i]}>
      <input type="checkbox" bind:checked={picked[i]} disabled={!open[i] || busy} />
      <div class="col grow" style="gap:2px">
        <span class="row" style="gap:8px"><span>{p.title}</span><span class="chip {p.risk}">{riskLabel(p.risk)}</span></span>
        {#if p.why}<span class="muted small">{p.why}</span>{/if}
        {#if notes[i]}<span class="small" class:warn={phase[i] === "failed"} class:good={phase[i] === "done"}>{phase[i] === "done" ? "✓ " : ""}{notes[i]}</span>{/if}
      </div>
      {#if phase[i] === "running"}<div class="spin"></div>{/if}
    </label>
  {/each}
  <div class="row foot">
    <span class="muted small">{t("Nothing changes until you confirm. Most changes can be undone in History.", "Confirm karne tak kuch nahi badlega. Zyadatar badlav History se undo ho sakte hain.")}</span>
    <span class="spacer"></span>
    <button class="btn primary small" onclick={confirm} disabled={busy || !count}>{busy ? t("Working…", "Ho raha hai…") : t(`Confirm (${count})`, `Confirm (${count})`)}</button>
  </div>
</div>

<style>
  .props { padding: 12px 14px; display: flex; flex-direction: column; gap: 8px; }
  .head { gap: 8px; }
  .item { display: flex; gap: 10px; align-items: flex-start; padding: 8px; border-radius: 10px; border: 1px solid var(--line); cursor: pointer; }
  .item.off { opacity: .7; cursor: default; }
  .item input { margin-top: 3px; }
  .grow { flex: 1; min-width: 0; }
  .foot { gap: 10px; flex-wrap: wrap; }
  .warn { color: var(--red-text); }
  .good { color: var(--good); }
</style>
