<script lang="ts">
  import { Check, CheckCircle2, Plus } from "@lucide/svelte";
  import EnemyAvatar from "#lib/components/game/EnemyAvatar.svelte";
  import { matchBossIdsInText } from "#lib/components/game/enemy-avatar";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { getEssenceCatalog, termName } from "#lib/domains/essence/catalog";
  import { groupWeaponsByEssence } from "#lib/domains/essence/route";
  import { formatDijiangGoal } from "#lib/i18n/dijiang";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { usePlannerUi } from "./context";

  const ui = usePlannerUi();
  const summary = $derived(ui.summary);
  const activeQueueWeaponIds = $derived(ui.activeQueueWeaponIds);
  const queueOwnersByWeapon = $derived(ui.queueOwnersByWeapon);
  const queueEssenceStops = $derived(ui.queueEssenceStops);
  const essenceGradSet = $derived(ui.essenceGradSet);
  const missingInEssenceWeaponIds = $derived(ui.missingInEssenceWeaponIds);

  const essenceIcon = $derived(getItemPicture(getEssenceCatalog().essenceIcon));
  const pendingWeaponCount = $derived(
    activeQueueWeaponIds.filter((id) => !essenceGradSet.has(id)).length,
  );
  const growKinds = $derived([
    { label: formatDijiangGoal("crystal"), key: "crystal" as const, plots: dijiangStore.config.grow.crystal },
    { label: formatDijiangGoal("fungus"), key: "fungus" as const, plots: dijiangStore.config.grow.fungus },
    { label: formatDijiangGoal("mineral"), key: "mineral" as const, plots: dijiangStore.config.grow.mineral },
  ]);
</script>

