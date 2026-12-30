<script lang="ts">
  import {
    ArrowRight,
    Building2,
    Camera,
    Crosshair,
    Download,
    Package,
    RefreshCw,
    Shield,
    Swords,
    TrendingUp,
    Users,
  } from "@lucide/svelte";
  import type { Component } from "svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { PROGRESSION_SOURCE_LABELS } from "#lib/i18n/combat-core";
  import { formatMfgPairSummary } from "#lib/i18n/dijiang";
  import type { ToolRouteId } from "#lib/routes";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { inventoryStore } from "#lib/stores/inventory.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";

  const currentSquadNames = $derived(
    combatStore.state.squad.map((s) => OPERATOR_META[s.operatorId].name),
  );

  const mfgSummary = $derived(formatMfgPairSummary(dijiangStore.config.mfg));

  interface HubCardSpec {
    id: ToolRouteId;
    href: string;
    label: string;
    description: string;
    summary: string;
    icon: Component<{ size?: number }>;
    accent?: boolean;
  }

  const toolCards = $derived<HubCardSpec[]>([
    {
      id: "combat",
      href: "/combat",
      label: "战斗排轴与伤害计算",
      description: "三档自动排轴、武器与装备寻优、充能阈值拉表与多轨时间轴。",
      summary:
        currentSquadNames.length === 4
          ? `${PROGRESSION_SOURCE_LABELS[combatStore.state.progressionSource]} | ${currentSquadNames.join(" / ")}`
          : "进入查看实战预设配队与自动排轴",
      icon: Swords,
      accent: true,
    },
    {
      id: "planner",
      href: "/planner",
      label: "养成规划",
      description: "干员与武器升级成本汇总、仓库扣减、协议空间副本与培养舱排程。",
      summary:
        plannerStore.activeGoalCount > 0
          ? `队列中 ${plannerStore.activeGoalCount} 名干员待养成`
          : "当前队列为空，可从名册或配队导入",
      icon: TrendingUp,
    },
    {
      id: "essence",
      href: "/essence",
      label: "武器基质刷取",
      description: "穷举各重度能量淤积点预刻写方案，支持掉落无瑕基质防误拆速查。",
      summary:
        essenceStore.pendingCount > 0
          ? `${essenceStore.pendingCount} 把武器待刷毕业基质`
          : "暂无待刷基质武器",
      icon: Crosshair,
    },
    {
      id: "dijiang",
      href: "/dijiang",
      label: "帝江号基建排班",
      description: "两班制稳态排班求解、24h 心情曲线分析与线索定向微调。",
      summary: `中枢 Lv.${dijiangStore.config.levels.center} | ${mfgSummary} | 培养 ${dijiangStore.config.grow.crystal}/${dijiangStore.config.grow.fungus}/${dijiangStore.config.grow.mineral}`,
      icon: Building2,
    },
  ]);

</script>

<svelte:head>
  <title>EFKit | 明日方舟：终末地工具箱</title>
</svelte:head>

