<script lang="ts">
  import { AlertTriangle, Check, RotateCcw } from "@lucide/svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import type {
    SklandApplyOptions,
    SklandSyncPreview,
  } from "#lib/domains/integrations/skland-parser";

  let {
    preview,
    busy = false,
    resetLabel = "重新获取",
    onApply,
    onReset,
  }: {
    preview: SklandSyncPreview;
    busy?: boolean;
    resetLabel?: string;
    onApply: (options: SklandApplyOptions) => void | Promise<void>;
    onReset?: () => void;
  } = $props();

  let syncOperators = $state(true);
  let replaceUnlistedOperators = $state(false);
  let syncWeapons = $state(true);
  let syncInventory = $state(true);
  let syncFacilities = $state(true);

  $effect(() => {
    syncOperators = preview.operators.length > 0;
    replaceUnlistedOperators = preview.rosterComplete && preview.operators.length > 0;
    syncWeapons = preview.weapons.length > 0;
    syncInventory = preview.inventoryItemCount > 0;
    syncFacilities = preview.facilityLevels !== null;
  });

  const selectedSectionCount = $derived(
    Number(syncOperators && preview.operators.length > 0) +
      Number(syncWeapons && preview.weapons.length > 0) +
      Number(syncInventory && preview.inventoryItemCount > 0) +
      Number(syncFacilities && preview.facilityLevels !== null),
  );

  const hasSelectedSection = $derived(selectedSectionCount > 0);

  const roleServerLabel = $derived.by(() => {
    const role = preview.role;
    if (!role) return "";
    if (role.channelName && (!role.serverName || role.serverName.toLowerCase() === "china")) {
      return role.channelName;
    }
    return role.serverName || role.channelName || "";
  });

  function submit() {
    if (!hasSelectedSection || busy) return;
    void onApply({
      syncOperators: syncOperators && preview.operators.length > 0,
      replaceUnlistedOperators:
        syncOperators && replaceUnlistedOperators && preview.rosterComplete,
      syncWeapons: syncWeapons && preview.weapons.length > 0,
      syncInventory: syncInventory && preview.inventoryItemCount > 0,
      syncFacilities: syncFacilities && preview.facilityLevels !== null,
    });
  }
</script>