{#if summary.dungeonPlan.length === 0}
  <div class="ef-empty fr-empty">无需刷取任何协议空间或危境再现副本。</div>
{:else}
  <div class="fr-dg-head">
    <span>副本与首领 / 缺口明细</span>
    <span>把数</span>
    <span>理智</span>
  </div>
  <div class="fr-list">
    {#each summary.dungeonPlan as d (d.name)}
      <div class="fr-dg-row">
        <div class="fr-dg-info">
          <div class="fr-dg-title">
            {#each matchBossIdsInText(d.name) as bid (bid)}
              <EnemyAvatar enemyId={bid} size="xs" />
            {/each}
            {#if d.icons?.length}
              {#each d.icons as ic (ic)}
                <EnhancedImg picture={getItemPicture(ic)} alt="" class="fr-mini-ic" />
              {/each}
            {/if}
            <strong>{d.name}</strong>
          </div>
          <div class="fr-dg-detail">{d.detail}</div>
          {#if d.altNote}<div class="fr-muted">{d.altNote}</div>{/if}
        </div>
        <div class="fr-dg-num tabular-nums">{d.runs} 把</div>
        <div class="fr-dg-san tabular-nums">{d.sanity}</div>
      </div>
    {/each}
  </div>
{/if}

{#if activeQueueWeaponIds.length > 0}
  <section class="fr-sec">
    <div class="fr-row">
      <span class="fr-ess-title">
        <EnhancedImg picture={essenceIcon} alt="基质" class="fr-mini-ic" />
        <span>专武基质刷取路线</span>
        <span class="ef-badge tabular-nums">
          待刷 {pendingWeaponCount} / {activeQueueWeaponIds.length}
        </span>
      </span>
      {#if missingInEssenceWeaponIds.length > 0}
        <button
          type="button"
          class="ef-btn ef-btn--xs"
          onclick={() => essenceStore.mergeWeapons(missingInEssenceWeaponIds)}
        >
          <Plus size={11} />全部并入 (+{missingInEssenceWeaponIds.length})
        </button>
      {/if}
    </div>

    {#if queueEssenceStops.length === 0}
      <div class="ef-banner ef-banner--ok ef-banner--center" role="status">
        <CheckCircle2 size={14} />
        <span>当前队列中的所有配套武器均已标为基质毕业</span>
      </div>
    {:else}
      <div class="fr-stops">
        {#each queueEssenceStops as st, sIdx (`${st.spot.id}:${st.plan.lockKind}:${st.plan.lockTermId}:${st.plan.primThree.join(",")}`)}
          <div class="ef-subcard fr-stop-card">
            <div class="fr-row">
              <div class="fr-dg-title">
                <span class="ef-badge ef-badge--solid-accent tabular-nums">
                  {queueEssenceStops.length > 1 ? `方案 ${sIdx + 1}` : "最优"}
                </span>
                <strong>{st.spot.fullName}</strong>
                <span class="ef-badge">
                  <EnhancedImg
                    picture={getItemPicture(st.spot.ticketIcon)}
                    alt={st.spot.ticketName}
                    class="fr-tiny-ic"
                  />
                  {st.spot.region}
                </span>
              </div>
              <span class="fr-prob tabular-nums">
                {(st.plan.hitProbPerDrop * 100).toFixed(2)}% / 金
              </span>
            </div>

            <div class="fr-plan-line">
              <span>基础 3 选 <strong>{st.plan.primThree.map(termName).join(" / ")}</strong></span>
              <span class="ef-divider-slash">/</span>
              <span>锁定{st.plan.lockKind === "sec" ? "附加" : "技能"}</span>
              <span class="ef-badge ef-badge--accent">{termName(st.plan.lockTermId)}</span>
            </div>

            <div class="fr-chips">
              {#each st.plan.matchedTargets as w (w.id)}
                {const owners = $derived(queueOwnersByWeapon.get(w.id) ?? [])}
                <button
                  type="button"
                  class="ef-btn ef-btn--xs"
                  onclick={() => essenceStore.toggleGraduated(w.id)}
                >
                  <EnhancedImg picture={getWeaponPicture(w.icon)} alt={w.name} class="fr-tiny-ic" />
                  <span>{w.name}</span>
                  {#if owners[0]}<span class="fr-muted">({owners.join("/")})</span>{/if}
                  <Check size={11} />
                </button>
              {/each}
            </div>

            {#if st.plan.bonusWeapons.length > 0}
              {const bonusGroups = $derived(groupWeaponsByEssence(st.plan.bonusWeapons))}
              <div class="fr-bonus-list">
                <span class="fr-muted">顺带勿拆：</span>
                {#each bonusGroups.slice(0, 3) as g (g.key)}
                  <span class="fr-bonus-entry">
                    <span class="fr-bonus-terms">{g.terms.map(termName).join("/")}</span>
                    <span class="fr-muted">→ {g.weapons.map((bw) => `${bw.name}(${bw.rarity}★)`).join("、")}</span>
                  </span>
                {/each}
                {#if bonusGroups.length > 3}
                  <span class="fr-muted">等 {bonusGroups.length} 种基质</span>
                {/if}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </section>
{/if}

<section class="fr-sec">
  <div class="fr-row">
    <strong class="fr-label">帝江号基建协同</strong>
    {#if summary.recommendedMfg || summary.recommendedGrow}
      <div class="fr-rec-btns">
        {#if summary.recommendedMfg}
          <button
            type="button"
            class="ef-btn ef-btn--xs"
            onclick={() => dijiangStore.applyRecommendedMfg(summary.recommendedMfg!)}
          >
            按缺口调制造：{summary.recommendedMfgLabel}
          </button>
        {/if}
        {#if summary.recommendedGrow}
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--accent"
            onclick={() => dijiangStore.applyRecommendedGrow(summary.recommendedGrow!)}
          >
            按缺口调培养舱：{summary.recommendedGrowLabel}
          </button>
        {/if}
      </div>
    {/if}
  </div>

  <div class="fr-grow-grid">
    {#each growKinds as g (g.key)}
      {const hrs = $derived(summary.growBaseHoursByKind[g.key])}
      {const days = $derived(summary.growDaysByKind[g.key])}
      {const status = $derived(summary.growStatusByKind[g.key])}
      {const reqLv = $derived(summary.growRequiredLevelByKind[g.key])}
      <div class="ef-subcard fr-grow-cell">
        <div class="fr-row fr-muted">
          <span>{g.label}</span>
          <span>{g.plots} 地块</span>
        </div>
        <div class={["fr-grow-val font-display-num", (status === "insufficient_level" || status === "unassigned_plots" || status === "zero_output") && "is-warn"]}>
          {#if hrs <= 0}
            0 天
          {:else if status === "insufficient_level"}
            需 Lv.{reqLv}
          {:else if status === "unassigned_plots"}
            未排地块
          {:else if status === "zero_output"}
            0 产出
          {:else if status === "unsolved" || days === null}
            {#if dijiangStore.busy}
              <span class="ef-skel fr-skel"></span>
            {:else}
              --
            {/if}
          {:else}
            {days.toFixed(1)} 天
          {/if}
        </div>
      </div>
    {/each}
  </div>
</section>

<style>
  .fr-empty { margin: 0.875rem; }
  .fr-dg-head { display: grid; grid-template-columns: 1fr 3.5rem 3.25rem; gap: 0.5rem; padding: 0.375rem 0.875rem; background: color-mix(in srgb, var(--surface-subtle) 75%, transparent); font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .fr-dg-head span:nth-child(n+2) { text-align: right; }
  .fr-list { display: flex; flex-direction: column; }
  .fr-dg-row { display: grid; grid-template-columns: 1fr 3.5rem 3.25rem; gap: 0.5rem; align-items: start; padding: 0.625rem 0.875rem; border-top: 1px solid var(--border-subtle); font-size: 0.75rem; }
  .fr-dg-info { min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .fr-dg-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.75rem; color: var(--ink); }
  .fr-dg-detail { font-size: 0.6875rem; color: var(--ink-secondary); }
  .fr-dg-num { text-align: right; font-weight: 600; color: var(--ink); }
  .fr-dg-san { text-align: right; color: var(--ink-secondary); }
  :global(.fr-mini-ic) { width: 1rem; height: 1rem; object-fit: contain; }
  :global(.fr-tiny-ic) { width: 0.85rem; height: 0.85rem; object-fit: contain; }
  .fr-sec { display: flex; flex-direction: column; gap: 0.5rem; padding: 0.625rem 0.875rem; border-top: 1px solid var(--border-subtle); font-size: 0.75rem; }
  .fr-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.45rem; }
  .fr-label { font-weight: 600; color: var(--ink-secondary); }
  .fr-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .fr-ess-title { display: inline-flex; align-items: center; gap: 0.35rem; font-weight: 600; color: var(--ink); }
  .fr-stops { display: flex; flex-direction: column; gap: 0.5rem; }
  .fr-stop-card { display: flex; flex-direction: column; gap: 0.45rem; }
  .fr-prob { font-size: 0.6875rem; font-weight: 700; color: var(--ok); }
  .fr-plan-line { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .fr-plan-line strong { color: var(--ink); }
  .fr-chips { display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .fr-bonus-list { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.2rem 0.55rem; font-size: 0.6875rem; }
  .fr-bonus-entry { display: inline-flex; flex-wrap: wrap; align-items: baseline; gap: 0.2rem; }
  .fr-bonus-terms { color: var(--ink-secondary); font-weight: 600; }
  .fr-rec-btns { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; }
  .fr-grow-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(6.25rem, 1fr)); gap: 0.5rem; }
  .fr-grow-cell { padding: 0.5rem 0.625rem; }
  .fr-grow-val { margin-top: 0.25rem; font-size: 1rem; font-weight: 600; color: var(--ink); }
  .fr-grow-val.is-warn { font-size: 0.8125rem; color: var(--warn); }
  .fr-skel { width: 3rem; height: 1rem; }
</style>
