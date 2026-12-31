<script lang="ts">
  import { afterNavigate } from "$app/navigation";
  import { page } from "$app/state";
  import { watch } from "runed";
  import { untrack } from "svelte";
  import SquadPresetBrowser from "#lib/components/game/SquadPresetBrowser.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import { ensureAtlasCatalog, isAtlasCatalogLoaded } from "#lib/domains/atlas";
  import { getCombatPresetById } from "#lib/domains/combat/presets";
  import { ensureEssenceCatalog, isEssenceCatalogLoaded } from "#lib/domains/essence/catalog";
  import { resolveOperatorId } from "#lib/domains/operators/operators.gen";
  import { ensurePlannerCatalog, isPlannerCatalogLoaded } from "#lib/domains/planner/catalog";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import { useCatalogGate } from "#lib/utils/catalog-gate.svelte";
  import ReferenceTabsPanel from "./analysis/ReferenceTabsPanel.svelte";
  import {
    setCombatUiContext,
    type CombatReferenceTab,
    type CombatUiContext,
  } from "./context";
  import CombatFineTuneDrawer from "./modals/CombatFineTuneDrawer.svelte";
  import BoxTeamBuilderPanel from "./modals/BoxTeamBuilderPanel.svelte";
  import CombatImportModal from "./modals/CombatImportModal.svelte";
  import SavedSquadsPanel from "./modals/SavedSquadsPanel.svelte";
  import CombatStatsInspectorModal, {
    type StatsInspectorTab,
  } from "./modals/CombatStatsInspectorModal.svelte";
  import CombatSquadCard from "./squad/CombatSquadCard.svelte";
  import Slot0RecommendationBar from "./squad/Slot0RecommendationBar.svelte";
  import SlotSubstitutePopover from "./squad/SlotSubstitutePopover.svelte";
  import SquadMobileStrip from "./squad/SquadMobileStrip.svelte";
  import CombatPlannerToolbar from "./toolbar/CombatPlannerToolbar.svelte";
  import CombatCueTrack from "./track/CombatCueTrack.svelte";
  import CombatMultiLaneTimeline from "./track/CombatMultiLaneTimeline.svelte";
  import CombatSkillPalette from "./track/CombatSkillPalette.svelte";
  import CombatStepInspector from "./track/CombatStepInspector.svelte";

  let selectedStepIndex = $state<number | null>(null);
  let showMultiLane = $state(false);
  let showPalette = $state(false);
  let referenceTab = $state<CombatReferenceTab>("theorycraft");

  let inspectorSlot = $state<number | null>(null);
  let inspectorTab = $state<StatsInspectorTab>("attributes");
  let fineTuneSlot = $state<number | null>(null);
  let substituteSlot = $state<number | null>(null);
  let showImportModal = $state(false);
  let showPresetBrowser = $state(false);
  let presetBrowserInitialTab = $state<"presets" | "saved" | "box">("presets");
  let presetAnchorEl = $state<HTMLElement | null>(null);
  let referenceSectionEl = $state<HTMLElement | null>(null);

  function openInspectorWithTab(slotIndex: number, tab: StatsInspectorTab = "attributes") {
    fineTuneSlot = null;
    inspectorTab = tab;
    inspectorSlot = slotIndex;
  }

  function inspectSlotTheorycraft(slotIndex: number) {
    combatStore.tablesFocusSlot = slotIndex;
    referenceTab = "theorycraft";
    referenceSectionEl?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  const uiCtx: CombatUiContext = {
    get selectedStepIndex() {
      return selectedStepIndex;
    },
    set selectedStepIndex(value) {
      selectedStepIndex = value;
    },
    get showMultiLane() {
      return showMultiLane;
    },
    set showMultiLane(value) {
      showMultiLane = value;
    },
    get showPalette() {
      return showPalette;
    },
    set showPalette(value) {
      showPalette = value;
    },
    get referenceTab() {
      return referenceTab;
    },
    set referenceTab(value) {
      referenceTab = value;
    },
    openInspector(slotIndex: number) {
      openInspectorWithTab(slotIndex, "attributes");
    },
    openFineTune(slotIndex: number) {
      inspectorSlot = null;
      fineTuneSlot = fineTuneSlot === slotIndex ? null : slotIndex;
    },
    openImportModal() {
      showImportModal = true;
    },
    openPresetBrowser(
      anchorEl: HTMLElement | null,
      initialTab: "presets" | "saved" | "box" = "presets",
    ) {
      if (showPresetBrowser && presetAnchorEl === anchorEl && presetBrowserInitialTab === initialTab) {
        showPresetBrowser = false;
      } else {
        presetAnchorEl = anchorEl;
        presetBrowserInitialTab = initialTab;
        showPresetBrowser = true;
      }
    },
    openSubstituteFinder(slotIndex: number) {
      fineTuneSlot = null;
      inspectorSlot = null;
      substituteSlot = slotIndex;
    },
  };

  setCombatUiContext(uiCtx);

  const gate = useCatalogGate(
    () =>
      combatStore.catalogReady &&
      isAtlasCatalogLoaded() &&
      isPlannerCatalogLoaded() &&
      isEssenceCatalogLoaded(),
    () =>
      Promise.all([
        combatStore.ensureLoaded(),
        ensureAtlasCatalog(),
        ensurePlannerCatalog(),
        ensureEssenceCatalog(),
      ]),
  );

  let pendingSearch = $state(page.url.search);
  let navSeq = $state(1);
  let handledNavSeq = 0;

  afterNavigate(({ from, to }) => {
    if (from && to && from.route.id === to.route.id) {
      pendingSearch = to.url.search;
      navSeq += 1;
    }
  });

  function applyUrlParams(search: string) {
    const params = new URLSearchParams(search);
    const presetParam = params.get("preset")?.trim();
    const opParam = params.get("op")?.trim();
    const stageParam = params.get("rosterStage")?.trim();

    if (presetParam && getCombatPresetById(presetParam)) {
      selectedStepIndex = null;
      combatStore.selectPreset(presetParam);
    } else if (opParam) {
      const opId = resolveOperatorId(opParam);
      if (opId) {
        selectedStepIndex = null;
        combatStore.selectPresetForOperator(opId);
      }
    }

    if (stageParam === "actual" || stageParam === "planned" || stageParam === "maxed") {
      combatStore.setRosterStage(stageParam);
    }
  }

  $effect(() => {
    if (!gate.ready || handledNavSeq === navSeq) return;
    const targetSearch = pendingSearch;
    handledNavSeq = navSeq;
    untrack(() => applyUrlParams(targetSearch));
  });

  watch(
    [() => gate.ready, () => combatStore.revision, () => combatStore.stateSignature],
    ([ready]) => {
      if (ready) void combatStore.syncCompute();
    },
  );

  $effect(() => {
    if (combatStore.isEmptyDraft && !showPalette) {
      showPalette = true;
    }
  });

  const hasValidSelectedStep = $derived(
    selectedStepIndex !== null && combatStore.activeCueByProgramIdx.has(selectedStepIndex),
  );
</script>

<svelte:head>
  <title>战斗排轴与伤害计算 | EFKit</title>
</svelte:head>

{#if gate.ready}
  <div class="cp-page">
    <CombatPlannerToolbar presetBrowserOpen={showPresetBrowser} />

    <section data-tour="combat-squad" class="cp-squad-sec">
      {#if viewport.isMobile}
        <SquadMobileStrip {fineTuneSlot} onInspectTheorycraft={inspectSlotTheorycraft} />
      {:else}
        <div class="cp-squad-grid">
          {#each combatStore.resolvedSquad as _slot, idx (`squad-card-${idx}`)}
            <CombatSquadCard
              slotIndex={idx}
              slot0CdReduceSec={idx === 0 ? combatStore.slot0CdReduceSec : 0}
              isFineTuning={fineTuneSlot === idx}
              onInspectTheorycraft={() => inspectSlotTheorycraft(idx)}
            />
          {/each}
        </div>
      {/if}
      <Slot0RecommendationBar />
    </section>

    <section data-tour="combat-horizontal-axis" class="cp-track-sec">
      <CombatCueTrack />
      {#if showPalette || combatStore.isEmptyDraft}
        <CombatSkillPalette />
      {/if}
      {#if showMultiLane}
        <CombatMultiLaneTimeline />
      {/if}
      {#if hasValidSelectedStep}
        <CombatStepInspector />
      {/if}
    </section>

    <div bind:this={referenceSectionEl} class="cp-ref-sec">
      <ReferenceTabsPanel />
    </div>

    <SquadPresetBrowser
      bind:open={showPresetBrowser}
      mode="combat"
      initialTab={presetBrowserInitialTab}
      anchorEl={presetAnchorEl}
      activePresetId={combatStore.state.presetId}
      roster={rosterStore.roster}
      savedCount={combatStore.state.savedSquads.length}
      onSelectPreset={(preset) => {
        selectedStepIndex = null;
        combatStore.selectPreset(preset);
        showPresetBrowser = false;
      }}
    >
      {#snippet savedTab({ close })}
        <SavedSquadsPanel onClose={close} onLoaded={() => (selectedStepIndex = null)} />
      {/snippet}
      {#snippet boxTab({ close })}
        <BoxTeamBuilderPanel roster={rosterStore.roster} onClose={close} />
      {/snippet}
    </SquadPresetBrowser>

    <SlotSubstitutePopover
      slotIndex={substituteSlot}
      onClose={() => (substituteSlot = null)}
    />

    <CombatFineTuneDrawer
      slotIndex={fineTuneSlot}
      onClose={() => (fineTuneSlot = null)}
      onOpenStatsInspector={openInspectorWithTab}
    />

    <CombatStatsInspectorModal
      open={inspectorSlot !== null}
      bind:tab={inspectorTab}
      activeSlotIndex={inspectorSlot ?? 0}
      onSelectSlot={(idx) => (inspectorSlot = idx)}
      onClose={() => (inspectorSlot = null)}
    />

    <CombatImportModal
      bind:open={showImportModal}
      onImported={() => (selectedStepIndex = null)}
    />
  </div>
{:else if gate.error}
  <div class="ef-empty" role="alert">
    <span>战斗数据加载失败：{gate.error}</span>
    <button type="button" class="ef-btn ef-btn--sm" onclick={gate.retry}>
      重试
    </button>
  </div>
{:else}
  <ProgressBar fixedTop active label="正在加载战斗数据" />
{/if}

<style>
  .cp-page {
    display: flex;
    width: 100%;
    flex-direction: column;
    gap: 0.875rem;
  }
  .cp-squad-sec,
  .cp-track-sec,
  .cp-ref-sec {
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
  }
  .cp-squad-grid {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.75rem;
  }
  @media (min-width: 640px) {
    .cp-squad-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @media (min-width: 1280px) {
    .cp-squad-grid {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }
</style>