<div class="sp-wrap">
  {#if preview.role}
    <div class="sp-role-bar">
      <div class="sp-role-identity">
        <div class="sp-role-head">
          <strong class="sp-role-name">{preview.role.nickname}</strong>
          {#if roleServerLabel}
            <span class="ef-badge">{roleServerLabel}</span>
          {/if}
          {#if preview.role.level > 0}
            <span class="ef-badge tabular-nums">Lv.{preview.role.level}</span>
          {/if}
          {#if preview.role.curStamina != null && preview.role.maxStamina != null}
            <span class="ef-badge tabular-nums">
              理智 {preview.role.curStamina}/{preview.role.maxStamina}
            </span>
          {/if}
        </div>
        {#if preview.role.roleId}
          <span class="sp-role-uid tabular-nums">UID {preview.role.roleId}</span>
        {/if}
      </div>
      {#if onReset}
        <button type="button" class="ef-btn ef-btn--xs" disabled={busy} onclick={onReset}>
          <RotateCcw size={12} />
          <span>{resetLabel}</span>
        </button>
      {/if}
    </div>
  {:else if onReset}
    <div class="sp-role-bar">
      <span class="ef-badge">森空岛原始 JSON</span>
      <button type="button" class="ef-btn ef-btn--xs" disabled={busy} onclick={onReset}>
        <RotateCcw size={12} />
        <span>{resetLabel}</span>
      </button>
    </div>
  {/if}

  {#if preview.operators.length > 0 && !preview.rosterComplete}
    <div class="ef-banner ef-banner--warn">
      <AlertTriangle size={14} />
      <span>
        森空岛仅返回展示干员，本次将只合并更新已列出的干员，不会清除其他干员持有状态。
      </span>
    </div>
  {/if}

  <div class="ef-list sp-sections">
    <div class={["sp-row", preview.operators.length === 0 && "is-empty"]}>
      <div class="sp-row-text">
        <div class="sp-row-head">
          <strong>干员名册</strong>
          <span class="ef-badge tabular-nums">{preview.operators.length} 名</span>
        </div>
        <span class="sp-row-meta">
          {preview.operators.length > 0
            ? "等级、精阶、潜能、技能、装备武器与基建技能节点"
            : "本次数据不含干员名册"}
        </span>
      </div>
      <Switch
        checked={syncOperators && preview.operators.length > 0}
        disabled={preview.operators.length === 0 || busy}
        ariaLabel="同步干员名册"
        onchange={(v) => (syncOperators = v)}
      />
    </div>

    {#if syncOperators && preview.operators.length > 0 && preview.rosterComplete}
      <div class="sp-row sp-row--sub">
        <div class="sp-row-text">
          <div class="sp-row-head">
            <span>将未列出的干员标为未持有</span>
          </div>
          <span class="sp-row-meta">以完整名册校准持有列表（管理员始终保留）</span>
        </div>
        <Switch
          checked={replaceUnlistedOperators}
          disabled={busy}
          ariaLabel="将未列出的干员标为未持有"
          onchange={(v) => (replaceUnlistedOperators = v)}
        />
      </div>
    {/if}

    <div class={["sp-row", preview.weapons.length === 0 && "is-empty"]}>
      <div class="sp-row-text">
        <div class="sp-row-head">
          <strong>武器库</strong>
          <span class="ef-badge tabular-nums">{preview.weapons.length} 把</span>
        </div>
        <span class="sp-row-meta">
          {preview.weapons.length > 0
            ? "突破阶段、等级与潜能，保留本地已记录的基质阶数"
            : "本次数据不含武器进度"}
        </span>
      </div>
      <Switch
        checked={syncWeapons && preview.weapons.length > 0}
        disabled={preview.weapons.length === 0 || busy}
        ariaLabel="同步武器库"
        onchange={(v) => (syncWeapons = v)}
      />
    </div>

    <div class={["sp-row", preview.inventoryItemCount === 0 && "is-empty"]}>
      <div class="sp-row-text">
        <div class="sp-row-head">
          <strong>材料仓库</strong>
          <span class="ef-badge tabular-nums">{preview.inventoryItemCount} 项</span>
        </div>
        <span class="sp-row-meta">
          {preview.inventoryItemCount > 0
            ? "同步养成材料库存（折金票按万、经验书折算为 1 万经验单位）"
            : "本次数据不含材料库存"}
        </span>
      </div>
      <Switch
        checked={syncInventory && preview.inventoryItemCount > 0}
        disabled={preview.inventoryItemCount === 0 || busy}
        ariaLabel="同步材料仓库"
        onchange={(v) => (syncInventory = v)}
      />
    </div>

    <div class={["sp-row", preview.facilityLevels === null && "is-empty"]}>
      <div class="sp-row-text">
        <div class="sp-row-head">
          <strong>帝江号设施等级</strong>
          {#if preview.facilityLevels}
            <span class="ef-badge tabular-nums">中枢 Lv.{preview.facilityLevels.center}</span>
          {/if}
        </div>
        <span class="sp-row-meta">
          {#if preview.facilityLevels}
            制造舱 Lv.{preview.facilityLevels.mfg1} / Lv.{preview.facilityLevels.mfg2}，培养舱
            {preview.facilityLevels.grow > 0 ? `Lv.${preview.facilityLevels.grow}` : "关闭"}，会客室
            {preview.facilityLevels.guest > 0 ? `Lv.${preview.facilityLevels.guest}` : "关闭"}
          {:else}
            本次数据不含帝江号舱室等级
          {/if}
        </span>
      </div>
      <Switch
        checked={syncFacilities && preview.facilityLevels !== null}
        disabled={preview.facilityLevels === null || busy}
        ariaLabel="同步帝江号设施等级"
        onchange={(v) => (syncFacilities = v)}
      />
    </div>
  </div>

  {#if preview.unmatchedOperators.length > 0 || preview.unmatchedWeapons.length > 0}
    <p class="sp-unmatched">
      已跳过暂未收录项：
      {#if preview.unmatchedOperators.length > 0}
        干员 {preview.unmatchedOperators.join("、")}
      {/if}
      {#if preview.unmatchedOperators.length > 0 && preview.unmatchedWeapons.length > 0}；{/if}
      {#if preview.unmatchedWeapons.length > 0}
        武器 {preview.unmatchedWeapons.join("、")}
      {/if}
    </p>
  {/if}

  <div class="sp-actions">
    <span class="sp-summary tabular-nums">
      {hasSelectedSection ? `已选 ${selectedSectionCount} 项分区` : "请至少勾选一项分区"}
    </span>
    <button
      type="button"
      class="ef-btn ef-btn--primary"
      disabled={!hasSelectedSection || busy}
      onclick={submit}
    >
      <Check size={14} />
      <span>{busy ? "正在写入..." : "确认同步到本地"}</span>
    </button>
  </div>
</div>

<style>
  .sp-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .sp-role-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem 0.75rem;
    padding: 0.75rem 0.875rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface-raised);
  }
  .sp-role-identity {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    min-width: 0;
  }
  .sp-role-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
  }
  .sp-role-name {
    font-size: 0.9375rem;
    font-weight: 700;
    color: var(--ink);
  }
  .sp-role-uid {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.75rem;
    color: var(--ink-secondary);
  }
  .sp-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.65rem 0.8rem;
  }
  .sp-row.is-empty {
    opacity: 0.52;
  }
  .sp-row--sub {
    padding-left: 1.5rem;
    background: var(--surface-subtle);
  }
  .sp-row-text {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
  }
  .sp-row-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.8125rem;
    color: var(--ink);
  }
  .sp-row-meta {
    font-size: 0.6875rem;
    color: var(--ink-muted);
    line-height: 1.45;
  }
  .sp-unmatched {
    margin: 0;
    font-size: 0.6875rem;
    color: var(--ink-muted);
    line-height: 1.5;
  }
  .sp-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding-top: 0.125rem;
  }
  .sp-summary {
    font-size: 0.75rem;
    color: var(--ink-muted);
  }
</style>
