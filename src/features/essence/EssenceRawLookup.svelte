<script lang="ts">
  import { Check, Plus } from "@lucide/svelte";
  import {
    ESSENCE_TERMS_BY_TYPE,
    lookupWeaponsByTerms,
    termName,
  } from "#lib/essence-data";
  import { resolveOperatorName } from "#lib/operators.gen";
  import { account } from "#stores/account.svelte";
  import { ItemIconBox, OperatorAvatar, rarityColorVar } from "#ui/index";

  let {
    equippedOwnerByWeapon,
  }: {
    equippedOwnerByWeapon: Map<string, { name: string; weaponLevel: number }>;
  } = $props();

  let lookupPrim = $state("");
  let lookupSec = $state("");
  let lookupSkill = $state("");

  const gradSet = $derived(new Set(account.essenceState.graduatedWeaponIds));
  const selectedSet = $derived(new Set(account.essenceState.selectedWeaponIds));
  const matches = $derived(lookupWeaponsByTerms(lookupPrim, lookupSec, lookupSkill));
</script>

<div class="rl-body">
  <div class="rl-head">
    <span>点选无瑕基质上的 1-3 条属性，立即核对它是哪把武器的完美三词条毕业基质：</span>
    {#if lookupPrim || lookupSec || lookupSkill}
      <button type="button" class="rl-clear" onclick={() => { lookupPrim = ""; lookupSec = ""; lookupSkill = ""; }}>
        清空已选
      </button>
    {/if}
  </div>

  <div class="rl-groups">
    <div>
      <div class="rl-label">基础属性</div>
      <div class="rl-pills">
        {#each ESSENCE_TERMS_BY_TYPE.prim as t (t.id)}
          <button
            type="button"
            class={["rl-pill", lookupPrim === t.id && "is-dark"]}
            onclick={() => (lookupPrim = lookupPrim === t.id ? "" : t.id)}
          >
            {t.name}
          </button>
        {/each}
      </div>
    </div>
    <div>
      <div class="rl-label">附加属性</div>
      <div class="rl-pills">
        {#each ESSENCE_TERMS_BY_TYPE.sec as t (t.id)}
          <button
            type="button"
            class={["rl-pill", lookupSec === t.id && "is-dark"]}
            onclick={() => (lookupSec = lookupSec === t.id ? "" : t.id)}
          >
            {t.name}
          </button>
        {/each}
      </div>
    </div>
    <div>
      <div class="rl-label">技能属性</div>
      <div class="rl-pills">
        {#each ESSENCE_TERMS_BY_TYPE.skill as t (t.id)}
          <button
            type="button"
            class={["rl-pill", lookupSkill === t.id && "is-accent"]}
            onclick={() => (lookupSkill = lookupSkill === t.id ? "" : t.id)}
          >
            {t.name}
          </button>
        {/each}
      </div>
    </div>
  </div>

  <div class="rl-results">
    {#if !lookupPrim && !lookupSec && !lookupSkill}
      <div class="rl-hint">请在上方点选至少 1 条词条。</div>
    {:else if matches.length === 0}
      <div class="ef-empty">当前版本没有任何武器同时需要这组三词条，可放心作为狗粮消耗。</div>
    {:else}
      <div class="rl-ok">匹配到 {matches.length} 把完美契合武器（建议上锁保留）：</div>
      <div class="rl-grid">
        {#each matches as w (w.id)}
          {const isTarget = $derived(selectedSet.has(w.id))}
          {const isGrad = $derived(gradSet.has(w.id))}
          {const rawSigId = $derived(w.signatureFor[0] ?? w.recommendedFor[0])}
          {const sigOp = $derived(equippedOwnerByWeapon.get(w.id)?.name ?? (rawSigId ? resolveOperatorName(rawSigId) : undefined))}
          <div class="rl-card">
            <div class="rl-card-left">
              <ItemIconBox icon={w.icon} name={w.name} rarity={w.rarity} />
              <div class="rl-card-meta">
                <div class="rl-card-title">
                  <strong class="ef-trunc">{w.name}</strong>
                  <span class="tabular-nums" style:color={rarityColorVar(w.rarity)}>{w.rarity}★</span>
                  {#if sigOp}
                    <button type="button" class="rl-op-chip" onclick={() => account.inspectOperator(sigOp)}>
                      <OperatorAvatar name={sigOp} size="xs" /><span>{sigOp}</span>
                    </button>
                  {/if}
                  {#if isTarget && !isGrad}<span class="ef-badge ef-badge--accent">待刷目标</span>{/if}
                </div>
                <div class="rl-terms">{w.terms.map(termName).join(" + ")}</div>
              </div>
            </div>
            <div class="rl-card-btns">
              <button
                type="button"
                class={["ef-btn ef-btn--xs", isGrad && "ef-badge--ok"]}
                onclick={() => account.toggleWeaponEssenceGraduated(w.id)}
              >
                <Check size={11} /><span>{isGrad ? "已毕业" : "出货毕业"}</span>
              </button>
              {#if !isTarget && !isGrad}
                <button type="button" class="ef-btn ef-btn--xs" onclick={() => account.toggleWeaponInEssenceList(w.id)}>
                  <Plus size={11} /><span>待刷</span>
                </button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .rl-body { display: flex; flex-direction: column; gap: 1rem; padding: 1rem; font-size: 0.75rem; }
  .rl-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; color: var(--ink-secondary); font-weight: 500; }
  .rl-clear { border: 0; background: transparent; color: var(--ink-muted); font-size: 0.75rem; flex-shrink: 0; }
  .rl-clear:hover { color: var(--ink); text-decoration: underline; }
  .rl-groups { display: flex; flex-direction: column; gap: 0.75rem; }
  .rl-label { margin-bottom: 0.375rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .rl-pills { display: flex; flex-wrap: wrap; gap: 0.375rem; }
  .rl-pill {
    height: 1.75rem; padding: 0 0.625rem; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface-subtle);
    color: var(--ink-secondary); font-size: 0.75rem; font-weight: 500;
  }
  .rl-pill:hover { border-color: var(--border-strong); color: var(--ink); }
  .rl-pill.is-dark { border-color: var(--ink); background: var(--ink); color: var(--surface); font-weight: 600; }
  .rl-pill.is-accent { border-color: var(--accent); background: var(--accent-bright); color: var(--accent-ink); font-weight: 700; }
  .rl-results { padding-top: 0.75rem; border-top: 1px solid var(--border-subtle); display: flex; flex-direction: column; gap: 0.5rem; }
  .rl-hint { padding: 1rem; text-align: center; color: var(--ink-muted); }
  .rl-ok { font-size: 0.6875rem; font-weight: 600; color: var(--ok); }
  .rl-grid { display: grid; grid-template-columns: 1fr; gap: 0.5rem; }
  @media (min-width: 640px) { .rl-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .rl-card {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-raised);
  }
  .rl-card-left { display: flex; align-items: center; gap: 0.625rem; min-width: 0; }
  .rl-card-meta { min-width: 0; }
  .rl-card-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .rl-op-chip { display: inline-flex; align-items: center; gap: 0.25rem; padding: 1px 5px; border: 0; border-radius: 3px; background: var(--surface-subtle); font-size: 0.625rem; color: var(--ink-secondary); }
  .rl-terms { margin-top: 2px; font-size: 0.6875rem; color: var(--ink-muted); }
  .rl-card-btns { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
</style>
