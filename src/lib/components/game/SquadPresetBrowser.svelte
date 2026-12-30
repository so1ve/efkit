<script lang="ts">
  import {
    Check,
    ClipboardList,
    Loader2,
    Play,
    Plus,
    RefreshCw,
    Sparkles,
    Square,
    Swords,
    UserCheck,
  } from "@lucide/svelte";
  import FilterChipBar, { type FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import ScrollArea from "#lib/components/ui/ScrollArea.svelte";
  import SearchInput from "#lib/components/ui/SearchInput.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import type { TierSolutionReport } from "#lib/domains/combat/api.gen";
  import {
    buildProbeSolveRequest,
    buildProbeSquadFromIds,
    generateBoxSquadCandidates,
    getOwnedCombatOperators,
    type BoxSquadCandidate,
  } from "#lib/domains/combat/box-builder";
  import { solveCombatAsync } from "#lib/domains/combat/combat-worker-client";
  import { resolveSquadLoadout } from "#lib/domains/combat/loadout";
  import {
    buildSquadMemberPreviewsFromIds,
    getCombatPresets,
    SQUAD_PRESET_GROUP_BY_KEY,
    SQUAD_PRESET_GROUPS,
    type CombatSquadPreset,
    type SquadPresetGroup,
  } from "#lib/domains/combat/presets";
  import { analyzeSquadSynergy } from "#lib/domains/combat/synergy/analyze";
  import type { SquadSynergyReport } from "#lib/domains/combat/synergy/types";
  import type { RosterStage } from "#lib/domains/combat/types";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import type { ProfileRosterMap } from "#lib/domains/roster/profile";
  import { ROSTER_STAGE_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import { formatWan } from "#lib/utils/format";
  import SquadLineupStrip from "./SquadLineupStrip.svelte";

  type BrowserTab = "presets" | "box";
  type PresetFilterKey =
    | "all"
    | "owned_4"
    | "owned_3"
    | "featured"
    | "wheelchair"
    | "budget"
    | SquadPresetGroup;

  interface BoxBuildResult {
    readonly candidate: BoxSquadCandidate;
    readonly solution: TierSolutionReport;
    readonly synergy: SquadSynergyReport | null;
    readonly feasible: boolean;
    readonly elapsedDps: number;
  }

  const STAGE_OPTIONS: readonly { value: RosterStage; label: string }[] = [
    { value: "actual", label: ROSTER_STAGE_LABELS.actual },
    { value: "planned", label: ROSTER_STAGE_LABELS.planned },
    { value: "maxed", label: ROSTER_STAGE_LABELS.maxed },
  ];

  let {
    open = $bindable(false),
    mode,
    initialTab = "presets",
    activePresetId = "",
    roster,
    queuedOperatorIds,
    anchorEl = null,
    onSelectPreset,
  }: {
    open: boolean;
    mode: "combat" | "planner";
    initialTab?: BrowserTab;
    activePresetId?: string;
    roster?: Partial<ProfileRosterMap>;
    queuedOperatorIds?: ReadonlySet<OperatorId>;
    anchorEl?: HTMLElement | null;
    onSelectPreset: (preset: CombatSquadPreset) => void;
  } = $props();

  let activeTab = $state<BrowserTab>("presets");
  let filter = $state<PresetFilterKey>("all");
  let query = $state("");
  let prevOpen = false;

  // Box Auto-Team Builder state
  let anchorOperatorId = $state<OperatorId | "__any__">("__any__");
  let boxStage = $state<RosterStage>("actual");
  let boxOnlyOwnedWeapons = $state(true);
  let boxStrictCopy = $state(true);
  let boxRunning = $state(false);
  let boxCompleted = $state(0);
  let boxTotal = $state(0);
  let boxCurrentLabel = $state("");
  let boxResults = $state<BoxBuildResult[]>([]);
  let boxRunSeq = 0;

  $effect(() => {
    if (open && !prevOpen) {
      activeTab = mode === "combat" ? initialTab : "presets";
    }
    if (!open && prevOpen) {
      stopBoxBuilder();
    }
    prevOpen = open;
  });

  const hasPersonalData = $derived(rosterStore.hasPersonalData);
  const presets = $derived(getCombatPresets());
  const ownedOperators = $derived(
    hasPersonalData && roster ? getOwnedCombatOperators(roster) : [],
  );

  const presetOwnedCounts = $derived.by(() => {
    const map = new Map<string, number>();
    if (!hasPersonalData || !roster) return map;
    for (const p of presets) {
      map.set(
        p.id,
        p.members.reduce((n, m) => n + (roster[m.operatorId]?.owned ? 1 : 0), 0),
      );
    }
    return map;
  });

  const fullOwnedPresetCount = $derived.by(() => {
    let n = 0;
    for (const count of presetOwnedCounts.values()) {
      if (count === 4) n += 1;
    }
    return n;
  });

  const subOwnedPresetCount = $derived.by(() => {
    let n = 0;
    for (const count of presetOwnedCounts.values()) {
      if (count === 3) n += 1;
    }
    return n;
  });

  const filterChips = $derived.by((): readonly FilterChipOption<PresetFilterKey>[] => {
    const base: FilterChipOption<PresetFilterKey>[] = [
      { key: "all", label: "全部", count: presets.length },
    ];
    if (hasPersonalData) {
      base.push(
        { key: "owned_4", label: "我能直接组", count: fullOwnedPresetCount },
        { key: "owned_3", label: "差 1 人可替补", count: subOwnedPresetCount },
      );
    }
    base.push(
      { key: "featured", label: "精选常用" },
      { key: "wheelchair", label: "省心轮椅" },
      { key: "budget", label: "低配过渡" },
      ...SQUAD_PRESET_GROUPS.map((g) => ({
        key: g.key as PresetFilterKey,
        label: g.label,
        color: g.color,
      })),
    );
    return base;
  });

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = presets.filter((p) => {
      if (filter === "owned_4") {
        if ((presetOwnedCounts.get(p.id) ?? 0) !== 4) return false;
      } else if (filter === "owned_3") {
        if ((presetOwnedCounts.get(p.id) ?? 0) !== 3) return false;
      } else if (filter === "featured") {
        if (!p.featured) return false;
      } else if (filter === "wheelchair") {
        if (p.origin !== "wheelchair") return false;
      } else if (filter === "budget") {
        if (p.origin !== "budget") return false;
      } else if (filter !== "all" && p.group !== filter) {
        return false;
      }
      if (!q) return true;
      const hay =
        `${p.name} ${p.shortName} ${p.badge} ${p.description} ${p.members.map((m) => m.name).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
    if (!hasPersonalData) return list;
    return [...list].sort((a, b) => {
      const ca = presetOwnedCounts.get(a.id) ?? 0;
      const cb = presetOwnedCounts.get(b.id) ?? 0;
      const rank = (c: number) => (c === 4 ? 2 : c === 3 ? 1 : 0);
      return rank(cb) - rank(ca);
    });
  });

  const anchorOptions = $derived([
    { value: "__any__" as const, label: "不限核心干员" },
    ...ownedOperators.map((id) => ({
      value: id,
      label: `${OPERATOR_META[id].name} (${OPERATOR_META[id].rarity}★)`,
    })),
  ]);

  const topBoxResults = $derived.by(() =>
    [...boxResults]
      .sort((a, b) => {
        if (a.feasible !== b.feasible) return a.feasible ? -1 : 1;
        return b.elapsedDps - a.elapsedDps;
      })
      .slice(0, 3),
  );

  function stopBoxBuilder() {
    boxRunSeq += 1;
    boxRunning = false;
    boxCurrentLabel = "";
  }

  async function runBoxBuilder() {
    if (!hasPersonalData || !roster || ownedOperators.length < 4) return;
    const runSeq = ++boxRunSeq;
    const selectedAnchor = anchorOperatorId === "__any__" ? null : anchorOperatorId;
    const candidates = generateBoxSquadCandidates(roster, {
      anchorOperatorId: selectedAnchor,
      maxCandidates: 8,
    });
    boxResults = [];
    boxCompleted = 0;
    boxTotal = candidates.length;
    boxRunning = candidates.length > 0;
    boxCurrentLabel = "";
    if (candidates.length === 0) return;

    const isStale = () => runSeq !== boxRunSeq || !open;
    const useOwnedPool = boxOnlyOwnedWeapons && rosterStore.ownedWeaponCount > 0;

    for (const candidate of candidates) {
      if (isStale()) return;
      boxCurrentLabel = candidate.label;
      const squadInput = buildProbeSquadFromIds(
        candidate.operatorIds,
        combatStore.combatRoster,
      );
      const req = buildProbeSolveRequest({
        baseState: combatStore.state,
        squad: squadInput,
        rosterStage: boxStage,
        weaponPoolMode: useOwnedPool ? "owned" : "all",
        weaponCopyStrict: useOwnedPool && boxStrictCopy,
        combatRoster: combatStore.combatRoster,
        combatWeapons: combatStore.combatWeapons,
        plannedGoals: combatStore.plannedGoalsOverlay,
      });

      const resp = await solveCombatAsync(req, {
        priority: "probe",
        isStale,
      });
      if (isStale()) return;
      boxCompleted += 1;
      if (!resp) continue;
      const sol =
        resp.tiers.find((t) => t.tier === "standard") ?? resp.tiers[0] ?? null;
      if (!sol) continue;

      const resolved = resolveSquadLoadout(
        squadInput,
        sol.squadLoadout,
        combatStore.combatRoster,
        "weapons_and_equips",
      );
      const synergy = analyzeSquadSynergy(resolved, sol);
      boxResults = [
        ...boxResults,
        {
          candidate,
          solution: sol,
          synergy,
          feasible: !sol.infeasibleReason && sol.elapsedDps > 0,
          elapsedDps: sol.elapsedDps,
        },
      ];
    }

    if (!isStale()) {
      boxRunning = false;
      boxCurrentLabel = "";
    }
  }

  function applyBoxResult(entry: BoxBuildResult) {
    stopBoxBuilder();
    combatStore.loadSquadOperators(
      entry.candidate.operatorIds,
      `载入 BOX 推荐「${entry.candidate.label}」`,
    );
    combatStore.setRosterStage(boxStage);
    if (boxOnlyOwnedWeapons && rosterStore.ownedWeaponCount > 0) {
      combatStore.setWeaponPoolMode("owned");
      combatStore.setWeaponCopyStrict(boxStrictCopy);
    }
    open = false;
  }

  function sendBoxResultToPlanner(entry: BoxBuildResult) {
    const members = entry.candidate.operatorIds.map((opId, idx) => ({
      operatorId: opId,
      weaponId: entry.solution.squadLoadout[idx]?.weaponId || undefined,
    }));
    plannerStore.importSquadMembers(members, entry.candidate.label);
  }
</script>

<ResponsivePopover
  bind:open
  title={mode === "combat" ? "配队中心" : "按配队批量导入养成队列"}
  showDesktopHeader={true}
  scrollable={false}
  {anchorEl}
  panelClass="spb-popover"
  bodyClass="spb-body-flush"
>
  {#snippet toolbar()}
    {#if mode === "combat"}
      <div class="spb-tabs-row">
        <SegmentedControl
          value={activeTab}
          options={[
            { value: "presets" as const, label: `配队预设 (${presets.length})` },
            { value: "box" as const, label: "用我的干员组队" },
          ]}
          size="sm"
          ariaLabel="配队中心视图切换"
          onchange={(next) => {
            activeTab = next;
            if (next !== "box") stopBoxBuilder();
          }}
        />
        {#if !hasPersonalData}
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--auto"
            onclick={() => {
              open = false;
              syncHubStore.openHub("skland");
            }}
          >
            <UserCheck size={11} />
            <span>同步 BOX 筛选可组队</span>
          </button>
        {/if}
      </div>
    {/if}

    {#if activeTab === "presets"}
      <SearchInput
        bind:value={query}
        allowClear
        placeholder="搜索队名、干员或体系..."
        ariaLabel="搜索配队预设"
      />
      <FilterChipBar bind:value={filter} options={filterChips} wrap={!viewport.isMobile} />
    {:else}
      <div class="spb-box-controls">
        {#if hasPersonalData && ownedOperators.length >= 4}
          <div class="spb-box-row">
            <SelectMenu
              value={anchorOperatorId}
              options={anchorOptions}
              compact
              surface="raised"
              ariaLabel="选择核心干员"
              onchange={(val) => {
                anchorOperatorId = val;
              }}
            />
            <SegmentedControl
              value={boxStage}
              options={STAGE_OPTIONS}
              size="xs"
              ariaLabel="推演练度阶段"
              onchange={(next) => {
                boxStage = next;
              }}
            />
            <button
              type="button"
              aria-pressed={boxOnlyOwnedWeapons}
              class={["ef-btn ef-btn--xs", boxOnlyOwnedWeapons && "ef-btn--accent"]}
              disabled={rosterStore.ownedWeaponCount === 0}
              onclick={() => (boxOnlyOwnedWeapons = !boxOnlyOwnedWeapons)}
            >
              仅用已有武器
            </button>
            {#if boxOnlyOwnedWeapons && rosterStore.ownedWeaponCount > 0}
              <button
                type="button"
                aria-pressed={boxStrictCopy}
                class={["ef-btn ef-btn--xs", boxStrictCopy && "ef-btn--accent"]}
                onclick={() => (boxStrictCopy = !boxStrictCopy)}
              >
                严格互斥
              </button>
            {/if}
            <div class="spb-box-run-wrap">
              {#if boxRunning}
                <button
                  type="button"
                  class="ef-btn ef-btn--xs ef-btn--danger"
                  onclick={stopBoxBuilder}
                >
                  <Square size={10} />
                  <span>停止 ({boxCompleted}/{boxTotal})</span>
                </button>
              {:else}
                <button
                  type="button"
                  class="ef-btn ef-btn--xs ef-btn--primary"
                  onclick={runBoxBuilder}
                >
                  {#if boxResults.length > 0}
                    <RefreshCw size={11} />
                    <span>重新推演</span>
                  {:else}
                    <Play size={11} />
                    <span>开始推演</span>
                  {/if}
                </button>
              {/if}
            </div>
          </div>
        {/if}
      </div>
    {/if}
  {/snippet}

  <div class="spb-content">
    {#if activeTab === "presets"}
      <ScrollArea class="spb-scroll" contentClass="spb-grid">
        {#if filtered.length === 0}
          <div class="ef-empty spb-empty">
            {#if filter === "owned_4" || filter === "owned_3"}
              <span>当前名册暂无匹配的{filter === "owned_4" ? "完整可组" : "差 1 人可替补"}预设</span>
              {#if mode === "combat"}
                <button
                  type="button"
                  class="ef-btn ef-btn--xs ef-btn--primary"
                  onclick={() => (activeTab = "box")}
                >
                  <Sparkles size={11} />
                  <span>用我的干员自动推演配队</span>
                </button>
              {/if}
            {:else}
              <span>未找到匹配配队</span>
            {/if}
          </div>
        {:else}
          {#each filtered as preset (preset.id)}
            {const grp = $derived(SQUAD_PRESET_GROUP_BY_KEY[preset.group])}
            {const active = $derived(mode === "combat" && preset.id === activePresetId)}
            {const ownedCount = $derived(
              hasPersonalData ? (presetOwnedCounts.get(preset.id) ?? 0) : null,
            )}
            {const missingQueueCount = $derived(
              queuedOperatorIds
                ? preset.members.filter((m) => !queuedOperatorIds.has(m.operatorId)).length
                : preset.members.length,
            )}
            <button
              type="button"
              class={["spb-card", active && "is-active"]}
              onclick={() => {
                onSelectPreset(preset);
                if (mode === "combat") open = false;
              }}
            >
              <div class="spb-card-top">
                <span class="spb-card-name ef-trunc">
                  <span class="spb-dot" style:background={grp.color}></span>
                  {preset.name}
                </span>
                <div class="spb-badges">
                  <span class="ef-badge">{preset.badge}</span>
                  {#if ownedCount !== null}
                    <span
                      class={[
                        "ef-badge tabular-nums",
                        ownedCount === 4 && "ef-badge--ok",
                        ownedCount === 3 && "ef-badge--warn",
                      ]}
                    >
                      持 {ownedCount}/4
                    </span>
                  {/if}
                </div>
              </div>
              <SquadLineupStrip
                members={preset.members}
                size="sm"
                showWeapons
                {roster}
                dimUnowned={hasPersonalData}
                plannedOperatorIds={queuedOperatorIds}
              />
              <p class="spb-desc">{preset.description}</p>
              <div class="spb-card-foot">
                {#if mode === "planner"}
                  {#if missingQueueCount === 0}
                    <span class="spb-ok"><Check size={12} />已全在队列</span>
                  {:else}
                    <span class="spb-add"><Plus size={12} />并入缺少的 {missingQueueCount} 名</span>
                  {/if}
                {:else if active}
                  <span class="spb-ok"><Check size={12} />当前配队</span>
                {:else if ownedCount === 3}
                  <span class="spb-warn">载入后可一键找平替</span>
                {:else}
                  <span class="spb-muted">点击载入配队</span>
                {/if}
              </div>
            </button>
          {/each}
        {/if}
      </ScrollArea>
    {:else}
      <div class="spb-box-pane">
        <ProgressBar active={boxRunning} label="正在按你的干员名册推演最优配队" />
        <ScrollArea class="spb-scroll" contentClass="spb-box-list">
          {#if !hasPersonalData || ownedOperators.length < 4}
            <div class="ef-empty spb-box-empty">
              <strong>需要至少 4 名已持有干员才能自动组队</strong>
              <span>同步森空岛或在干员名册中勾选已持有干员后，系统会自动筛选并实算排轴输出最高的 3 套阵容。</span>
              <div class="spb-empty-acts">
                <button
                  type="button"
                  class="ef-btn ef-btn--sm ef-btn--primary"
                  onclick={() => {
                    open = false;
                    syncHubStore.openHub("skland");
                  }}
                >
                  <UserCheck size={13} />
                  <span>森空岛一键同步</span>
                </button>
                <a
                  href="/operators"
                  class="ef-btn ef-btn--sm"
                  onclick={() => (open = false)}
                >
                  前往干员名册
                </a>
              </div>
            </div>
          {:else if boxResults.length === 0 && !boxRunning}
            <div class="ef-empty spb-box-empty">
              <strong>按你的 {ownedOperators.length} 名已持有干员实算排轴</strong>
              <span>先基于体系与属性预筛候选阵容，再调用后台引擎实算并流式输出 Top 3 阵容。</span>
              <button
                type="button"
                class="ef-btn ef-btn--sm ef-btn--primary"
                onclick={runBoxBuilder}
              >
                <Play size={12} />
                <span>开始推演 Top 3</span>
              </button>
            </div>
          {:else}
            {#if boxRunning}
              <div class="spb-box-progress tabular-nums">
                <span class="ef-spin"><Loader2 size={13} /></span>
                <span>正在推演 ({boxCompleted} / {boxTotal})：{boxCurrentLabel}</span>
              </div>
            {/if}

            {#each topBoxResults as entry, rankIdx (entry.candidate.key)}
              {const highlighted = $derived(
                entry.candidate.substitutedOperatorId
                  ? new Set<OperatorId>([entry.candidate.substitutedOperatorId])
                  : undefined,
              )}
              {const previews = $derived(
                buildSquadMemberPreviewsFromIds(
                  entry.candidate.operatorIds,
                  (entry.solution.mainControlOperatorId as OperatorId) || null,
                  highlighted,
                ),
              )}
              <div class="spb-result-card tabular-nums">
                <div class="spb-res-head">
                  <div class="spb-res-title">
                    <span class={["ef-badge font-display-num", rankIdx === 0 ? "ef-badge--solid-accent" : "ef-badge--dark"]}>
                      #{rankIdx + 1}
                    </span>
                    <strong>{entry.candidate.label}</strong>
                    {#if entry.candidate.source === "preset_4_4"}
                      <span class="ef-badge ef-badge--ok">完整预设</span>
                    {:else if entry.candidate.source === "preset_3_4_sub"}
                      <span class="ef-badge ef-badge--auto">平替补全</span>
                    {:else}
                      <span class="ef-badge">智能自组</span>
                    {/if}
                  </div>
                  <div class="spb-res-kpi">
                    {#if entry.feasible}
                      <strong class="font-display-num">{formatWan(entry.elapsedDps)}/s</strong>
                      <span>停表 {formatWan(entry.solution.combatDps)}/s</span>
                    {:else}
                      <span class="ef-badge ef-badge--warn">当前练度未能闭环</span>
                    {/if}
                    {#if entry.synergy}
                      <span class={["ef-badge", `ef-badge--${entry.synergy.verdictTone}`]}>
                        契合 {entry.synergy.compatibilityScore}%
                      </span>
                    {/if}
                  </div>
                </div>

                <SquadLineupStrip
                  members={previews}
                  size="sm"
                  showWeapons
                  {roster}
                />

                <div class="spb-res-foot">
                  <span class="spb-res-meta">
                    {#if entry.synergy}
                      {entry.synergy.summary}
                    {/if}
                  </span>
                  <div class="spb-res-acts">
                    <button
                      type="button"
                      class="ef-btn ef-btn--xs"
                      onclick={() => sendBoxResultToPlanner(entry)}
                    >
                      <ClipboardList size={11} />
                      <span>送入养成</span>
                    </button>
                    <button
                      type="button"
                      class="ef-btn ef-btn--xs ef-btn--primary"
                      onclick={() => applyBoxResult(entry)}
                    >
                      <Swords size={11} />
                      <span>载入配队</span>
                    </button>
                  </div>
                </div>
              </div>
            {/each}
          {/if}
        </ScrollArea>
      </div>
    {/if}
  </div>
</ResponsivePopover>

<style>
  :global(.ef-popover-content.spb-popover) {
    width: min(760px, calc(100vw - 1.5rem));
    max-width: calc(100vw - 1rem);
    max-height: min(640px, var(--bits-popover-content-available-height, 80vh));
    padding: 0;
  }
  :global(.ef-overlay-body.spb-body-flush) {
    padding: 0;
    gap: 0;
  }
  .spb-tabs-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
  }
  .spb-content {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  :global(.spb-scroll) {
    flex: 1;
    min-height: 0;
  }
  :global(.spb-grid) {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.5rem;
    padding: 0.5rem;
    align-content: start;
  }
  @media (min-width: 640px) {
    :global(.spb-grid) {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .spb-empty { grid-column: 1 / -1; }
  .spb-dot { width: 6px; height: 6px; border-radius: 999px; flex-shrink: 0; }
  .spb-card {
    display: flex; flex-direction: column; gap: 0.45rem; padding: 0.625rem;
    border-radius: var(--radius-md); border: 1px solid var(--border); background: var(--surface-raised);
    text-align: left; cursor: pointer;
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .spb-card:hover { border-color: var(--border-strong); background: var(--surface); }
  .spb-card.is-active {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent-bg) 35%, var(--surface));
  }
  .spb-card-top { display: flex; align-items: center; justify-content: space-between; gap: 0.375rem; }
  .spb-card-name {
    display: inline-flex; align-items: center; gap: 0.35rem;
    font-size: 0.75rem; font-weight: 700; color: var(--ink);
  }
  .spb-badges { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .spb-desc {
    margin: 0; font-size: 0.6875rem; line-height: 1.45; color: var(--ink-secondary);
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
  }
  .spb-card-foot { display: flex; justify-content: flex-end; font-size: 0.6875rem; font-weight: 600; }
  .spb-ok { display: inline-flex; align-items: center; gap: 2px; color: var(--ok); }
  .spb-add { display: inline-flex; align-items: center; gap: 2px; color: var(--ink); }
  .spb-warn { color: var(--warn); }
  .spb-muted { color: var(--ink-muted); font-weight: 500; }

  .spb-box-controls { display: flex; flex-direction: column; gap: 0.4rem; }
  .spb-box-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .spb-box-run-wrap { margin-left: auto; }
  .spb-box-pane {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 16rem;
    overflow: hidden;
  }
  :global(.spb-box-list) {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.625rem;
  }
  .spb-box-empty {
    padding: 2rem 1.25rem;
    gap: 0.55rem;
  }
  .spb-box-empty strong { font-size: 0.85rem; color: var(--ink); }
  .spb-empty-acts { display: flex; flex-wrap: wrap; justify-content: center; gap: 0.4rem; }
  .spb-box-progress {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.4rem 0.6rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    font-size: 0.72rem;
    color: var(--ink-secondary);
  }
  .spb-result-card {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.65rem 0.75rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface-raised);
  }
  .spb-res-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
  }
  .spb-res-title {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.78rem;
    color: var(--ink);
  }
  .spb-res-kpi {
    display: inline-flex;
    align-items: baseline;
    gap: 0.45rem;
    font-size: 0.72rem;
    color: var(--ink-muted);
  }
  .spb-res-kpi strong {
    font-size: 0.95rem;
    color: var(--ink);
  }
  .spb-res-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
  }
  .spb-res-meta {
    font-size: 0.6875rem;
    color: var(--ink-secondary);
    flex: 1;
    min-width: 12rem;
  }
  .spb-res-acts {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }
</style>
