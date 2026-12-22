<script lang="ts">
  import { onDestroy } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import {
    BarChart3,
    ChevronDown,
    GitBranch,
    ListOrdered,
    Lock,
    Table2,
  } from "@lucide/svelte";
  import {
    analyzeSquadSynergy,
    applyCueTrackDrop,
    applyProgressionSourceToSquad,
    applyTierGearChoicesToSquad,
    buildCombatSolveV2Request,
    COMBAT_CATALOG,
    COMBAT_SQUAD_PRESETS,
    computeCombatPanelsSync,
    createOperatorLoadout,
    deleteProgramInstruction,
    duplicateProgramInstruction,
    ELEMENT_COLORS,
    formatSpBars,
    getCombatOperator,
    getTierAvailability,
    insertProgramInstruction,
    moveProgramInstruction,
    patchProgramInstruction,
    pickRecommendedEquipSetForSuit,
    replayCombatV2Sync,
    resetCombatOverridesToAuto,
    resolveEquipIcon,
    resolveSuitIcon,
    SECTION_KIND_LABELS,
    summarizeCombatOverrides,
    type CombatPlannerState,
    type CombatSolveV2Response,
    type CueDropTarget,
    type DerivedMovePolicyMode,
    type GearScope,
    type HoldKind,
    type InstructionActionKind,
    type ProgressionSource,
    type ProgramInstruction,
    type ScenarioMode,
    type TargetCount,
    type SlotGearChoice,
    type SlotLoadoutState,
    type TierKey,
  } from "#lib/combat";
  import type {
    CombatEquipPieceDragPayload,
    CombatStepDragPayload,
    CombatSuitDragPayload,
    CombatWeaponDragPayload,
  } from "#lib/dnd";
  import { resolveOperatorPortraitUrl } from "#lib/game-data";
  import { account } from "#stores/account.svelte";
  import { createCombatSolverController } from "#stores/combat-solver.svelte";
  import { combatWasm } from "#stores/combat-wasm.svelte";
  import { formatWan, OperatorAvatar, rarityColorVar } from "#ui/index";
  import CombatAnalyticsPanel from "./CombatAnalyticsPanel.svelte";
  import CombatCueTrack from "./CombatCueTrack.svelte";
  import CombatImportModal from "./CombatImportModal.svelte";
  import CombatPlannerToolbar from "./CombatPlannerToolbar.svelte";
  import CombatRotationAuditPanel from "./CombatRotationAuditPanel.svelte";
  import CombatSquadCard from "./CombatSquadCard.svelte";
  import CombatStatsInspectorModal, {
    type StatsInspectorTab,
  } from "./CombatStatsInspectorModal.svelte";
  import CombatStepInspector from "./CombatStepInspector.svelte";
  import CombatSynergyPanel from "./CombatSynergyPanel.svelte";
  import CombatTheorycraftPanel from "./CombatTheorycraftPanel.svelte";
  import { createCombatPlayback } from "./playback.svelte";

  const MOBILE_ROLE_SHORT: Record<string, string> = {
    primary_core: "主C",
    sub_core: "副C",
    pure_support: "辅助",
  };

  type ReferenceTab = "theorycraft" | "synergy" | "analytics" | "steps";

  const REFERENCE_TABS = [
    ["theorycraft", "充能阈值与配装拉表", "充能拉表"],
    ["synergy", "配队契合与连携", "配队连携"],
    ["analytics", "抗性曲线与输出占比", "抗性占比"],
    ["steps", "伤害明细表", "伤害明细"],
  ] as const;

  const isMobileSquadQuery = new MediaQuery("(max-width: 639px)", false);
  const isMobileSquad = $derived(isMobileSquadQuery.current);

  const cs = $derived(account.combatState);
  const roster = $derived(account.profileRoster);

  const solver = createCombatSolverController();
  onDestroy(() => solver.dispose());

  let selectedProgramIndex = $state<number | null>(null);
  let showImportModal = $state(false);
  let referenceTab = $state<ReferenceTab>("theorycraft");
  let theorycraftSlot = $state(0);
  let fineTuneSlot = $state<number | null>(null);
  let mobileActiveSlot = $state<number | null>(null);
  let statsInspector = $state<{ slotIndex: number; tab: StatsInspectorTab } | null>(null);
  let solvedEntry = $state<{
    requestSignature: string;
    squadSignature: string;
    response: CombatSolveV2Response;
  } | null>(null);
  let isOptimizingCustomGear = $state(false);
  let customOptimizedGear = $state<{
    signature: string;
    loadout: SlotGearChoice[];
  } | null>(null);

  let trackContainerEl = $state<HTMLElement | null>(null);
  let referenceSectionEl = $state<HTMLElement | null>(null);

  const workingSquad = $derived(
    applyProgressionSourceToSquad(cs.squad, cs.progressionSource, roster)
  );

  $effect(() => {
    combatWasm.ensureReady();
  });

  const syncPanelsRes = $derived.by(() => {
    if (!combatWasm.ready) {
      return {
        ok: false,
        error: combatWasm.error ?? undefined,
        panels: workingSquad.map(() => null),
        derivedPolicies: [],
        resolvedRoles: [],
        paletteBySlot: [],
      };
    }
    return computeCombatPanelsSync(workingSquad);
  });

  const solveRequest = $derived(buildCombatSolveV2Request(cs, roster));
  const currentSquadSignature = $derived(
    workingSquad.map((s) => s.operatorId || s.operatorName).join("|")
  );
  const solveRequestSignature = $derived(JSON.stringify(solveRequest));

  $effect(() => {
    const req = solveRequest;
    const reqSig = solveRequestSignature;
    const sqSig = currentSquadSignature;
    solver.dispatchSolve(req, (res) => {
      solvedEntry = {
        requestSignature: reqSig,
        squadSignature: sqSig,
        response: res,
      };
    });
  });

  const isExactSolveMatch = $derived(
    solvedEntry !== null && solvedEntry.requestSignature === solveRequestSignature
  );
  const isSameSquadStale = $derived(
    !isExactSolveMatch &&
      solvedEntry !== null &&
      solvedEntry.squadSignature === currentSquadSignature
  );
  const isRosterChangedPending = $derived(!isExactSolveMatch && !isSameSquadStale);

  const solveResponse = $derived(isRosterChangedPending ? null : (solvedEntry?.response ?? null));
  const tiers = $derived(solveResponse?.tiers ?? []);

  const tierAvailability = $derived(getTierAvailability(tiers));

  const effectiveActiveTier = $derived<TierKey>(
    tierAvailability[cs.activeTier]?.disabled ? "standard" : cs.activeTier
  );

  $effect(() => {
    if (isExactSolveMatch && !isCustom && tiers.length > 0 && tierAvailability[cs.activeTier]?.disabled) {
      account.replaceCombatStateSilent((prev) =>
        prev.activeTier === "standard" ? prev : { ...prev, activeTier: "standard" }
      );
    }
  });

  const recommendedSolution = $derived.by(() => {
    if (tiers.length === 0) return null;
    return (
      tiers.find((t) => t.tier === effectiveActiveTier) ??
      tiers.find((t) => t.tier === "standard") ??
      tiers[0]
    );
  });

  const isCustom = $derived(cs.customProgram !== null);

  const customGearContextSignature = $derived(
    cs.customProgram
      ? JSON.stringify({
          prog: cs.customProgram,
          sq: workingSquad,
          target: cs.target,
          scenario: cs.scenario,
          timedSeconds: cs.timedSeconds,
          gearScope: cs.gearScope,
          main: cs.pinnedMainControl,
        })
      : null
  );

  const effectiveSquad = $derived.by(() => {
    if (
      isCustom &&
      customGearContextSignature &&
      customOptimizedGear &&
      customOptimizedGear.signature === customGearContextSignature
    ) {
      return applyTierGearChoicesToSquad(workingSquad, customOptimizedGear.loadout);
    }
    if (!recommendedSolution) return workingSquad;
    return applyTierGearChoicesToSquad(workingSquad, recommendedSolution.squadLoadout);
  });

  const customReplay = $derived.by(() => {
    if (!combatWasm.ready || !isCustom || !cs.customProgram) return null;
    const mainCtrl =
      cs.pinnedMainControl ??
      recommendedSolution?.mainControlOperator ??
      effectiveSquad[0]?.operatorName ??
      "";
    return replayCombatV2Sync({
      squad: effectiveSquad,
      target: cs.target,
      scenario: cs.scenario,
      timedSeconds: cs.timedSeconds,
      mainControlOperator: mainCtrl,
      program: cs.customProgram,
      benchmarkProgram: recommendedSolution?.program,
    });
  });

  const activeSolution = $derived(
    isCustom && customReplay?.report ? customReplay.report : recommendedSolution
  );

  const synergyReport = $derived(
    activeSolution ? analyzeSquadSynergy(effectiveSquad, activeSolution) : null
  );

  const resolvedMainControl = $derived(
    activeSolution?.mainControlOperator ??
      cs.pinnedMainControl ??
      workingSquad[0]?.operatorName ??
      ""
  );

  const resolvedEnemyName = $derived(
    COMBAT_CATALOG.enemies.find((e) => e.id === cs.target.enemyId)?.name ??
      cs.target.enemyId
  );

  const squadNames = $derived(workingSquad.map((s) => s.operatorName));

  const squadSlot0CdReduceSec = $derived.by(() => {
    const srcPanels = activeSolution?.panels ?? syncPanelsRes.panels;
    let best = 0;
    for (const p of srcPanels) {
      if (p?.slot0CdReduceSec && p.slot0CdReduceSec > best) {
        best = p.slot0CdReduceSec;
      }
    }
    return best;
  });

  const hasUnlockedGearDiff = $derived.by(() => {
    if (!isExactSolveMatch || !recommendedSolution || cs.gearScope === "locked_only") {
      return false;
    }
    return cs.squad.some((slot) => {
      if (!slot.operatorName) return false;
      const hasAutoEquip = slot.equipLocked.some((locked) => !locked);
      const hasAutoWeapon = cs.gearScope === "weapons_and_equips" && !slot.weaponLocked;
      return hasAutoEquip || hasAutoWeapon;
    });
  });

  const overrideSummary = $derived(summarizeCombatOverrides(cs));
  const derivedPoliciesMeta = $derived(
    solveResponse?.derivedPolicies ?? syncPanelsRes.derivedPolicies
  );
  const editableProgram = $derived<ProgramInstruction[]>(
    cs.customProgram ? cs.customProgram : (recommendedSolution?.program ?? [])
  );

  const playback = createCombatPlayback({
    getSolution: () => activeSolution,
    getSquad: () => effectiveSquad,
    getMainControlOp: () => resolvedMainControl,
    getEnemyId: () => cs.target.enemyId,
    getEnemyLevel: () => cs.target.level,
    getSelectedProgramIndex: () => selectedProgramIndex,
    onSelectProgramIndex: (idx) => (selectedProgramIndex = idx),
    getTrackContainerEl: () => trackContainerEl,
  });

  $effect(() => {
    playback.syncFromExternalSelection(selectedProgramIndex);
  });

  const selectedCue = $derived(
    selectedProgramIndex != null && activeSolution
      ? (activeSolution.cues.find((c) => c.programIndex === selectedProgramIndex) ?? null)
      : null
  );

  const selectedInstruction = $derived(
    selectedProgramIndex != null ? editableProgram[selectedProgramIndex] : undefined
  );

  const isAutoSolvePending = $derived(
    (!isExactSolveMatch && !isCustom && solver.workerError === null) || isOptimizingCustomGear
  );
  const toolbarSolution = $derived(isAutoSolvePending && !isCustom ? null : activeSolution);

  function commitCustomProgram(nextProgram: ProgramInstruction[] | null, label: string) {
    account.setCombatState(
      (prev) => ({
        ...prev,
        customProgram: nextProgram && nextProgram.length > 0 ? nextProgram : null,
      }),
      { label }
    );
  }

  function handleSelectPreset(presetId: string) {
    const preset = COMBAT_SQUAD_PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    selectedProgramIndex = null;
    account.setCombatState(
      (prev) => ({
        ...prev,
        presetId: preset.id,
        pinnedMainControl: preset.pinnedMainControl,
        squad: preset.buildSquad(prev.progressionSource === "roster" ? roster : undefined),
        derivedPolicies: {},
        customProgram: null,
      }),
      { label: `切换预设「${preset.name}」` }
    );
  }

  function handleChangeProgressionSource(source: ProgressionSource) {
    account.setCombatState(
      (prev) => ({
        ...prev,
        progressionSource: source,
        squad: applyProgressionSourceToSquad(prev.squad, source, roster),
      }),
      { label: "切换练度来源" }
    );
  }

  function handleChangeGearScope(gearScope: GearScope) {
    account.setCombatState((prev) => ({ ...prev, gearScope }), {
      label: "切换自动配装范围",
    });
  }

  function handleChangeScenario(scenario: ScenarioMode) {
    selectedProgramIndex = null;
    account.setCombatState((prev) => ({ ...prev, scenario, customProgram: null }), {
      label: "切换战斗场景",
    });
  }

  function handleChangeTimedSeconds(timedSeconds: number) {
    account.setCombatState(
      (prev) => ({ ...prev, timedSeconds, customProgram: null }),
      { label: "调整限时秒数", coalesceKey: "combat-timed-sec" }
    );
  }

  function handleChangePinnedMainControl(pinnedMainControl: string | null) {
    account.setCombatState(
      (prev) => ({ ...prev, pinnedMainControl, customProgram: null }),
      {
        label: pinnedMainControl
          ? `锁定驻场主控「${pinnedMainControl}」`
          : "切换驻场主控为自动推荐",
      }
    );
  }

  function handleSelectEnemy(enemyId: string) {
    const found =
      COMBAT_CATALOG.enemies.find((e) => e.id === enemyId) ?? COMBAT_CATALOG.enemies[0];
    account.setCombatState(
      (prev) => ({
        ...prev,
        target: {
          ...prev.target,
          enemyId: found.id,
          def: found.def,
          poise: found.poise,
          res: { ...found.res },
        },
      }),
      { label: `切换靶场首领「${found.name}」` }
    );
  }

  function handleChangeTargetCount(targetCount: TargetCount) {
    account.setCombatState(
      (prev) => ({
        ...prev,
        target: {
          ...prev.target,
          targetCount,
        },
      }),
      { label: `切换敌方目标数为 ${targetCount}` }
    );
  }

  function handleChangeSlot(
    slotIdx: number,
    nextSlot: SlotLoadoutState,
    markCustomProgression = false,
    label?: string
  ) {
    account.setCombatState(
      (prev) => {
        const baseSquad =
          markCustomProgression && prev.progressionSource !== "custom"
            ? applyProgressionSourceToSquad(prev.squad, prev.progressionSource, roster)
            : prev.squad;
        const nextSquad = [...baseSquad] as CombatPlannerState["squad"];
        nextSquad[slotIdx] = nextSlot;
        return {
          ...prev,
          presetId: "custom",
          progressionSource: markCustomProgression ? "custom" : prev.progressionSource,
          squad: nextSquad,
        };
      },
      { label: label ?? `调整「${nextSlot.operatorName}」配置` }
    );
  }

  function handleSwapSquadSlots(fromIdx: number, toIdx: number) {
    if (fromIdx === toIdx || fromIdx < 0 || toIdx < 0) return;
    account.setCombatState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const tmp = nextSquad[fromIdx]!;
        nextSquad[fromIdx] = nextSquad[toIdx]!;
        nextSquad[toIdx] = tmp;
        return {
          ...prev,
          presetId: "custom",
          squad: nextSquad,
          customProgram: null,
        };
      },
      { label: "调整编队站位顺序" }
    );
  }

  function handleDropOperatorOnSlot(slotIdx: number, nextName: string) {
    const existingIdx = cs.squad.findIndex((s) => s.operatorName === nextName);
    if (existingIdx >= 0) {
      if (existingIdx !== slotIdx) handleSwapSquadSlots(existingIdx, slotIdx);
      return;
    }
    const created = createOperatorLoadout(
      nextName,
      cs.progressionSource === "roster" ? roster[nextName] : undefined
    );
    account.setCombatState(
      (prev) => {
        const oldOp = prev.squad[slotIdx]?.operatorName;
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        nextSquad[slotIdx] = applyProgressionSourceToSquad(
          [created, created, created, created],
          prev.progressionSource,
          roster
        )[0]!;
        return {
          ...prev,
          presetId: "custom",
          pinnedMainControl:
            prev.pinnedMainControl === oldOp ? nextName : prev.pinnedMainControl,
          squad: nextSquad,
          customProgram: null,
        };
      },
      { label: `换入干员「${nextName}」` }
    );
  }

  function handleDropWeaponOnSlot(slotIdx: number, payload: CombatWeaponDragPayload) {
    account.setCombatState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const target = nextSquad[slotIdx]!;
        const op = getCombatOperator(target.operatorId || target.operatorName);
        if (!op || op.weaponType !== payload.weaponType) return prev;
        if (payload.fromSlotIndex != null && payload.fromSlotIndex !== slotIdx) {
          const src = nextSquad[payload.fromSlotIndex]!;
          nextSquad[payload.fromSlotIndex] = {
            ...src,
            weaponId: target.weaponId,
            weaponRanks: [...target.weaponRanks],
            weaponLocked: true,
          };
        }
        nextSquad[slotIdx] = {
          ...target,
          weaponId: payload.weaponId,
          weaponRanks: payload.weaponRanks ? [...payload.weaponRanks] : target.weaponRanks,
          weaponLocked: true,
        };
        return { ...prev, squad: nextSquad };
      },
      { label: `切换武器「${payload.weaponName}」` }
    );
  }

  function handleDropSuitOnSlot(slotIdx: number, payload: CombatSuitDragPayload) {
    account.setCombatState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const target = nextSquad[slotIdx]!;
        const hasConcretePieces = Boolean(payload.equipIds);
        const nextEquips = payload.equipIds
          ? ([...payload.equipIds] as [string, string, string, string])
          : pickRecommendedEquipSetForSuit(target, payload.suitId);
        if (payload.fromSlotIndex != null && payload.fromSlotIndex !== slotIdx) {
          const src = nextSquad[payload.fromSlotIndex]!;
          nextSquad[payload.fromSlotIndex] = {
            ...src,
            equipIds: [...target.equipIds],
            lockedSuitId: null,
            equipLocked: [true, true, true, true],
          };
        }
        nextSquad[slotIdx] = hasConcretePieces
          ? {
              ...target,
              equipIds: nextEquips,
              lockedSuitId: null,
              equipLocked: [true, true, true, true],
            }
          : {
              ...target,
              equipIds: nextEquips,
              lockedSuitId: payload.suitId !== "__custom__" ? payload.suitId : null,
            };
        return { ...prev, squad: nextSquad };
      },
      { label: `套用装备「${payload.suitName}」` }
    );
  }

  function handleDropEquipPieceOnSlot(
    slotIdx: number,
    payload: CombatEquipPieceDragPayload,
    explicitEquipSlot?: 0 | 1 | 2 | 3
  ) {
    account.setCombatState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const target = nextSquad[slotIdx]!;
        const destIdx: 0 | 1 | 2 | 3 =
          explicitEquipSlot ?? (payload.part === 0 ? 0 : payload.part === 1 ? 1 : 2);
        const nextEquips: [string, string, string, string] = [
          ...(effectiveSquad[slotIdx]?.equipIds ?? target.equipIds),
        ];
        const nextLocks: [boolean, boolean, boolean, boolean] = [...target.equipLocked];
        nextEquips[destIdx] = payload.equipId;
        nextLocks[destIdx] = true;
        nextSquad[slotIdx] = {
          ...target,
          equipIds: nextEquips,
          equipLocked: nextLocks,
        };
        return { ...prev, squad: nextSquad };
      },
      { label: `装入散件「${payload.equipName}」` }
    );
  }

  function handleOptimizeGearForCustomProgram() {
    if (!cs.customProgram || !customGearContextSignature) return;
    const ctxSig = customGearContextSignature;
    const req = buildCombatSolveV2Request(cs, roster, { pinCurrentProgram: true });
    const reqSig = JSON.stringify(buildCombatSolveV2Request(cs, roster));
    const sqSig = currentSquadSignature;
    isOptimizingCustomGear = true;
    solver.dispatchSolve(
      req,
      (res) => {
        isOptimizingCustomGear = false;
        solvedEntry = {
          requestSignature: reqSig,
          squadSignature: sqSig,
          response: res,
        };
        if (res.pinnedSolution) {
          const pinnedLoadout = res.pinnedSolution.squadLoadout;
          customOptimizedGear = { signature: ctxSig, loadout: pinnedLoadout };
          account.setCombatState(
            (prev) => ({
              ...prev,
              squad: applyTierGearChoicesToSquad(prev.squad, pinnedLoadout),
            }),
            { label: "按当前轴自动配装" }
          );
        }
      },
      () => {
        isOptimizingCustomGear = false;
      }
    );
  }

  function handleApplyMatchedGearToCards() {
    if (!recommendedSolution || cs.gearScope === "locked_only") return;
    account.setCombatState(
      (prev) => {
        const applied = applyTierGearChoicesToSquad(
          prev.squad,
          recommendedSolution.squadLoadout
        );
        const lockedSquad = applied.map((slot) =>
          slot.operatorName
            ? {
                ...slot,
                weaponLocked:
                  prev.gearScope === "weapons_and_equips" ? true : slot.weaponLocked,
                equipLocked: [true, true, true, true] as [boolean, boolean, boolean, boolean],
              }
            : slot
        ) as CombatPlannerState["squad"];
        return { ...prev, squad: lockedSquad };
      },
      { label: `锁定「${recommendedSolution.tierLabel}」自动配装` }
    );
  }

  function handleResetOverridesToAuto() {
    selectedProgramIndex = null;
    account.setCombatState(
      (prev) => resetCombatOverridesToAuto(prev, effectiveSquad),
      { label: "恢复全部自动推荐" }
    );
  }

  function handleInspectOperator(idOrName: string) {
    account.inspectOperator(idOrName);
  }

  function scrollToReference() {
    referenceSectionEl?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  const statsSlots = $derived(
    cs.squad.map((slot, idx) => {
      const wSlot = workingSquad[idx] ?? slot;
      const effSlot = effectiveSquad[idx] ?? wSlot;
      const panel =
        (slot.operatorName
          ? activeSolution?.panels.find((p) => p.operatorName === slot.operatorName)
          : null) ??
        syncPanelsRes.panels[idx] ??
        null;
      return {
        slotIndex: idx,
        loadout: wSlot,
        effectiveWeaponId: effSlot.weaponId,
        effectiveEquipIds: effSlot.equipIds,
        panel,
      };
    })
  );

  function getSlotMeta(idx: number) {
    const slot = cs.squad[idx]!;
    const wSlot = workingSquad[idx] ?? slot;
    const effSlot = effectiveSquad[idx] ?? wSlot;
    const op = getCombatOperator(wSlot.operatorId || wSlot.operatorName);
    const panel =
      (slot.operatorName
        ? activeSolution?.panels.find((p) => p.operatorName === slot.operatorName)
        : null) ??
      syncPanelsRes.panels[idx] ??
      null;
    const roleRep =
      activeSolution?.resolvedRoles.find((r) => r.slot === idx) ??
      syncPanelsRes.resolvedRoles.find((r) => r.slot === idx);
    const chargeRep = activeSolution?.chargeBySlot.find((c) => c.slot === idx);
    const masteryRep = activeSolution?.masteryBySlot?.find((m) => m.slot === idx);
    const allEquipsLocked = wSlot.equipLocked.every(Boolean);
    const slotWeaponPending =
      isAutoSolvePending && cs.gearScope === "weapons_and_equips" && !wSlot.weaponLocked;
    const slotEquipPending =
      isAutoSolvePending && cs.gearScope !== "locked_only" && !allEquipsLocked;
    return {
      slot,
      wSlot,
      effSlot,
      op,
      panel,
      roleRep,
      chargeRep,
      masteryRep,
      slotWeaponPending,
      slotEquipPending,
      slotPanelPending: slotWeaponPending || slotEquipPending,
      slotChargePending: !isExactSolveMatch && !isCustom && solver.workerError === null,
      isMain: slot.operatorName === resolvedMainControl,
      isMainPinned: cs.pinnedMainControl === slot.operatorName,
    };
  }
</script>

<div class="cp-page">
  <!-- 1. Top Toolbar -->
  <CombatPlannerToolbar
    combatState={cs}
    {roster}
    activeSolution={toolbarSolution}
    {resolvedMainControl}
    {overrideSummary}
    isSolving={solver.isSolving}
    workerError={solver.workerError}
    onSelectPreset={handleSelectPreset}
    onChangeProgressionSource={handleChangeProgressionSource}
    onChangeGearScope={handleChangeGearScope}
    onChangeScenario={handleChangeScenario}
    onChangeTimedSeconds={handleChangeTimedSeconds}
    onChangePinnedMainControl={handleChangePinnedMainControl}
    onSelectEnemy={handleSelectEnemy}
    onChangeTargetCount={handleChangeTargetCount}
    onResetOverridesToAuto={handleResetOverridesToAuto}
  />

  <!-- 2. Four Squad Cards -->
  <section data-tour="combat-squad" class="cp-squad-sec">
    {#if isMobileSquad}
      <div class="cp-mobile-tiles">
        {#each cs.squad as _slot, idx (`m-tile-${idx}`)}
          {const meta = $derived(getSlotMeta(idx))}
          {const isSelected = $derived(mobileActiveSlot === idx)}
          {const portrait = $derived(resolveOperatorPortraitUrl(meta.wSlot.operatorName))}
          {const wpn = $derived(COMBAT_CATALOG.weapons[meta.effSlot.weaponId])}
          {const suitIcon = $derived(meta.panel?.activeSuitId
            ? resolveSuitIcon(meta.panel.activeSuitId)
            : resolveEquipIcon(meta.effSlot.equipIds[0], 0))}
          {const hasManualLock = $derived(meta.wSlot.weaponLocked ||
            Boolean(meta.wSlot.lockedSuitId) ||
            meta.wSlot.equipLocked.some(Boolean) ||
            meta.wSlot.roleIntent !== "auto")}
          {const roleText = $derived(meta.panel?.activeStance ||
            meta.roleRep?.badge ||
            MOBILE_ROLE_SHORT[meta.roleRep?.resolved ?? "sub_core"] ||
            "副C")}
          <button
            type="button"
            aria-expanded={isSelected}
            class={[
              "cp-mtile",
              isSelected && "is-selected",
              !isSelected && meta.isMain && "is-main",
            ]}
            onclick={() => (mobileActiveSlot = mobileActiveSlot === idx ? null : idx)}
          >
            <div class="cp-mtile-top">
              <span class={["cp-mtile-num font-display-num", idx === 0 && "is-first"]}>
                0{idx + 1}
              </span>
              <span class="cp-mtile-dots">
                {#if hasManualLock}
                  <Lock size={10} class="cp-ico-warn" />
                {/if}
                {#if meta.chargeRep && meta.chargeRep.status !== "no_target"}
                  <span
                    aria-hidden="true"
                    class={["cp-cdot", `st-${meta.chargeRep.status}`]}
                  ></span>
                {/if}
              </span>
            </div>

            <div class="cp-mtile-ava">
              {#if portrait}
                <img src={portrait} alt={meta.wSlot.operatorName} decoding="async" />
              {/if}
              {#if meta.op}
                <span
                  aria-hidden="true"
                  class="cp-mtile-el"
                  style={`background:${ELEMENT_COLORS[meta.op.element]};`}
                ></span>
              {/if}
              {#if meta.isMain}
                <span class="cp-mtile-main">主控</span>
              {/if}
              {#if suitIcon}
                <span class="cp-mtile-badge is-left">
                  <img src={suitIcon} alt="" decoding="async" />
                </span>
              {/if}
              {#if wpn?.icon}
                <span class="cp-mtile-badge is-right">
                  <img src={wpn.icon} alt="" decoding="async" />
                </span>
              {/if}
              {#if meta.op}
                <span
                  aria-hidden="true"
                  class="cp-mtile-rarity"
                  style={`background:${rarityColorVar(meta.op.rarity)};`}
                ></span>
              {/if}
            </div>

            <div class="cp-mtile-name">
              <span>{meta.wSlot.operatorName}</span>
              <ChevronDown size={10} class={isSelected ? "cp-chev-up" : "cp-chev"} />
            </div>

            <div class="cp-mtile-sub tabular-nums">
              <span class="cp-mtile-role">{roleText}</span>
              {#if meta.panel}
                <span class={meta.chargeRep?.status === "deficit" ? "cp-deficit" : ""}>
                  {Math.round(meta.panel.ultChargeEff * 100)}%
                </span>
              {/if}
            </div>
          </button>
        {/each}
      </div>

      {#if mobileActiveSlot !== null && cs.squad[mobileActiveSlot]}
        {const idx = $derived(mobileActiveSlot)}
        {const meta = $derived(getSlotMeta(idx))}
        <CombatSquadCard
          slotIndex={idx}
          loadout={meta.wSlot}
          gearScope={cs.gearScope}
          progressionSource={cs.progressionSource}
          effectiveWeaponId={meta.effSlot.weaponId}
          effectiveEquipIds={meta.effSlot.equipIds}
          panel={meta.panel}
          roleReport={meta.roleRep}
          chargeReport={meta.chargeRep}
          masteryReport={meta.masteryRep}
          slot0CdReduceSec={squadSlot0CdReduceSec}
          {squadNames}
          rosterEntry={roster[meta.slot.operatorName]}
          isMainControl={meta.isMain}
          isMainPinned={meta.isMainPinned}
          isFineTuning={fineTuneSlot === idx}
          isWeaponPending={meta.slotWeaponPending}
          isEquipPending={meta.slotEquipPending}
          isPanelPending={meta.slotPanelPending}
          isChargePending={meta.slotChargePending}
          onChangeSlot={(next, markCustom) => handleChangeSlot(idx, next, markCustom)}
          onTogglePinMainControl={() =>
            handleChangePinnedMainControl(meta.isMainPinned ? null : meta.slot.operatorName)}
          onMoveSlot={(delta) => {
            const target = idx + delta;
            if (target >= 0 && target < 4) {
              handleSwapSquadSlots(idx, target);
              mobileActiveSlot = target;
            }
          }}
          onSwapSquadSlot={(fromIdx) => handleSwapSquadSlots(fromIdx, idx)}
          onDropOperator={(nm) => handleDropOperatorOnSlot(idx, nm)}
          onDropWeapon={(p) => handleDropWeaponOnSlot(idx, p)}
          onDropSuit={(p) => handleDropSuitOnSlot(idx, p)}
          onDropEquipPiece={(p, explicitSlot) =>
            handleDropEquipPieceOnSlot(idx, p, explicitSlot)}
          onToggleFineTune={() => (fineTuneSlot = fineTuneSlot === idx ? null : idx)}
          onCloseFineTune={() => {
            if (fineTuneSlot === idx) fineTuneSlot = null;
          }}
          onInspectTheorycraft={() => {
            theorycraftSlot = idx;
            referenceTab = "theorycraft";
            scrollToReference();
          }}
          onOpenStatsInspector={(tab = "attributes") => {
            fineTuneSlot = null;
            statsInspector = { slotIndex: idx, tab };
          }}
          onInspectOperator={handleInspectOperator}
          onCollapseMobile={() => (mobileActiveSlot = null)}
        />
      {/if}
    {:else}
      <div class="cp-squad-grid">
        {#each cs.squad as _slot, idx (`squad-card-${idx}`)}
          {const meta = $derived(getSlotMeta(idx))}
          <CombatSquadCard
            slotIndex={idx}
            loadout={meta.wSlot}
            gearScope={cs.gearScope}
            progressionSource={cs.progressionSource}
            effectiveWeaponId={meta.effSlot.weaponId}
            effectiveEquipIds={meta.effSlot.equipIds}
            panel={meta.panel}
            roleReport={meta.roleRep}
            chargeReport={meta.chargeRep}
            masteryReport={meta.masteryRep}
            slot0CdReduceSec={squadSlot0CdReduceSec}
            {squadNames}
            rosterEntry={roster[meta.slot.operatorName]}
            isMainControl={meta.isMain}
            isMainPinned={meta.isMainPinned}
            isFineTuning={fineTuneSlot === idx}
            isWeaponPending={meta.slotWeaponPending}
            isEquipPending={meta.slotEquipPending}
            isPanelPending={meta.slotPanelPending}
            isChargePending={meta.slotChargePending}
            onChangeSlot={(next, markCustom) => handleChangeSlot(idx, next, markCustom)}
            onTogglePinMainControl={() =>
              handleChangePinnedMainControl(meta.isMainPinned ? null : meta.slot.operatorName)}
            onMoveSlot={(delta) => {
              const target = idx + delta;
              if (target >= 0 && target < 4) handleSwapSquadSlots(idx, target);
            }}
            onSwapSquadSlot={(fromIdx) => handleSwapSquadSlots(fromIdx, idx)}
            onDropOperator={(nm) => handleDropOperatorOnSlot(idx, nm)}
            onDropWeapon={(p) => handleDropWeaponOnSlot(idx, p)}
            onDropSuit={(p) => handleDropSuitOnSlot(idx, p)}
            onDropEquipPiece={(p, explicitSlot) =>
              handleDropEquipPieceOnSlot(idx, p, explicitSlot)}
            onToggleFineTune={() => (fineTuneSlot = fineTuneSlot === idx ? null : idx)}
            onCloseFineTune={() => {
              if (fineTuneSlot === idx) fineTuneSlot = null;
            }}
            onInspectTheorycraft={() => {
              theorycraftSlot = idx;
              referenceTab = "theorycraft";
              scrollToReference();
            }}
            onOpenStatsInspector={(tab = "attributes") => {
              fineTuneSlot = null;
              statsInspector = { slotIndex: idx, tab };
            }}
            onInspectOperator={handleInspectOperator}
          />
        {/each}
      </div>
    {/if}
  </section>

  <CombatStatsInspectorModal
    open={statsInspector !== null}
    initialTab={statsInspector?.tab ?? "attributes"}
    activeSlotIndex={statsInspector?.slotIndex ?? 0}
    slots={statsSlots}
    gearScope={cs.gearScope}
    onSelectSlot={(slotIdx) => {
      statsInspector = statsInspector
        ? { ...statsInspector, slotIndex: slotIdx }
        : { slotIndex: slotIdx, tab: "attributes" };
    }}
    onInspectOperator={handleInspectOperator}
    onClose={() => (statsInspector = null)}
  />

  <CombatImportModal
    bind:open={showImportModal}
    squad={effectiveSquad}
    mainControlOp={resolvedMainControl}
    scenario={cs.scenario}
    currentProgram={editableProgram}
    onClose={() => (showImportModal = false)}
    onImportProgram={({
      program,
      syncSquadOperators,
      mentionedOperators,
      detectedMainControl,
      detectedScenario,
    }) => {
      selectedProgramIndex = null;
      account.setCombatState(
        (prev) => {
          let nextSquad = prev.squad;
          if (syncSquadOperators && mentionedOperators.length > 0) {
            const kept = prev.squad.filter((s) =>
              mentionedOperators.includes(s.operatorName)
            );
            const added = mentionedOperators
              .filter((nm) => !kept.some((s) => s.operatorName === nm))
              .map((nm) =>
                createOperatorLoadout(
                  nm,
                  prev.progressionSource === "roster" ? roster[nm] : undefined
                )
              );
            const merged = [...kept, ...added, ...prev.squad].reduce<SlotLoadoutState[]>(
              (acc, item) => {
                if (acc.length < 4 && !acc.some((x) => x.operatorName === item.operatorName)) {
                  acc.push(item);
                }
                return acc;
              },
              []
            );
            if (merged.length === 4) {
              nextSquad = merged as CombatPlannerState["squad"];
            }
          }
          return {
            ...prev,
            scenario: detectedScenario ?? prev.scenario,
            pinnedMainControl:
              detectedMainControl &&
              nextSquad.some((s) => s.operatorName === detectedMainControl)
                ? detectedMainControl
                : prev.pinnedMainControl,
            squad: nextSquad,
            customProgram: program,
          };
        },
        { label: "导入排轴文本" }
      );
    }}
  />

  <!-- 3. Primary Stage: Cue Track + Live Stage Player + Multi-Lane Timeline -->
  <CombatCueTrack
    {tiers}
    activeTier={effectiveActiveTier}
    {activeSolution}
    heroSolution={toolbarSolution}
    synergyScore={synergyReport
      ? {
          score: synergyReport.compatibilityScore,
          verdictLabel: synergyReport.verdictLabel,
          tone: synergyReport.verdictTone,
        }
      : null}
    isSolving={solver.isSolving || isOptimizingCustomGear}
    isPendingSolve={!isExactSolveMatch && !isCustom && solver.workerError === null}
    isStale={isSameSquadStale && !isCustom && solver.workerError === null}
    {isCustom}
    {hasUnlockedGearDiff}
    squad={effectiveSquad}
    {squadNames}
    paletteBySlot={syncPanelsRes.paletteBySlot}
    enemyId={cs.target.enemyId}
    enemyName={resolvedEnemyName}
    enemyLevel={cs.target.level}
    {derivedPoliciesMeta}
    derivedPolicyValues={cs.derivedPolicies}
    {selectedProgramIndex}
    {playback}
    bind:trackContainerEl
    onSelectTier={(tier: TierKey) => {
      selectedProgramIndex = null;
      account.setCombatState(
        (prev) => ({ ...prev, activeTier: tier, customProgram: null }),
        { label: `切换排轴方案至「${tier}」` }
      );
    }}
    onSelectProgramIndex={(idx) => (selectedProgramIndex = idx)}
    onApplyMatchedGearToCards={handleApplyMatchedGearToCards}
    onOptimizeGearForCustomProgram={handleOptimizeGearForCustomProgram}
    onResetToRecommended={() => {
      selectedProgramIndex = null;
      commitCustomProgram(null, "恢复推荐排轴");
    }}
    onOpenImportModal={() => (showImportModal = true)}
    onInspectSynergy={() => {
      referenceTab = "synergy";
      scrollToReference();
    }}
    onChangeDerivedPolicy={(key: string, mode: DerivedMovePolicyMode) => {
      account.setCombatState(
        (prev) => ({
          ...prev,
          derivedPolicies: { ...prev.derivedPolicies, [key]: mode },
          customProgram: null,
        }),
        { label: "调整派生动作策略" }
      );
    }}
    onInsertMove={(
      operatorName: string,
      action: InstructionActionKind,
      formId?: string
    ) => {
      const res = insertProgramInstruction(editableProgram, effectiveSquad, {
        operatorName,
        action,
        formId,
        afterProgramIndex: selectedProgramIndex,
        scenario: cs.scenario,
      });
      selectedProgramIndex = res.nextSelectedIndex;
      commitCustomProgram(res.program, res.label);
    }}
    onInsertHold={(holdKind: HoldKind, holdMs?: number) => {
      const res = insertProgramInstruction(editableProgram, effectiveSquad, {
        operatorName: resolvedMainControl,
        action: "hold",
        holdKind,
        holdMs,
        afterProgramIndex: selectedProgramIndex,
        scenario: cs.scenario,
      });
      selectedProgramIndex = res.nextSelectedIndex;
      commitCustomProgram(res.program, res.label);
    }}
    onDropCue={(payload: CombatStepDragPayload, target: CueDropTarget) => {
      const res = applyCueTrackDrop(
        editableProgram,
        effectiveSquad,
        resolvedMainControl,
        payload,
        target
      );
      if (res) {
        selectedProgramIndex = res.nextSelectedIndex;
        commitCustomProgram(res.program, res.label);
      }
    }}
  />

  <!-- 4. Selected Cue Inspector -->
  {#if selectedCue && activeSolution}
    <CombatStepInspector
      cue={selectedCue}
      instruction={selectedInstruction}
      totalCues={activeSolution.cues.length}
      squad={effectiveSquad}
      activeStance={activeSolution.panels.find((p) => p.operatorName === selectedCue.operatorName)?.activeStance}
      dockedMobile={!playback.isPlayerOpen}
      onSelectPrev={() => {
        if (selectedProgramIndex != null && selectedProgramIndex > 0) {
          selectedProgramIndex -= 1;
        }
      }}
      onSelectNext={() => {
        if (selectedProgramIndex != null && selectedProgramIndex + 1 < activeSolution.cues.length) {
          selectedProgramIndex += 1;
        }
      }}
      onPlayFromCue={() => {
        playback.setIsPlayerOpen(true);
        playback.handleSeekTime(selectedCue.pressElapsedMs / 1000);
        playback.setIsPlaying(true);
      }}
      onMoveStep={(delta) => {
        const res = moveProgramInstruction(editableProgram, selectedCue.programIndex, delta);
        if (res) {
          selectedProgramIndex = res.nextSelectedIndex;
          commitCustomProgram(res.program, "调整步骤顺序");
        }
      }}
      onDuplicateStep={() => {
        const res = duplicateProgramInstruction(editableProgram, selectedCue.programIndex);
        if (res) {
          selectedProgramIndex = res.nextSelectedIndex;
          commitCustomProgram(res.program, "复制操作步骤");
        }
      }}
      onDeleteStep={() => {
        const res = deleteProgramInstruction(
          editableProgram,
          selectedCue.programIndex,
          selectedProgramIndex
        );
        if (res) {
          selectedProgramIndex = res.nextSelectedIndex;
          commitCustomProgram(res.program, "删除操作步骤");
        }
      }}
      onPatchInstruction={(patch) => {
        const next = patchProgramInstruction(
          editableProgram,
          effectiveSquad,
          selectedCue.programIndex,
          patch
        );
        if (next) commitCustomProgram(next, "修改施放时机");
      }}
      onInspectOperator={handleInspectOperator}
      onClose={() => (selectedProgramIndex = null)}
    />
  {/if}

  <!-- 5. Rotation Audit -->
  {#if activeSolution}
    <div class={["cp-fade", isSameSquadStale && !isCustom && "is-stale"]}>
      <CombatRotationAuditPanel
        {activeSolution}
        benchmarkSolution={recommendedSolution}
        comparison={customReplay?.comparison}
        {isCustom}
        onSelectProgramIndex={(idx) => (selectedProgramIndex = idx)}
        onOptimizeGearForCustom={handleOptimizeGearForCustomProgram}
        onResetToRecommended={() => {
          selectedProgramIndex = null;
          commitCustomProgram(null, "恢复推荐排轴");
        }}
      />
    </div>

    <!-- 6. Bottom Reference Tabs -->
    <div
      bind:this={referenceSectionEl}
      class={["cp-ref", isSameSquadStale && !isCustom && "is-stale"]}
    >
      <div role="tablist" aria-label="深度数据分析视图" class="cp-tablist">
        {#each REFERENCE_TABS as [tabId, desktopTitle, mobileTitle] (tabId)}
          {const active = $derived(referenceTab === tabId)}
          <button
            type="button"
            role="tab"
            aria-selected={active}
            class={["cp-tab", active && "is-active"]}
            onclick={() => (referenceTab = tabId)}
          >
            {#if tabId === "theorycraft"}
              <Table2 size={14} />
            {:else if tabId === "synergy"}
              <GitBranch size={14} />
            {:else if tabId === "analytics"}
              <BarChart3 size={14} />
            {:else}
              <ListOrdered size={14} />
            {/if}
            <span class="cp-tab-d">{desktopTitle}</span>
            <span class="cp-tab-m">{mobileTitle}</span>
          </button>
        {/each}
      </div>

      {#if referenceTab === "theorycraft"}
        <CombatTheorycraftPanel
          combatState={cs}
          {effectiveSquad}
          solution={activeSolution}
          focusSlotIndex={theorycraftSlot}
          onSelectFocusSlot={(slotIdx) => (theorycraftSlot = slotIdx)}
          onSwapSquadSlots={handleSwapSquadSlots}
          onDropWeaponOnSlot={handleDropWeaponOnSlot}
          onDropSuitOnSlot={handleDropSuitOnSlot}
          onChangeSlot={(slotIdx, nextSlot, lbl) =>
            handleChangeSlot(slotIdx, nextSlot, true, lbl)}
        />
      {:else if referenceTab === "synergy" && synergyReport}
        <CombatSynergyPanel synergy={synergyReport} onInspectOperator={handleInspectOperator} />
      {:else if referenceTab === "analytics"}
        <CombatAnalyticsPanel
          combatState={cs}
          solution={activeSolution}
          onChangeTarget={(nextTarget) =>
            account.setCombatState((prev) => ({ ...prev, target: nextTarget }), {
              label: "修改靶场抗性配置",
            })}
        />
      {:else if referenceTab === "steps"}
        <section class="cp-ledger">
          <div class="cp-ledger-mobile tabular-nums">
            {#each activeSolution.cues as c (`m-row-cue-${c.programIndex}`)}
              {const isSel = $derived(selectedProgramIndex === c.programIndex)}
              <button
                type="button"
                class={["cp-lrow-m", isSel && "is-sel"]}
                onclick={() => (selectedProgramIndex = c.programIndex)}
              >
                <div class="cp-lrow-top">
                  <div class="cp-lrow-id">
                    <span class="cp-lrow-no font-display-num">
                      {c.pressNumber != null ? `#${c.pressNumber}` : "等"}
                    </span>
                    <span class="cp-lrow-t font-display-num">
                      {(c.pressElapsedMs / 1000).toFixed(2)}s
                    </span>
                    <OperatorAvatar name={c.operatorName} size="xs" />
                    <span class="cp-lrow-act">{c.operatorName} {c.actionLabel}</span>
                  </div>
                  <div class="cp-lrow-dmg">
                    <strong>{c.totalDamage > 0 ? formatWan(c.totalDamage) : "—"}</strong>
                    <span class="cp-lrow-cum font-display-num">累{formatWan(c.cumulativeDamage)}</span>
                  </div>
                </div>
                <div class="cp-lrow-sub">
                  <span class="cp-lrow-note">
                    {#if c.blockedReason}
                      <strong class="cp-txt-danger">{c.blockedReason}</strong>
                    {:else if c.coverageWarning}
                      <strong class="cp-txt-warn">{c.coverageWarning}</strong>
                    {:else}
                      {[c.cueBadge, c.isOffField ? "脱手" : ""].filter(Boolean).join(" / ") || "—"}
                    {/if}
                    {(c.blockedReason || c.coverageWarning) && c.isOffField ? " / 脱手" : ""}
                  </span>
                  <span class="cp-lrow-sp">
                    技力 {formatSpBars(c.spBefore)} → {formatSpBars(c.spAfter)}
                  </span>
                </div>
              </button>
            {/each}
          </div>

          <div class="cp-ledger-desktop">
            <table class="cp-table tabular-nums">
              <thead>
                <tr>
                  <th>#</th>
                  <th>阶段</th>
                  <th>操作时间</th>
                  <th>停表时间</th>
                  <th>干员与动作</th>
                  <th>本步作用</th>
                  <th class="r">技力变化</th>
                  <th class="r">本步伤害</th>
                  <th class="r">累计总伤</th>
                </tr>
              </thead>
              <tbody>
                {#each activeSolution.cues as c (`row-cue-${c.programIndex}`)}
                  {const isSel = $derived(selectedProgramIndex === c.programIndex)}
                  <tr
                    class={["cp-tr", isSel && "is-sel"]}
                    onclick={() => (selectedProgramIndex = c.programIndex)}
                  >
                    <td class="cp-no font-display-num">
                      {c.pressNumber != null ? `#${c.pressNumber}` : "等"}
                    </td>
                    <td class="cp-muted">{SECTION_KIND_LABELS[c.section]}</td>
                    <td class="cp-strong font-display-num">{(c.pressElapsedMs / 1000).toFixed(2)}s</td>
                    <td class="cp-sec font-display-num">{(c.pressCombatMs / 1000).toFixed(2)}s</td>
                    <td>
                      <div class="cp-op-cell">
                        <OperatorAvatar name={c.operatorName} size="xs" />
                        <strong>{c.operatorName} {c.actionLabel}</strong>
                        {#if c.isOffField}
                          <span class="cp-off-tag">脱手</span>
                        {/if}
                      </div>
                    </td>
                    <td class="cp-sec">
                      {#if c.blockedReason}
                        <span class="cp-txt-danger-b">{c.blockedReason}</span>
                      {:else if c.coverageWarning}
                        <span class="cp-txt-warn-b">{c.coverageWarning}</span>
                      {:else}
                        {c.cueBadge || "—"}
                      {/if}
                    </td>
                    <td class="r cp-sec">{formatSpBars(c.spBefore)} → {formatSpBars(c.spAfter)}</td>
                    <td class="r cp-semi">{c.totalDamage > 0 ? formatWan(c.totalDamage) : "—"}</td>
                    <td class="r cp-strong font-display-num">{formatWan(c.cumulativeDamage)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </section>
      {/if}
    </div>
  {:else if !isCustom && solver.workerError === null}
    <section aria-hidden="true" class="cp-skel">
      <div class="cp-skel-head">
        <span class="cp-skel-bar w-44"></span>
        <span class="cp-skel-bar w-28"></span>
      </div>
      <div class="cp-skel-rows">
        {#each [0, 1, 2, 3] as row (`skel-${row}`)}
          <div class="cp-skel-row">
            <span class="cp-skel-bar w-24"></span>
            <span class="cp-skel-bar w-48"></span>
            <span class="cp-skel-bar w-20"></span>
          </div>
        {/each}
      </div>
    </section>
  {/if}
</div>

<style>
  .cp-page {
    display: flex;
    width: 100%;
    flex-direction: column;
    gap: 0.75rem;
  }
  .cp-squad-sec {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .cp-mobile-tiles {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 0.375rem;
  }
  .cp-mtile {
    position: relative;
    display: flex;
    min-width: 0;
    flex-direction: column;
    align-items: center;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.375rem;
    text-align: center;
    color: var(--ink);
  }
  .cp-mtile.is-main { border-color: var(--accent); }
  .cp-mtile.is-selected {
    border-color: var(--ink);
    background: color-mix(in srgb, var(--accent-bg) 55%, transparent);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--ink) 20%, transparent);
  }
  .cp-mtile-top {
    margin-bottom: 0.25rem;
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 0.125rem;
    font-size: 9.5px;
    line-height: 1;
  }
  .cp-mtile-num {
    border-radius: 3px;
    background: var(--surface-subtle);
    padding: 2px 4px;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .cp-mtile-num.is-first { background: var(--ink); color: var(--surface); }
  .cp-mtile-dots { display: inline-flex; align-items: center; gap: 2px; }
  .cp-cdot { width: 6px; height: 6px; border-radius: 999px; background: var(--ok); }
  .cp-cdot.st-deficit { background: var(--danger); }
  .cp-cdot.st-tight { background: var(--warn); }
  .cp-mtile-ava {
    position: relative;
    height: 2.75rem;
    width: 2.75rem;
    flex-shrink: 0;
    overflow: hidden;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
  }
  .cp-mtile-ava > img { height: 100%; width: 100%; object-fit: cover; object-position: top; }
  .cp-mtile-el {
    position: absolute;
    top: 2px;
    right: 2px;
    height: 6px;
    width: 6px;
    border-radius: 999px;
    box-shadow: 0 0 0 1px var(--surface);
  }
  .cp-mtile-main {
    position: absolute;
    top: 0;
    left: 0;
    border-bottom-right-radius: 3px;
    background: var(--accent-bright);
    padding: 0 4px;
    font-size: 8.5px;
    line-height: 12px;
    font-weight: 800;
    color: var(--accent-ink);
  }
  .cp-mtile-badge {
    position: absolute;
    bottom: 2px;
    display: inline-flex;
    height: 1rem;
    width: 1rem;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-top: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface) 95%, transparent);
  }
  .cp-mtile-badge.is-left { left: 0; border-right: 1px solid var(--border); border-top-right-radius: 3px; }
  .cp-mtile-badge.is-right { right: 0; border-left: 1px solid var(--border); border-top-left-radius: 3px; }
  .cp-mtile-badge img { height: 100%; width: 100%; object-fit: contain; padding: 0.5px; }
  .cp-mtile-rarity { position: absolute; inset: auto 0 0 0; height: 2px; }
  .cp-mtile-name {
    margin-top: 0.25rem;
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: center;
    gap: 2px;
    font-size: 11px;
    line-height: 1.25;
    font-weight: 700;
    color: var(--ink);
  }
  .cp-mtile-name span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .cp-mtile-sub {
    margin-top: 2px;
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: center;
    gap: 0.25rem;
    font-size: 9.5px;
    line-height: 1;
    color: var(--ink-muted);
  }
  .cp-mtile-role { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .cp-deficit { font-weight: 700; color: var(--danger); }
  :global(.cp-ico-warn) { color: var(--warn); }
  :global(.cp-chev) { flex-shrink: 0; color: var(--ink-muted); transition: transform 0.15s ease; }
  :global(.cp-chev-up) { flex-shrink: 0; color: var(--ink); transform: rotate(180deg); transition: transform 0.15s ease; }

  .cp-squad-grid {
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.625rem;
  }
  @media (min-width: 640px) { .cp-squad-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .cp-squad-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }

  .cp-fade { transition: opacity 0.18s ease; }
  .cp-fade.is-stale, .cp-ref.is-stale { opacity: 0.55; }
  .cp-ref {
    margin-top: 0.25rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    transition: opacity 0.18s ease;
  }
  .cp-tablist {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    border-bottom: 1px solid var(--border);
  }
  @media (min-width: 640px) {
    .cp-tablist { display: flex; align-items: center; gap: 0.25rem; }
  }
  .cp-tab {
    position: relative;
    margin-bottom: -1px;
    display: inline-flex;
    height: 2.25rem;
    align-items: center;
    justify-content: center;
    gap: 0.375rem;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    padding: 0 0.5rem;
    font-size: 0.75rem;
    font-weight: 500;
    color: var(--ink-muted);
    transition: color 0.14s ease, border-color 0.14s ease;
  }
  .cp-tab:hover { color: var(--ink); }
  .cp-tab.is-active {
    border-bottom-color: var(--ink);
    font-weight: 700;
    color: var(--ink);
  }
  .cp-tab-d { display: none; }
  .cp-tab-m { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (min-width: 640px) {
    .cp-tab { padding: 0 0.875rem; }
    .cp-tab-d { display: inline; }
    .cp-tab-m { display: none; }
  }

  .cp-ledger {
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.625rem;
  }
  @media (min-width: 640px) { .cp-ledger { padding: 0.75rem; } }
  .cp-ledger-mobile { display: flex; flex-direction: column; font-size: 0.75rem; }
  .cp-ledger-desktop { display: none; overflow-x: auto; }
  @media (min-width: 768px) {
    .cp-ledger-mobile { display: none; }
    .cp-ledger-desktop { display: block; }
  }
  .cp-lrow-m {
    display: flex;
    width: 100%;
    flex-direction: column;
    gap: 0.25rem;
    border: 0;
    border-bottom: 1px solid var(--border-subtle);
    background: transparent;
    padding: 0.5rem 0.375rem;
    text-align: left;
    color: var(--ink);
  }
  .cp-lrow-m:last-child { border-bottom: 0; }
  .cp-lrow-m.is-sel { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .cp-lrow-top { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .cp-lrow-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  .cp-lrow-no { width: 1.5rem; flex-shrink: 0; font-weight: 700; color: var(--ink-secondary); }
  .cp-lrow-t { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .cp-lrow-act { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 700; color: var(--ink); }
  .cp-lrow-dmg { flex-shrink: 0; text-align: right; }
  .cp-lrow-cum { margin-left: 0.25rem; font-size: 0.656rem; color: var(--ink-muted); }
  .cp-lrow-sub {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding-left: 1.5rem;
    font-size: 0.656rem;
    color: var(--ink-muted);
  }
  .cp-lrow-note { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .cp-lrow-sp { flex-shrink: 0; }
  .cp-txt-danger { color: var(--danger); }
  .cp-txt-warn { color: var(--warn); }
  .cp-txt-danger-b { font-weight: 700; color: var(--danger); }
  .cp-txt-warn-b { font-weight: 700; color: var(--warn); }

  .cp-table { width: 100%; min-width: 760px; border-collapse: collapse; font-size: 0.75rem; }
  .cp-table thead tr {
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    text-align: left;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .cp-table th, .cp-table td { padding: 0.375rem 0.5rem; }
  .cp-table th { padding: 0.5rem; }
  .cp-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .cp-table tbody tr:last-child { border-bottom: 0; }
  .cp-tr { cursor: pointer; }
  .cp-tr:hover { background: color-mix(in srgb, var(--surface-subtle) 60%, transparent); }
  .cp-tr.is-sel { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .r { text-align: right; }
  .cp-no { font-weight: 700; color: var(--ink-secondary); }
  .cp-muted { color: var(--ink-muted); }
  .cp-sec { color: var(--ink-secondary); }
  .cp-semi { font-weight: 600; color: var(--ink); }
  .cp-strong { font-weight: 700; color: var(--ink); }
  .cp-op-cell { display: flex; align-items: center; gap: 0.375rem; }
  .cp-off-tag {
    border-radius: 3px;
    background: var(--surface-subtle);
    padding: 0 0.25rem;
    font-size: 0.625rem;
    color: var(--ink-muted);
  }

  .cp-skel {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.875rem;
  }
  .cp-skel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 0.625rem;
  }
  .cp-skel-rows { display: flex; flex-direction: column; gap: 0.5rem; }
  .cp-skel-row {
    display: flex;
    height: 2rem;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    border-radius: 4px;
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    padding: 0 0.625rem;
  }
  .cp-skel-bar {
    height: 0.875rem;
    border-radius: 4px;
    background: color-mix(in srgb, var(--border) 70%, transparent);
    animation: cp-pulse 1.4s ease-in-out infinite;
  }
  .w-20 { width: 5rem; }
  .w-24 { width: 6rem; }
  .w-28 { width: 7rem; }
  .w-44 { width: 11rem; }
  .w-48 { width: 12rem; max-width: 50vw; }
  @keyframes cp-pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.45; }
  }
  @media (prefers-reduced-motion: reduce) {
    .cp-skel-bar { animation: none; }
  }
</style>
