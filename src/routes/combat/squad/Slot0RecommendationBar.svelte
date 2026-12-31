<script lang="ts">
  import {
    ArrowLeftRight,
    ClipboardList,
    Loader2,
    Sparkles,
    UserCheck,
    X,
  } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { getWeaponMeta } from "#lib/domains/weapons/catalog";
  import { PROGRESSION_SOURCE_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { formatWan } from "#lib/utils/format";
  import { useCombatUi } from "../context";

  const ui = useCombatUi();

  let rosterPromptDismissed = $state(false);

  const rec = $derived(combatStore.slot0Recommendation);
  const probe = $derived(combatStore.isProbingSlot0 ? combatStore.slot0ProbeProgress : null);
  const gaps = $derived(combatStore.squadRosterGaps);
  const isRoster = $derived(combatStore.state.progressionSource === "roster");
  const rosterPrompt = $derived(
    rosterPromptDismissed ? null : combatStore.personalRosterPrompt,
  );
  const hasRosterGaps = $derived(
    isRoster && (gaps.unownedOperators.length > 0 || gaps.unownedWeapons.length > 0),
  );
  const hasCrossActions = $derived(
    gaps.unplannedMembers.length > 0 || gaps.essenceQueueableWeapons.length > 0,
  );
  const essenceQueueableNames = $derived(
    gaps.essenceQueueableWeapons
      .map((wid) => getWeaponMeta(wid)?.name ?? wid)
      .join("、"),
  );
  const hasPrimaryInsight = $derived(
    Boolean(rec || probe || hasRosterGaps || rosterPrompt),
  );

  const providerName = $derived(
    rec
      ? OPERATOR_META[rec.providerOperatorId].name
      : probe
        ? OPERATOR_META[probe.providerOperatorId].name
        : "",
  );
  const recName = $derived(rec ? OPERATOR_META[rec.recommendedOperatorId].name : "");
  const probingOpName = $derived(
    probe?.currentOperatorId ? OPERATOR_META[probe.currentOperatorId].name : "",
  );
  const pctLabel = $derived(
    rec && rec.currentDps > 0 ? `+${(rec.dpsGainPct * 100).toFixed(1)}%` : null,
  );
  const probePct = $derived(
    probe && probe.total > 0
      ? Math.max(12, Math.min(100, Math.round((probe.completed / probe.total) * 100)))
      : 12,
  );

  const unownedOpNames = $derived(
    gaps.unownedOperators.map((entry) => OPERATOR_META[entry.operatorId].name).join("、"),
  );
  const unownedWeaponDetails = $derived.by(() => {
    if (gaps.unownedWeapons.length === 0) return "";
    const byWeapon = new Map<string, OperatorId[]>();
    for (const entry of gaps.unownedWeapons) {
      const holders = byWeapon.get(entry.weaponId);
      if (holders) {
        if (!holders.includes(entry.operatorId)) holders.push(entry.operatorId);
      } else {
        byWeapon.set(entry.weaponId, [entry.operatorId]);
      }
    }
    const items: string[] = [];
    for (const [weaponId, holders] of byWeapon) {
      const wpnName = getWeaponMeta(weaponId)?.name ?? weaponId;
      const holderNames = holders.map((id) => OPERATOR_META[id].name).join("、");
      items.push(`${wpnName}（${holderNames}）`);
    }
    return items.join("、");
  });
  const gapSummaryText = $derived.by(() => {
    const parts: string[] = [];
    if (gaps.unownedOperators.length > 0) {
      parts.push(`未持有干员：${unownedOpNames}`);
    }
    if (unownedWeaponDetails) {
      parts.push(`未持有武器：${unownedWeaponDetails}`);
    }
    return parts.join("；");
  });
</script>

{#if hasPrimaryInsight}
  <div
    class={[
      "ef-panel s0b-wrap tabular-nums",
      rec && "s0b-wrap--rec",
      !rec && probe && "s0b-wrap--probe",
      !rec && !probe && hasRosterGaps && "s0b-wrap--warn",
      !rec && !probe && !hasRosterGaps && rosterPrompt && "s0b-wrap--auto",
    ]}
    role="status"
    aria-live="polite"
  >
    {#if rec}
      <div class="s0b-row" data-testid="slot0-recommendation-bar">
        <div class="s0b-main">
          <span class="ef-badge ef-badge--solid-accent">
            <Sparkles size={11} />
            <span>01 号位建议</span>
          </span>

          <div class="s0b-copy">
            <span class="s0b-lead">
              放
              <span class="s0b-op">
                <OperatorAvatar name={rec.recommendedOperatorId} size="xs" />
                <strong>{recName}</strong>
              </span>
              更优
            </span>

            <span class="s0b-metric">
              {#if rec.fixesInfeasible}
                <strong class="s0b-gain">可闭环 {formatWan(rec.recommendedDps)}/s</strong>
              {:else}
                <span>实机秒伤 {formatWan(rec.currentDps)} →</span>
                <strong class="s0b-gain font-display-num">{formatWan(rec.recommendedDps)}/s</strong>
                {#if pctLabel}
                  <span class="ef-badge ef-badge--ok font-display-num">{pctLabel}</span>
                {/if}
              {/if}
            </span>

            <div class="s0b-chips">
              <span class="ef-badge">
                {providerName} -{Number(rec.cdReduceSec.toFixed(1))}s 冷却
              </span>
              {#each rec.reasonTags as tag (tag)}
                <span class="ef-badge ef-badge--accent">{tag}</span>
              {/each}
            </div>
          </div>
        </div>

        <button
          type="button"
          class="ef-btn ef-btn--sm ef-btn--primary s0b-btn"
          onclick={() => combatStore.applySlot0Recommendation()}
        >
          <ArrowLeftRight size={13} />
          <span>将 {recName} 换至 01 号位</span>
        </button>
      </div>
    {:else if probe}
      <div class="s0b-row" data-testid="slot0-probing-bar">
        <div class="s0b-main">
          <span class="s0b-probe-lead">
            <span class="ef-spin s0b-spin" aria-hidden="true"><Loader2 size={13} /></span>
            <strong>后台正在求解更优 01 号位站位</strong>
          </span>

          <span class="ef-badge">
            {providerName} -{Number(probe.cdReduceSec.toFixed(1))}s 冷却
          </span>

          {#if probe.currentOperatorId}
            <span class="s0b-probe-cur">
              正在对比
              <span class="s0b-op">
                <OperatorAvatar name={probe.currentOperatorId} size="xs" />
                <strong>{probingOpName}</strong>
              </span>
            </span>
          {/if}
        </div>

        <div class="s0b-probe-prog" aria-label="站位评估进度">
          <span class="s0b-probe-count font-display-num">{probe.completed} / {probe.total}</span>
          <div class="ef-meter ef-meter--sm s0b-meter" aria-hidden="true">
            <div class="ef-meter-fill ef-meter-fill--accent" style:width={`${probePct}%`}></div>
          </div>
        </div>
      </div>
    {/if}

    {#if hasRosterGaps}
      <div class={["s0b-row", (rec || probe) && "s0b-subrow"]} data-testid="squad-roster-gaps-bar">
        <div class="s0b-main">
          <span class="ef-badge ef-badge--warn">名册缺口</span>
          <span class="s0b-gap-txt">{gapSummaryText}</span>
        </div>

        <div class="s0b-acts">
          {#if gaps.unownedOperators.length > 0}
            <button
              type="button"
              class="ef-btn ef-btn--xs ef-btn--accent"
              onclick={() => ui.openSubstituteFinder(gaps.unownedOperators[0].slotIndex)}
            >
              <ArrowLeftRight size={11} />
              <span>找已有平替</span>
            </button>
          {/if}
          {#if gaps.unownedWeapons.length > 0 && combatStore.state.weaponPoolMode !== "owned"}
            <button
              type="button"
              class="ef-btn ef-btn--xs"
              onclick={() => combatStore.switchToOwnedWeaponPool()}
            >
              <Sparkles size={11} />
              <span>改用已有武器</span>
            </button>
          {/if}
        </div>
      </div>
    {:else if rosterPrompt}
      <div class={["s0b-row", (rec || probe) && "s0b-subrow"]}>
        <div class="s0b-main">
          <span class="ef-badge ef-badge--auto"><UserCheck size={11} />我的名册</span>
          <span class="s0b-gap-txt">
            当前为「{PROGRESSION_SOURCE_LABELS[rosterPrompt.currentSource]}」，与名册练度存在 {rosterPrompt.diffCount} 项差异
          </span>
        </div>

        <div class="s0b-acts">
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--accent"
            onclick={() => combatStore.setProgressionSource("roster")}
          >
            切至我的名册
          </button>
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--ghost ef-btn--icon"
            aria-label="暂时关闭提示"
            onclick={() => (rosterPromptDismissed = true)}
          >
            <X size={12} />
          </button>
        </div>
      </div>
    {/if}

    {#if hasCrossActions}
      <div class="s0b-row s0b-subrow s0b-foot-row">
        <span class="s0b-foot-lbl">快捷联动</span>
        <div class="s0b-acts">
          {#if gaps.unplannedMembers.length > 0}
            <button
              type="button"
              class="ef-btn ef-btn--xs"
              onclick={() => combatStore.sendSquadToPlanner()}
            >
              <ClipboardList size={11} />
              <span>加入养成规划 ({gaps.unplannedMembers.length})</span>
            </button>
          {/if}
          {#if gaps.essenceQueueableWeapons.length > 0}
            <button
              type="button"
              class="ef-btn ef-btn--xs"
              title="将队伍中未标基质毕业的武器加入刷取清单：{essenceQueueableNames}"
              onclick={() => combatStore.sendSquadWeaponsToEssence()}
            >
              <Sparkles size={11} />
              <span>加入基质刷取 ({gaps.essenceQueueableWeapons.length})</span>
            </button>
          {/if}
        </div>
      </div>
    {/if}
  </div>
{:else if hasCrossActions}
  <div class="s0b-quick-strip" data-testid="squad-quick-links">
    {#if gaps.unplannedMembers.length > 0}
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--ghost s0b-quick-btn"
        onclick={() => combatStore.sendSquadToPlanner()}
      >
        <ClipboardList size={11} />
        <span>加入养成规划 ({gaps.unplannedMembers.length})</span>
      </button>
    {/if}
    {#if gaps.essenceQueueableWeapons.length > 0}
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--ghost s0b-quick-btn"
        title="将队伍中未标基质毕业的武器加入刷取清单：{essenceQueueableNames}"
        onclick={() => combatStore.sendSquadWeaponsToEssence()}
      >
        <Sparkles size={11} />
        <span>加入基质刷取 ({gaps.essenceQueueableWeapons.length})</span>
      </button>
    {/if}
  </div>
{/if}

<style>
  .s0b-wrap {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .s0b-wrap--rec {
    border-color: color-mix(in srgb, var(--accent) 48%, var(--border));
    border-left: 3px solid var(--accent);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--accent-bg) 52%, var(--surface)),
      var(--surface-raised) 55%
    );
  }
  .s0b-wrap--probe {
    border-color: var(--border-strong);
    border-left: 3px solid var(--ink-muted);
    background: var(--surface-raised);
  }
  .s0b-wrap--warn {
    border-color: color-mix(in srgb, var(--warn) 38%, var(--border));
    border-left: 3px solid var(--warn);
    background: color-mix(in srgb, var(--warn-bg) 42%, var(--surface));
  }
  .s0b-wrap--auto {
    border-color: color-mix(in srgb, var(--auto) 35%, var(--border));
    border-left: 3px solid var(--auto);
    background: color-mix(in srgb, var(--auto-bg) 35%, var(--surface));
  }
  .s0b-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem 0.75rem;
    padding: 0.48rem 0.75rem;
  }
  .s0b-subrow {
    border-top: 1px solid var(--border-subtle);
    padding: 0.36rem 0.75rem;
    background: color-mix(in srgb, var(--surface) 65%, transparent);
  }
  .s0b-foot-row {
    justify-content: flex-end;
    gap: 0.5rem;
  }
  .s0b-foot-lbl {
    font-size: 0.656rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .s0b-main {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.55rem;
    min-width: 0;
    flex: 1;
  }
  .s0b-acts {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
    flex-shrink: 0;
  }
  .s0b-copy {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem 0.6rem;
    min-width: 0;
    font-size: 0.78rem;
    color: var(--ink);
  }
  .s0b-lead,
  .s0b-op,
  .s0b-probe-lead,
  .s0b-probe-cur {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
  }
  .s0b-lead { font-weight: 600; }
  .s0b-op strong { font-weight: 700; color: var(--ink); }
  .s0b-gap-txt { font-size: 0.74rem; color: var(--ink-secondary); font-weight: 500; }
  .s0b-metric {
    display: inline-flex;
    align-items: baseline;
    gap: 0.25rem;
    font-size: 0.75rem;
    color: var(--ink-secondary);
  }
  .s0b-gain { font-size: 0.9rem; font-weight: 800; color: var(--accent-text); }
  .s0b-chips {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem;
  }
  .s0b-btn { flex-shrink: 0; }
  .s0b-probe-lead {
    font-size: 0.75rem;
    color: var(--ink);
  }
  .s0b-probe-lead strong { font-weight: 600; }
  .s0b-spin {
    display: inline-flex;
    color: var(--accent-text);
  }
  .s0b-probe-cur {
    font-size: 0.72rem;
    color: var(--ink-secondary);
  }
  .s0b-probe-prog {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    flex-shrink: 0;
  }
  .s0b-probe-count {
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .s0b-meter {
    width: 4.5rem;
    background: color-mix(in srgb, var(--border-strong) 45%, var(--surface-subtle));
  }
  .s0b-quick-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 0.25rem 0.4rem;
    margin-top: -0.25rem;
  }
  .s0b-quick-btn {
    color: var(--ink-muted);
    font-weight: 500;
  }
  @media (max-width: 639px) {
    .s0b-btn { width: 100%; }
    .s0b-probe-prog { width: 100%; justify-content: space-between; }
    .s0b-meter { flex: 1; }
  }
</style>