<section class="hub-page">
  <h1 class="sr-only">EFKit 工具总览</h1>

  <div class="hub-grid">
    {#each toolCards as card (card.id)}
      {const Icon = $derived(card.icon)}
      <a href={card.href} class={["ef-panel hub-card", card.accent && "hub-card--accent"]}>
        <div class="hub-card-top">
          <span class={["hub-card-icon", card.accent && "is-accent"]}>
            <Icon size={18} />
          </span>
          <span class="hub-card-title">{card.label}</span>
          <span class="hub-card-arrow" aria-hidden="true"><ArrowRight size={15} /></span>
        </div>
        <p class="hub-card-desc">{card.description}</p>
        <div class="hub-card-foot">
          {#if card.id === "combat" && currentSquadNames.length > 0}
            <div class="hub-squad-avatars">
              {#each combatStore.state.squad as slot (slot.operatorId)}
                <OperatorAvatar name={slot.operatorId} size="xs" />
              {/each}
            </div>
          {/if}
          <span class="hub-card-summary ef-trunc">{card.summary}</span>
        </div>
      </a>
    {/each}
  </div>

  <section class="ef-panel hub-account" aria-label="账号底表与本地档案">
    <div class="hub-account-links">
      <a href="/operators" class="hub-stat-link">
        <Users size={16} />
        <div class="hub-stat-meta">
          <span class="hub-stat-label">干员名册与图鉴</span>
          <span class="hub-stat-val font-display-num">
            {#if rosterStore.hasPersonalData}
              {rosterStore.ownedCount} / {rosterStore.totalCount}
            {:else}
              未录入（{rosterStore.totalCount} 图鉴）
            {/if}
          </span>
        </div>
      </a>
      <a href="/weapons" class="hub-stat-link">
        <Shield size={16} />
        <div class="hub-stat-meta">
          <span class="hub-stat-label">武器库与图鉴</span>
          <span class="hub-stat-val font-display-num">
            {#if rosterStore.hasPersonalData}
              {rosterStore.ownedWeaponCount} 把已持有
            {:else}
              未录入（武器图鉴）
            {/if}
          </span>
        </div>
      </a>
      <a href="/inventory" class="hub-stat-link">
        <Package size={16} />
        <div class="hub-stat-meta">
          <span class="hub-stat-label">材料仓库</span>
          <span class="hub-stat-val font-display-num">
            {inventoryStore.trackedCount} 项已录入
          </span>
        </div>
      </a>
    </div>

    <div class="hub-account-actions">
      <button
        type="button"
        class="ef-btn ef-btn--primary ef-btn--sm"
        onclick={() => syncHubStore.openHub("skland")}
      >
        <RefreshCw size={14} />
        <span>森空岛同步</span>
      </button>
      <a href="/operators?vision=1" class="ef-btn ef-btn--sm">
        <Camera size={14} />
        <span>截图识别干员</span>
      </a>
      <a href="/inventory?vision=1" class="ef-btn ef-btn--sm">
        <Camera size={14} />
        <span>截图识别仓库</span>
      </a>
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        onclick={() => syncHubStore.openHub("import")}
      >
        <Download size={14} />
        <span>外部工具互通</span>
      </button>
    </div>
  </section>
</section>

<style>
  .hub-page {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    max-width: 68rem;
    margin: 0.5rem auto 1.5rem;
  }
  .hub-grid {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.75rem;
  }
  @media (min-width: 640px) {
    .hub-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .hub-card {
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
    padding: 1rem;
    transition:
      border-color var(--motion-fast) ease,
      transform var(--motion-fast) ease,
      box-shadow var(--motion-fast) ease;
  }
  .hub-card:hover {
    border-color: var(--border-strong);
    box-shadow: var(--shadow-xs);
    transform: translateY(-1px);
  }
  .hub-card--accent {
    border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--accent-bg) 35%, var(--surface)) 0%,
      var(--surface) 60%
    );
  }
  .hub-card-top { display: flex; align-items: center; gap: 0.625rem; }
  .hub-card-icon {
    display: inline-flex; align-items: center; justify-content: center;
    width: 2rem; height: 2rem; border-radius: var(--radius-sm);
    background: var(--surface-subtle); border: 1px solid var(--border);
    color: var(--ink); flex-shrink: 0;
  }
  .hub-card-icon.is-accent {
    background: var(--accent-bright); border-color: transparent; color: var(--accent-ink);
  }
  .hub-card-title { font-size: 0.9375rem; font-weight: 700; color: var(--ink); }
  .hub-card-arrow { margin-left: auto; color: var(--ink-muted); transition: transform var(--motion-fast) ease; }
  .hub-card:hover .hub-card-arrow { transform: translateX(2px); color: var(--ink); }
  @media (prefers-reduced-motion: reduce) {
    .hub-card:hover,
    .hub-card:hover .hub-card-arrow {
      transform: none;
    }
  }
  .hub-card-desc {
    margin: 0;
    font-size: 0.75rem;
    line-height: 1.55;
    color: var(--ink-secondary);
    flex: 1;
  }
  .hub-card-foot {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--border-subtle);
    font-size: 0.6875rem;
    color: var(--ink-muted);
    min-width: 0;
  }
  .hub-squad-avatars { display: inline-flex; align-items: center; gap: 2px; flex-shrink: 0; }
  .hub-card-summary { font-weight: 500; }
  .hub-account {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem 1.25rem;
    padding: 0.875rem 1rem;
  }
  .hub-account-links { display: flex; flex-wrap: wrap; align-items: center; gap: 0.75rem 1.5rem; }
  .hub-stat-link {
    display: inline-flex;
    align-items: center;
    gap: 0.625rem;
    padding: 0.35rem 0.625rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--surface-subtle);
    color: var(--ink-secondary);
    transition: border-color 0.14s ease, color 0.14s ease;
  }
  .hub-stat-link:hover { border-color: var(--border-strong); color: var(--ink); }
  .hub-stat-meta { display: flex; flex-direction: column; gap: 1px; }
  .hub-stat-label { font-size: 0.6875rem; color: var(--ink-muted); }
  .hub-stat-val { font-size: 0.9375rem; font-weight: 700; color: var(--ink); line-height: 1.1; }
  .hub-account-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
</style>
