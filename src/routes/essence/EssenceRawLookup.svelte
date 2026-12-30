<script lang="ts">
  import { Check, Plus } from "@lucide/svelte";
  import { getEssenceTermsByType, termName } from "#lib/domains/essence/catalog";
  import { lookupWeaponsByTerms } from "#lib/domains/essence/route";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { operatorAtlasHref, weaponHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import WeaponSourceBadge from "#lib/components/game/WeaponSourceBadge.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import FilterChipBar, { type FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { rarityColorVar } from "#lib/utils/format";
  import type { EquippedWeaponOwner } from "./EssenceWeaponRow.svelte";

  let {
    equippedOwnersByWeapon,
  }: {
    equippedOwnersByWeapon: Map<string, EquippedWeaponOwner[]>;
  } = $props();

  let lookupPrim = $state("");
  let lookupSec = $state("");
  let lookupSkill = $state("");

  const termsByType = $derived(getEssenceTermsByType());
  const primOptions = $derived<FilterChipOption[]>(
    termsByType.prim.map((t) => ({ key: t.id, label: t.name })),
  );
  const secOptions = $derived<FilterChipOption[]>(
    termsByType.sec.map((t) => ({ key: t.id, label: t.name })),
  );
  const skillOptions = $derived<FilterChipOption[]>(
    termsByType.skill.map((t) => ({ key: t.id, label: t.name })),
  );
  const gradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const selectedSet = $derived(new Set(essenceStore.selectedWeaponIds));
  const matches = $derived(lookupWeaponsByTerms(lookupPrim, lookupSec, lookupSkill));
</script>

<div class="rl-body">
  <div class="rl-head">
    <span>点选无瑕基质上的 1-3 条属性，核对对应武器的完美三词条毕业胚子：</span>
    {#if lookupPrim || lookupSec || lookupSkill}
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--ghost"
        onclick={() => {
          lookupPrim = "";
          lookupSec = "";
          lookupSkill = "";
        }}
      >
        清空已选
      </button>
    {/if}
  </div>

  <div class="rl-groups">
    <div>
      <div class="rl-label">基础属性</div>
      <FilterChipBar
        bind:value={lookupPrim}
        options={primOptions}
        deselectable
        wrap
        ariaLabel="基础属性筛选"
      />
    </div>
    <div>
      <div class="rl-label">附加属性</div>
      <FilterChipBar
        bind:value={lookupSec}
        options={secOptions}
        deselectable
        wrap
        ariaLabel="附加属性筛选"
      />
    </div>
    <div>
      <div class="rl-label">技能属性</div>
      <FilterChipBar
        bind:value={lookupSkill}
        options={skillOptions}
        deselectable
        wrap
        tone="accent"
        ariaLabel="技能属性筛选"
      />
    </div>
  </div>

  <div class="rl-results">
    {#if !lookupPrim && !lookupSec && !lookupSkill}
      <div class="ef-empty">请在上方点选至少 1 条词条。</div>
    {:else if matches.length === 0}
      <div class="ef-empty">当前版本没有任何武器同时需要这组三词条，可放心作为狗粮消耗。</div>
    {:else}
      <div class="rl-ok" role="status">匹配到 {matches.length} 把完美契合武器（建议上锁保留）：</div>
      <div class="ef-grid-2 rl-grid">
        {#each matches as w (w.id)}
          {const isTarget = $derived(selectedSet.has(w.id))}
          {const isGrad = $derived(gradSet.has(w.id))}
          {const owners = $derived(equippedOwnersByWeapon.get(w.id) ?? [])}
          {const fallbackOpId = $derived(w.signatureFor[0] ?? w.recommendedFor[0] ?? null)}
          {const fallbackOpName = $derived(fallbackOpId ? OPERATOR_META[fallbackOpId].name : undefined)}
          <div class="rl-card">
            <div class="rl-card-left">
              <ItemIconBox picture={getWeaponPicture(w.icon)} name={w.name} rarity={w.rarity} size="md" />
              <div class="rl-card-meta">
                <div class="rl-card-title">
                  {#if w.foresight}
                    <strong class="ef-trunc">{w.name}</strong>
                    <span class="ef-badge ef-badge--accent">前瞻</span>
                  {:else}
                    <a href={weaponHref(w.id)} class="rl-wpn-link ef-trunc">
                      <strong>{w.name}</strong>
                    </a>
                  {/if}
                  <span class="tabular-nums" style:color={rarityColorVar(w.rarity)}>{w.rarity}★</span>
                  <WeaponSourceBadge source={w.obtainSource} compact />
                  {#if w.foresight && w.foresightOwners?.length}
                    {#each w.foresightOwners as owner (owner.id)}
                      {const ownerPic = $derived(getOperatorPicture(owner.portrait))}
                      <span class="ef-badge rl-op-chip">
                        {#if ownerPic}
                          <EnhancedImg picture={ownerPic} alt="" class="rl-fs-av" />
                        {/if}
                        <span>{owner.name}</span>
                      </span>
                    {/each}
                  {:else if owners.length > 0}
                    {#each owners.slice(0, 2) as owner (owner.operatorId)}
                      <a href={operatorAtlasHref(owner.operatorId)} class="ef-chip-link rl-op-chip">
                        <OperatorAvatar name={owner.operatorId} size="xs" /><span>{owner.name}</span>
                      </a>
                    {/each}
                    {#if owners.length > 2}
                      <span class="ef-badge">+{owners.length - 2}</span>
                    {/if}
                  {:else if fallbackOpId && fallbackOpName}
                    <a href={operatorAtlasHref(fallbackOpId)} class="ef-chip-link rl-op-chip">
                      <OperatorAvatar name={fallbackOpId} size="xs" /><span>{fallbackOpName}</span>
                    </a>
                  {/if}
                  {#if isTarget && !isGrad}<span class="ef-badge ef-badge--accent">待刷目标</span>{/if}
                </div>
                <div class="rl-terms">{w.terms.map(termName).join(" + ")}</div>
              </div>
            </div>
            <div class="rl-card-btns">
              <button
                type="button"
                aria-pressed={isGrad}
                class={["ef-btn ef-btn--xs", isGrad && "ef-btn--ok"]}
                onclick={() => essenceStore.toggleGraduated(w.id)}
              >
                <Check size={11} /><span>{isGrad ? "已毕业" : "出货毕业"}</span>
              </button>
              {#if !isTarget && !isGrad}
                <button
                  type="button"
                  class="ef-btn ef-btn--xs"
                  onclick={() => essenceStore.toggleSelected(w.id)}
                >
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
  .rl-groups { display: flex; flex-direction: column; gap: 0.75rem; }
  .rl-label { margin-bottom: 0.375rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .rl-results { padding-top: 0.75rem; border-top: 1px solid var(--border-subtle); display: flex; flex-direction: column; gap: 0.5rem; }
  .rl-ok { font-size: 0.6875rem; font-weight: 600; color: var(--ok); }
  .rl-grid { gap: 0.5rem; }
  .rl-card { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.625rem; border-radius: var(--radius-sm); border: 1px solid var(--border); background: var(--surface-raised); }
  .rl-card-left { display: flex; align-items: center; gap: 0.625rem; min-width: 0; }
  .rl-card-meta { min-width: 0; }
  .rl-card-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .rl-wpn-link { color: inherit; text-decoration: none; }
  .rl-wpn-link:hover { text-decoration: underline; text-underline-offset: 2px; }
  .rl-op-chip { font-size: 0.625rem; padding: 1px 5px 1px 2px; }
  :global(.rl-fs-av) { width: 1rem; height: 1rem; border-radius: var(--radius-xs); object-fit: cover; object-position: top; }
  .rl-terms { margin-top: 2px; font-size: 0.6875rem; color: var(--ink-muted); }
  .rl-card-btns { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
</style>
