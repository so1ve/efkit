import { useEffect, useMemo, useRef, useState } from "react";
import {
  BarChart3,
  ChevronDown,
  GitBranch,
  ListOrdered,
  Lock,
  Table2,
} from "lucide-react";
import {
  analyzeSquadSynergy,
  applyCueTrackDrop,
  applyProgressionSourceToSquad,
  applyTierGearChoicesToSquad,
  buildCombatSolveV2Request,
  COMBAT_CATALOG,
  ELEMENT_COLORS,
  getCombatOperator,
  COMBAT_SQUAD_PRESETS,
  computeCombatPanelsSync,
  createOperatorLoadout,
  deleteProgramInstruction,
  duplicateProgramInstruction,
  formatSpBars,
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
  type SlotLoadoutState,
  type TierKey,
} from "../lib/combat";
import type {
  CombatEquipPieceDragPayload,
  CombatStepDragPayload,
  CombatSuitDragPayload,
  CombatWeaponDragPayload,
} from "../lib/dnd";
import type { MutationMeta } from "../lib/history";
import type { OperatorProfileEntry } from "../lib/profile";
import { useCombatWorker } from "../lib/use-combat-worker";
import { CombatAnalyticsPanel } from "./CombatAnalyticsPanel";
import { CombatCueTrack } from "./CombatCueTrack";
import { CombatPlannerToolbar } from "./CombatPlannerToolbar";
import {
  CombatImportModal,
  CombatRotationAuditPanel,
} from "./CombatRotationAuditPanel";
import { CombatSquadCard } from "./CombatSquadCard";
import {
  CombatStatsInspectorModal,
  type StatsInspectorTab,
} from "./CombatStatsInspectorModal";
import { CombatStepInspector } from "./CombatStepInspector";
import { CombatSynergyPanel } from "./CombatSynergyPanel";
import { CombatTheorycraftPanel } from "./CombatTheorycraftPanel";
import { resolveOperatorPortraitUrl } from "../lib/game-data";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  rarityColorVar,
  useIsMobileViewport,
} from "./OperatorControls";
import { useCombatPlayback } from "./useCombatPlayback";

const MOBILE_ROLE_SHORT: Record<string, string> = {
  primary_core: "主C",
  sub_core: "副C",
  pure_support: "辅助",
};

type ReferenceTab = "theorycraft" | "synergy" | "analytics" | "steps";

export function CombatPlannerPage({
  state,
  roster,
  onChangeState,
  onInspectOperator,
}: {
  state: CombatPlannerState;
  roster: Record<string, OperatorProfileEntry>;
  onChangeState: (
    updater: (prev: CombatPlannerState) => CombatPlannerState,
    meta?: MutationMeta
  ) => void;
  onInspectOperator?: (operatorIdOrName: string) => void;
}) {
  const [selectedProgramIndex, setSelectedProgramIndex] = useState<
    number | null
  >(null);
  const [showImportModal, setShowImportModal] = useState(false);
  const [referenceTab, setReferenceTab] = useState<ReferenceTab>("theorycraft");
  const [theorycraftSlot, setTheorycraftSlot] = useState<number>(0);
  const [fineTuneSlot, setFineTuneSlot] = useState<number | null>(null);
  const [mobileActiveSlot, setMobileActiveSlot] = useState<number | null>(null);
  const isMobileSquad = useIsMobileViewport();
  const [statsInspector, setStatsInspector] = useState<{
    slotIndex: number;
    tab: StatsInspectorTab;
  } | null>(null);
  const [solvedEntry, setSolvedEntry] = useState<{
    requestSignature: string;
    squadSignature: string;
    response: CombatSolveV2Response;
  } | null>(null);
  const [isOptimizingCustomGear, setIsOptimizingCustomGear] = useState(false);
  const [customOptimizedGear, setCustomOptimizedGear] = useState<{
    signature: string;
    loadout: import("../lib/combat").SlotGearChoice[];
  } | null>(null);

  const trackContainerRef = useRef<HTMLDivElement>(null);
  const referenceSectionRef = useRef<HTMLDivElement>(null);

  const { isSolving, workerError, dispatchSolve } = useCombatWorker();

  const workingSquad = useMemo(
    () =>
      applyProgressionSourceToSquad(
        state.squad,
        state.progressionSource,
        roster
      ),
    [state.squad, state.progressionSource, roster]
  );

  // Instant (<0.2ms) synchronous main-thread panel & role fallback
  const syncPanelsRes = useMemo(
    () => computeCombatPanelsSync(workingSquad),
    [workingSquad]
  );

  // Off-main-thread joint 3-tier solve request
  const solveRequest = useMemo(
    () => buildCombatSolveV2Request(state, roster),
    [
      state.squad,
      state.progressionSource,
      state.target,
      state.scenario,
      state.timedSeconds,
      state.gearScope,
      state.pinnedMainControl,
      state.derivedPolicies,
      roster,
    ]
  );

  const currentSquadSignature = useMemo(
    () => workingSquad.map((s) => s.operatorId || s.operatorName).join("|"),
    [workingSquad]
  );

  const solveRequestSignature = useMemo(
    () => JSON.stringify(solveRequest),
    [solveRequest]
  );

  useEffect(() => {
    const reqSig = solveRequestSignature;
    const sqSig = currentSquadSignature;
    dispatchSolve(solveRequest, (res) => {
      setSolvedEntry({
        requestSignature: reqSig,
        squadSignature: sqSig,
        response: res,
      });
    });
  }, [
    solveRequestSignature,
    currentSquadSignature,
    dispatchSolve,
    solveRequest,
  ]);

  const isExactSolveMatch =
    solvedEntry !== null &&
    solvedEntry.requestSignature === solveRequestSignature;
  const isSameSquadStale =
    !isExactSolveMatch &&
    solvedEntry !== null &&
    solvedEntry.squadSignature === currentSquadSignature;
  const isRosterChangedPending = !isExactSolveMatch && !isSameSquadStale;

  // Discard stale solveResponse immediately when squad composition changes so old squad's rotation/gear never flashes
  const solveResponse = isRosterChangedPending
    ? null
    : (solvedEntry?.response ?? null);

  const tiers = solveResponse?.tiers ?? [];
  const recommendedSolution = useMemo(() => {
    if (tiers.length === 0) return null;
    return (
      tiers.find((t) => t.tier === state.activeTier) ??
      tiers.find((t) => t.tier === "standard") ??
      tiers[0]
    );
  }, [tiers, state.activeTier]);

  const isCustom = state.customProgram !== null;
  const customGearContextSignature = useMemo(
    () =>
      state.customProgram
        ? JSON.stringify({
            prog: state.customProgram,
            sq: workingSquad,
            target: state.target,
            scenario: state.scenario,
            timedSeconds: state.timedSeconds,
            gearScope: state.gearScope,
            main: state.pinnedMainControl,
          })
        : null,
    [
      state.customProgram,
      workingSquad,
      state.target,
      state.scenario,
      state.timedSeconds,
      state.gearScope,
      state.pinnedMainControl,
    ]
  );

  // Effective squad reflecting active tier's matched gear on unlocked slots
  // (or pinned custom-program gear when user explicitly ran `按此手排轴配装`!)
  const effectiveSquad = useMemo(() => {
    if (
      isCustom &&
      customGearContextSignature &&
      customOptimizedGear &&
      customOptimizedGear.signature === customGearContextSignature
    ) {
      return applyTierGearChoicesToSquad(
        workingSquad,
        customOptimizedGear.loadout
      );
    }
    if (!recommendedSolution) return workingSquad;
    return applyTierGearChoicesToSquad(
      workingSquad,
      recommendedSolution.squadLoadout
    );
  }, [
    isCustom,
    customGearContextSignature,
    customOptimizedGear,
    workingSquad,
    recommendedSolution,
  ]);

  // Instant synchronous main-thread replay + benchmark diff when editing/importing custom program
  const customReplay = useMemo(() => {
    if (!isCustom || !state.customProgram) return null;
    const mainCtrl =
      state.pinnedMainControl ??
      recommendedSolution?.mainControlOperator ??
      effectiveSquad[0]?.operatorName ??
      "";
    return replayCombatV2Sync({
      squad: effectiveSquad,
      target: state.target,
      scenario: state.scenario,
      timedSeconds: state.timedSeconds,
      mainControlOperator: mainCtrl,
      program: state.customProgram,
      benchmarkProgram: recommendedSolution?.program,
    });
  }, [
    isCustom,
    state.customProgram,
    state.pinnedMainControl,
    state.target,
    state.scenario,
    state.timedSeconds,
    effectiveSquad,
    recommendedSolution,
  ]);

  const activeSolution =
    isCustom && customReplay?.report ? customReplay.report : recommendedSolution;

  const synergyReport = useMemo(
    () =>
      activeSolution
        ? analyzeSquadSynergy(effectiveSquad, activeSolution)
        : null,
    [effectiveSquad, activeSolution]
  );

  const resolvedMainControl =
    activeSolution?.mainControlOperator ??
    state.pinnedMainControl ??
    workingSquad[0]?.operatorName ??
    "";

  const squadNames = useMemo(
    () => workingSquad.map((s) => s.operatorName),
    [workingSquad]
  );

  const squadSlot0CdReduceSec = useMemo(() => {
    const srcPanels = activeSolution?.panels ?? syncPanelsRes.panels;
    let best = 0;
    for (const p of srcPanels) {
      if (p?.slot0CdReduceSec && p.slot0CdReduceSec > best) {
        best = p.slot0CdReduceSec;
      }
    }
    return best;
  }, [activeSolution, syncPanelsRes.panels]);

  const hasUnlockedGearDiff = useMemo(() => {
    if (
      !isExactSolveMatch ||
      !recommendedSolution ||
      state.gearScope === "locked_only"
    ) {
      return false;
    }
    return state.squad.some((slot) => {
      if (!slot.operatorName) return false;
      const hasAutoEquip = slot.equipLocked.some((locked) => !locked);
      const hasAutoWeapon =
        state.gearScope === "weapons_and_equips" && !slot.weaponLocked;
      return hasAutoEquip || hasAutoWeapon;
    });
  }, [isExactSolveMatch, recommendedSolution, state.gearScope, state.squad]);

  const overrideSummary = useMemo(
    () => summarizeCombatOverrides(state),
    [state]
  );

  const derivedPoliciesMeta =
    solveResponse?.derivedPolicies ?? syncPanelsRes.derivedPolicies;

  const editableProgram: ProgramInstruction[] = useMemo(
    () =>
      state.customProgram
        ? state.customProgram
        : (recommendedSolution?.program ?? []),
    [state.customProgram, recommendedSolution]
  );

  const playback = useCombatPlayback({
    solution: activeSolution,
    squad: effectiveSquad,
    mainControlOp: resolvedMainControl,
    enemyId: state.target.enemyId,
    enemyLevel: state.target.level,
    selectedProgramIndex,
    onSelectProgramIndex: setSelectedProgramIndex,
    trackContainerRef,
  });

  const commitCustomProgram = (
    nextProgram: ProgramInstruction[] | null,
    label: string
  ) => {
    onChangeState(
      (prev) => ({
        ...prev,
        customProgram:
          nextProgram && nextProgram.length > 0 ? nextProgram : null,
      }),
      { label }
    );
  };

  const handleSelectPreset = (presetId: string) => {
    const preset = COMBAT_SQUAD_PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    setSelectedProgramIndex(null);
    onChangeState(
      (prev) => ({
        ...prev,
        presetId: preset.id,
        pinnedMainControl: preset.pinnedMainControl,
        squad: preset.buildSquad(
          prev.progressionSource === "roster" ? roster : undefined
        ),
        derivedPolicies: {},
        customProgram: null,
      }),
      { label: `切换预设「${preset.name}」` }
    );
  };

  const handleChangeProgressionSource = (source: ProgressionSource) => {
    onChangeState(
      (prev) => ({
        ...prev,
        progressionSource: source,
        squad: applyProgressionSourceToSquad(prev.squad, source, roster),
      }),
      { label: "切换练度来源" }
    );
  };

  const handleChangeGearScope = (gearScope: GearScope) => {
    onChangeState((prev) => ({ ...prev, gearScope }), {
      label: "切换自动配装范围",
    });
  };

  const handleChangeScenario = (scenario: ScenarioMode) => {
    setSelectedProgramIndex(null);
    onChangeState((prev) => ({ ...prev, scenario, customProgram: null }), {
      label: "切换战斗场景",
    });
  };

  const handleChangeTimedSeconds = (timedSeconds: number) => {
    onChangeState(
      (prev) => ({ ...prev, timedSeconds, customProgram: null }),
      { label: "调整限时秒数", coalesceKey: "combat-timed-sec" }
    );
  };

  const handleChangePinnedMainControl = (pinnedMainControl: string | null) => {
    onChangeState(
      (prev) => ({ ...prev, pinnedMainControl, customProgram: null }),
      {
        label: pinnedMainControl
          ? `锁定驻场主控「${pinnedMainControl}」`
          : "切换驻场主控为自动推荐",
      }
    );
  };

  const handleSelectEnemy = (enemyId: string) => {
    const found =
      COMBAT_CATALOG.enemies.find((e) => e.id === enemyId) ??
      COMBAT_CATALOG.enemies[0];
    onChangeState(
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
  };

  const handleChangeSlot = (
    slotIdx: number,
    nextSlot: SlotLoadoutState,
    markCustomProgression = false,
    label?: string
  ) => {
    onChangeState(
      (prev) => {
        const baseSquad =
          markCustomProgression && prev.progressionSource !== "custom"
            ? applyProgressionSourceToSquad(
                prev.squad,
                prev.progressionSource,
                roster
              )
            : prev.squad;
        const nextSquad = [...baseSquad] as CombatPlannerState["squad"];
        nextSquad[slotIdx] = nextSlot;
        return {
          ...prev,
          presetId: "custom",
          progressionSource: markCustomProgression
            ? "custom"
            : prev.progressionSource,
          squad: nextSquad,
        };
      },
      { label: label ?? `调整「${nextSlot.operatorName}」配置` }
    );
  };

  const handleSwapSquadSlots = (fromIdx: number, toIdx: number) => {
    if (fromIdx === toIdx || fromIdx < 0 || toIdx < 0) return;
    onChangeState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const tmp = nextSquad[fromIdx];
        nextSquad[fromIdx] = nextSquad[toIdx];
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
  };

  const handleDropOperatorOnSlot = (slotIdx: number, nextName: string) => {
    const existingIdx = state.squad.findIndex(
      (s) => s.operatorName === nextName
    );
    if (existingIdx >= 0) {
      if (existingIdx !== slotIdx) {
        handleSwapSquadSlots(existingIdx, slotIdx);
      }
      return;
    }
    const created = createOperatorLoadout(
      nextName,
      state.progressionSource === "roster" ? roster[nextName] : undefined
    );
    onChangeState(
      (prev) => {
        const oldOp = prev.squad[slotIdx].operatorName;
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        nextSquad[slotIdx] = applyProgressionSourceToSquad(
          [created, created, created, created],
          prev.progressionSource,
          roster
        )[0];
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
  };

  const handleDropWeaponOnSlot = (
    slotIdx: number,
    payload: CombatWeaponDragPayload
  ) => {
    onChangeState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const target = nextSquad[slotIdx];
        const op = getCombatOperator(target.operatorId || target.operatorName);
        if (!op || op.weaponType !== payload.weaponType) return prev;
        if (
          payload.fromSlotIndex != null &&
          payload.fromSlotIndex !== slotIdx
        ) {
          const src = nextSquad[payload.fromSlotIndex];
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
          weaponRanks: payload.weaponRanks
            ? [...payload.weaponRanks]
            : target.weaponRanks,
          weaponLocked: true,
        };
        return { ...prev, squad: nextSquad };
      },
      { label: `切换武器「${payload.weaponName}」` }
    );
  };

  const handleDropSuitOnSlot = (
    slotIdx: number,
    payload: CombatSuitDragPayload
  ) => {
    onChangeState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const target = nextSquad[slotIdx];
        const hasConcretePieces = Boolean(payload.equipIds);
        const nextEquips = payload.equipIds
          ? ([...payload.equipIds] as [string, string, string, string])
          : pickRecommendedEquipSetForSuit(target, payload.suitId);
        if (
          payload.fromSlotIndex != null &&
          payload.fromSlotIndex !== slotIdx
        ) {
          const src = nextSquad[payload.fromSlotIndex];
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
              lockedSuitId:
                payload.suitId !== "__custom__" ? payload.suitId : null,
            };
        return { ...prev, squad: nextSquad };
      },
      { label: `套用装备「${payload.suitName}」` }
    );
  };

  const handleDropEquipPieceOnSlot = (
    slotIdx: number,
    payload: CombatEquipPieceDragPayload,
    explicitEquipSlot?: 0 | 1 | 2 | 3
  ) => {
    onChangeState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const target = nextSquad[slotIdx];
        const destIdx: 0 | 1 | 2 | 3 =
          explicitEquipSlot ??
          (payload.part === 0 ? 0 : payload.part === 1 ? 1 : 2);
        const nextEquips: [string, string, string, string] = [
          ...(effectiveSquad[slotIdx]?.equipIds ?? target.equipIds),
        ];
        const nextLocks: [boolean, boolean, boolean, boolean] = [
          ...target.equipLocked,
        ];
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
  };

  const handleOptimizeGearForCustomProgram = () => {
    if (!state.customProgram || !customGearContextSignature) return;
    const ctxSig = customGearContextSignature;
    const req = buildCombatSolveV2Request(state, roster, {
      pinCurrentProgram: true,
    });
    const reqSig = JSON.stringify(buildCombatSolveV2Request(state, roster));
    const sqSig = currentSquadSignature;
    setIsOptimizingCustomGear(true);
    dispatchSolve(
      req,
      (res) => {
        setIsOptimizingCustomGear(false);
        setSolvedEntry({
          requestSignature: reqSig,
          squadSignature: sqSig,
          response: res,
        });
        if (res.pinnedSolution) {
          const pinnedLoadout = res.pinnedSolution.squadLoadout;
          setCustomOptimizedGear({
            signature: ctxSig,
            loadout: pinnedLoadout,
          });
          onChangeState(
            (prev) => ({
              ...prev,
              squad: applyTierGearChoicesToSquad(prev.squad, pinnedLoadout),
            }),
            { label: "按当前轴自动配装" }
          );
        }
      },
      () => {
        setIsOptimizingCustomGear(false);
      }
    );
  };

  const handleApplyMatchedGearToCards = () => {
    if (!recommendedSolution || state.gearScope === "locked_only") return;
    onChangeState(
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
                  prev.gearScope === "weapons_and_equips"
                    ? true
                    : slot.weaponLocked,
                equipLocked: [true, true, true, true] as [
                  boolean,
                  boolean,
                  boolean,
                  boolean,
                ],
              }
            : slot
        ) as CombatPlannerState["squad"];
        return {
          ...prev,
          squad: lockedSquad,
        };
      },
      { label: `锁定「${recommendedSolution.tierLabel}」自动配装` }
    );
  };

  const handleResetOverridesToAuto = () => {
    setSelectedProgramIndex(null);
    onChangeState(
      (prev) => resetCombatOverridesToAuto(prev, effectiveSquad),
      { label: "恢复全部自动推荐" }
    );
  };

  const selectedCue = useMemo(
    () =>
      selectedProgramIndex != null && activeSolution
        ? (activeSolution.cues.find(
            (c) => c.programIndex === selectedProgramIndex
          ) ?? null)
        : null,
    [selectedProgramIndex, activeSolution]
  );

  const selectedInstruction =
    selectedProgramIndex != null
      ? editableProgram[selectedProgramIndex]
      : undefined;

  const isAutoSolvePending =
    (!isExactSolveMatch && !isCustom && workerError === null) ||
    isOptimizingCustomGear;
  const toolbarSolution =
    isAutoSolvePending && !isCustom ? null : activeSolution;

  return (
    <div className="flex w-full flex-col gap-3">
      {/* 1. Top Toolbar: Presets + Progression Source & Gear Scope + Scenario & Dual-Clock Telemetry */}
      <CombatPlannerToolbar
        state={state}
        roster={roster}
        activeSolution={toolbarSolution}
        resolvedMainControl={resolvedMainControl}
        overrideSummary={overrideSummary}
        isSolving={isSolving}
        workerError={workerError}
        onSelectPreset={handleSelectPreset}
        onChangeProgressionSource={handleChangeProgressionSource}
        onChangeGearScope={handleChangeGearScope}
        onChangeScenario={handleChangeScenario}
        onChangeTimedSeconds={handleChangeTimedSeconds}
        onChangePinnedMainControl={handleChangePinnedMainControl}
        onSelectEnemy={handleSelectEnemy}
        onResetOverridesToAuto={handleResetOverridesToAuto}
      />

      {/* 2. Four Squad Cards (Compact 4-Column Lineup + Expandable Active Card on Mobile; 2x2 / 4-Col Grid on Tablet & Desktop) */}
      <section data-tour="combat-squad" className="space-y-2">
        {isMobileSquad ? (
          <>
            <div className="grid grid-cols-4 gap-1.5">
              {state.squad.map((slot, idx) => {
                const wSlot = workingSquad[idx] ?? slot;
                const effSlot = effectiveSquad[idx] ?? wSlot;
                const op = getCombatOperator(
                  wSlot.operatorId || wSlot.operatorName
                );
                const panel =
                  (slot.operatorName
                    ? activeSolution?.panels.find(
                        (p) => p.operatorName === slot.operatorName
                      )
                    : null) ??
                  syncPanelsRes.panels[idx] ??
                  null;
                const roleRep =
                  activeSolution?.resolvedRoles.find((r) => r.slot === idx) ??
                  syncPanelsRes.resolvedRoles.find((r) => r.slot === idx);
                const chargeRep = activeSolution?.chargeBySlot.find(
                  (c) => c.slot === idx
                );
                const isMain = slot.operatorName === resolvedMainControl;
                const isSelected = mobileActiveSlot === idx;
                const portrait = resolveOperatorPortraitUrl(wSlot.operatorName);
                const wpn = COMBAT_CATALOG.weapons[effSlot.weaponId];
                const suitIcon = panel?.activeSuitId
                  ? resolveSuitIcon(panel.activeSuitId)
                  : resolveEquipIcon(effSlot.equipIds[0], 0);
                const hasManualLock =
                  wSlot.weaponLocked ||
                  Boolean(wSlot.lockedSuitId) ||
                  wSlot.equipLocked.some(Boolean) ||
                  wSlot.roleIntent !== "auto";
                const roleText =
                  panel?.activeStance ||
                  roleRep?.badge ||
                  MOBILE_ROLE_SHORT[roleRep?.resolved ?? "sub_core"] ||
                  "副C";
                const chargeDotCls =
                  chargeRep?.status === "deficit"
                    ? "bg-[var(--danger)]"
                    : chargeRep?.status === "tight"
                      ? "bg-[var(--warn)]"
                      : "bg-[var(--ok)]";

                return (
                  <button
                    key={`m-squad-tile-${idx}`}
                    type="button"
                    aria-expanded={isSelected}
                    onClick={() =>
                      setMobileActiveSlot((prev) => (prev === idx ? null : idx))
                    }
                    className={`relative flex min-w-0 flex-col items-center rounded-md border px-1.5 py-1.5 text-center transition-colors ${
                      isSelected
                        ? "border-[var(--ink)] bg-[var(--accent-bg)]/55 ring-1 ring-[var(--ink)]/20"
                        : isMain
                          ? "border-[var(--accent)] bg-[var(--surface)]"
                          : "border-[var(--border)] bg-[var(--surface)]"
                    }`}
                  >
                    <div className="mb-1 flex w-full items-center justify-between gap-0.5 text-[9.5px] leading-none">
                      <span
                        className={`rounded-xs px-1 py-0.5 font-display-num font-bold ${
                          idx === 0
                            ? "bg-[var(--ink)] text-[var(--surface)]"
                            : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]"
                        }`}
                      >
                        0{idx + 1}
                      </span>
                      <span className="inline-flex items-center gap-0.5">
                        {hasManualLock && (
                          <Lock className="h-2.5 w-2.5 text-[var(--warn)]" />
                        )}
                        {chargeRep && chargeRep.status !== "no_target" && (
                          <span
                            aria-hidden="true"
                            className={`h-1.5 w-1.5 rounded-full ${chargeDotCls}`}
                          />
                        )}
                      </span>
                    </div>

                    <div className="relative h-11 w-11 shrink-0 overflow-hidden rounded border border-[var(--border)] bg-[var(--surface-subtle)]">
                      {portrait ? (
                        <img
                          src={portrait}
                          alt={wSlot.operatorName}
                          className="h-full w-full object-cover object-top"
                          decoding="async"
                        />
                      ) : null}
                      {op && (
                        <span
                          aria-hidden="true"
                          style={{
                            backgroundColor: ELEMENT_COLORS[op.element],
                          }}
                          className="absolute top-0.5 right-0.5 h-1.5 w-1.5 rounded-full ring-1 ring-[var(--surface)]"
                        />
                      )}
                      {isMain && (
                        <span className="absolute top-0 left-0 rounded-br-xs bg-[var(--accent-bright)] px-1 text-[8.5px] leading-[12px] font-extrabold text-[var(--accent-ink)]">
                          主控
                        </span>
                      )}
                      {suitIcon && (
                        <span className="absolute bottom-0.5 left-0 inline-flex h-4 w-4 items-center justify-center overflow-hidden rounded-tr-xs border-t border-r border-[var(--border)] bg-[var(--surface)]/95">
                          <img
                            src={suitIcon}
                            alt=""
                            className="h-full w-full object-contain p-[0.5px]"
                            decoding="async"
                          />
                        </span>
                      )}
                      {wpn?.icon && (
                        <span className="absolute right-0 bottom-0.5 inline-flex h-4 w-4 items-center justify-center overflow-hidden rounded-tl-xs border-t border-l border-[var(--border)] bg-[var(--surface)]/95">
                          <img
                            src={wpn.icon}
                            alt=""
                            className="h-full w-full object-contain p-[0.5px]"
                            decoding="async"
                          />
                        </span>
                      )}
                      {op && (
                        <span
                          aria-hidden="true"
                          style={{
                            backgroundColor: rarityColorVar(op.rarity),
                          }}
                          className="absolute inset-x-0 bottom-0 h-[2px]"
                        />
                      )}
                    </div>

                    <div className="mt-1 flex w-full items-center justify-center gap-0.5">
                      <span className="truncate text-[11px] leading-tight font-bold text-[var(--ink)]">
                        {wSlot.operatorName}
                      </span>
                      <ChevronDown
                        className={`h-2.5 w-2.5 shrink-0 text-[var(--ink-muted)] transition-transform ${
                          isSelected ? "rotate-180 text-[var(--ink)]" : ""
                        }`}
                      />
                    </div>

                    <div className="mt-0.5 flex w-full items-center justify-center gap-1 truncate text-[9.5px] leading-none tabular-nums text-[var(--ink-muted)]">
                      <span className="truncate">{roleText}</span>
                      {panel && (
                        <span
                          className={
                            chargeRep?.status === "deficit"
                              ? "font-bold text-[var(--danger)]"
                              : ""
                          }
                        >
                          {Math.round(panel.ultChargeEff * 100)}%
                        </span>
                      )}
                    </div>
                  </button>
                );
              })}
            </div>

            {mobileActiveSlot !== null && state.squad[mobileActiveSlot] && (() => {
              const idx = mobileActiveSlot;
              const slot = state.squad[idx]!;
              const wSlot = workingSquad[idx] ?? slot;
              const effSlot = effectiveSquad[idx] ?? wSlot;
              const allEquipsLocked = wSlot.equipLocked.every(Boolean);
              const slotWeaponPending =
                isAutoSolvePending &&
                state.gearScope === "weapons_and_equips" &&
                !wSlot.weaponLocked;
              const slotEquipPending =
                isAutoSolvePending &&
                state.gearScope !== "locked_only" &&
                !allEquipsLocked;
              const slotPanelPending = slotWeaponPending || slotEquipPending;
              const slotChargePending =
                !isExactSolveMatch && !isCustom && workerError === null;
              const panel =
                (slot.operatorName
                  ? activeSolution?.panels.find(
                      (p) => p.operatorName === slot.operatorName
                    )
                  : null) ??
                syncPanelsRes.panels[idx] ??
                null;
              const roleRep =
                activeSolution?.resolvedRoles.find((r) => r.slot === idx) ??
                syncPanelsRes.resolvedRoles.find((r) => r.slot === idx);
              const chargeRep = activeSolution?.chargeBySlot.find(
                (c) => c.slot === idx
              );
              const masteryRep = activeSolution?.masteryBySlot?.find(
                (m) => m.slot === idx
              );
              const isMain = slot.operatorName === resolvedMainControl;
              const isMainPinned =
                state.pinnedMainControl === slot.operatorName;

              return (
                <CombatSquadCard
                  key={`squad-card-mobile-${idx}`}
                  slotIndex={idx}
                  loadout={wSlot}
                  gearScope={state.gearScope}
                  progressionSource={state.progressionSource}
                  effectiveWeaponId={effSlot.weaponId}
                  effectiveEquipIds={effSlot.equipIds}
                  panel={panel}
                  roleReport={roleRep}
                  chargeReport={chargeRep}
                  masteryReport={masteryRep}
                  slot0CdReduceSec={squadSlot0CdReduceSec}
                  squadNames={squadNames}
                  rosterEntry={roster[slot.operatorName]}
                  isMainControl={isMain}
                  isMainPinned={isMainPinned}
                  isFineTuning={fineTuneSlot === idx}
                  isWeaponPending={slotWeaponPending}
                  isEquipPending={slotEquipPending}
                  isPanelPending={slotPanelPending}
                  isChargePending={slotChargePending}
                  onChangeSlot={(next, markCustom) =>
                    handleChangeSlot(idx, next, markCustom)
                  }
                  onTogglePinMainControl={() =>
                    handleChangePinnedMainControl(
                      isMainPinned ? null : slot.operatorName
                    )
                  }
                  onMoveSlot={(delta) => {
                    const target = idx + delta;
                    if (target >= 0 && target < 4) {
                      handleSwapSquadSlots(idx, target);
                      setMobileActiveSlot(target);
                    }
                  }}
                  onSwapSquadSlot={(fromIdx) => handleSwapSquadSlots(fromIdx, idx)}
                  onDropOperator={(nm) => handleDropOperatorOnSlot(idx, nm)}
                  onDropWeapon={(p) => handleDropWeaponOnSlot(idx, p)}
                  onDropSuit={(p) => handleDropSuitOnSlot(idx, p)}
                  onDropEquipPiece={(p, explicitSlot) =>
                    handleDropEquipPieceOnSlot(idx, p, explicitSlot)
                  }
                  onToggleFineTune={() =>
                    setFineTuneSlot((prev) => (prev === idx ? null : idx))
                  }
                  onCloseFineTune={() =>
                    setFineTuneSlot((prev) => (prev === idx ? null : prev))
                  }
                  onInspectTheorycraft={() => {
                    setTheorycraftSlot(idx);
                    setReferenceTab("theorycraft");
                    referenceSectionRef.current?.scrollIntoView({
                      behavior: "smooth",
                      block: "nearest",
                    });
                  }}
                  onOpenStatsInspector={(tab = "attributes") => {
                    setFineTuneSlot(null);
                    setStatsInspector({ slotIndex: idx, tab });
                  }}
                  onInspectOperator={onInspectOperator}
                  onCollapseMobile={() => setMobileActiveSlot(null)}
                />
              );
            })()}
          </>
        ) : (
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 xl:grid-cols-4">
            {state.squad.map((slot, idx) => {
              const wSlot = workingSquad[idx] ?? slot;
              const effSlot = effectiveSquad[idx] ?? wSlot;
              const allEquipsLocked = wSlot.equipLocked.every(Boolean);
              const slotWeaponPending =
                isAutoSolvePending &&
                state.gearScope === "weapons_and_equips" &&
                !wSlot.weaponLocked;
              const slotEquipPending =
                isAutoSolvePending &&
                state.gearScope !== "locked_only" &&
                !allEquipsLocked;
              const slotPanelPending = slotWeaponPending || slotEquipPending;
              const slotChargePending =
                !isExactSolveMatch && !isCustom && workerError === null;
              const panel =
                (slot.operatorName
                  ? activeSolution?.panels.find(
                      (p) => p.operatorName === slot.operatorName
                    )
                  : null) ??
                syncPanelsRes.panels[idx] ??
                null;
              const roleRep =
                activeSolution?.resolvedRoles.find((r) => r.slot === idx) ??
                syncPanelsRes.resolvedRoles.find((r) => r.slot === idx);
              const chargeRep = activeSolution?.chargeBySlot.find(
                (c) => c.slot === idx
              );
              const masteryRep = activeSolution?.masteryBySlot?.find(
                (m) => m.slot === idx
              );
              const isMain = slot.operatorName === resolvedMainControl;
              const isMainPinned =
                state.pinnedMainControl === slot.operatorName;

              return (
                <CombatSquadCard
                  key={`squad-card-${idx}`}
                  slotIndex={idx}
                  loadout={wSlot}
                  gearScope={state.gearScope}
                  progressionSource={state.progressionSource}
                  effectiveWeaponId={effSlot.weaponId}
                  effectiveEquipIds={effSlot.equipIds}
                  panel={panel}
                  roleReport={roleRep}
                  chargeReport={chargeRep}
                  masteryReport={masteryRep}
                  slot0CdReduceSec={squadSlot0CdReduceSec}
                  squadNames={squadNames}
                  rosterEntry={roster[slot.operatorName]}
                  isMainControl={isMain}
                  isMainPinned={isMainPinned}
                  isFineTuning={fineTuneSlot === idx}
                  isWeaponPending={slotWeaponPending}
                  isEquipPending={slotEquipPending}
                  isPanelPending={slotPanelPending}
                  isChargePending={slotChargePending}
                  onChangeSlot={(next, markCustom) =>
                    handleChangeSlot(idx, next, markCustom)
                  }
                  onTogglePinMainControl={() =>
                    handleChangePinnedMainControl(
                      isMainPinned ? null : slot.operatorName
                    )
                  }
                  onMoveSlot={(delta) => {
                    const target = idx + delta;
                    if (target >= 0 && target < 4) {
                      handleSwapSquadSlots(idx, target);
                    }
                  }}
                  onSwapSquadSlot={(fromIdx) => handleSwapSquadSlots(fromIdx, idx)}
                  onDropOperator={(nm) => handleDropOperatorOnSlot(idx, nm)}
                  onDropWeapon={(p) => handleDropWeaponOnSlot(idx, p)}
                  onDropSuit={(p) => handleDropSuitOnSlot(idx, p)}
                  onDropEquipPiece={(p, explicitSlot) =>
                    handleDropEquipPieceOnSlot(idx, p, explicitSlot)
                  }
                  onToggleFineTune={() =>
                    setFineTuneSlot((prev) => (prev === idx ? null : idx))
                  }
                  onCloseFineTune={() =>
                    setFineTuneSlot((prev) => (prev === idx ? null : prev))
                  }
                  onInspectTheorycraft={() => {
                    setTheorycraftSlot(idx);
                    setReferenceTab("theorycraft");
                    referenceSectionRef.current?.scrollIntoView({
                      behavior: "smooth",
                      block: "nearest",
                    });
                  }}
                  onOpenStatsInspector={(tab = "attributes") => {
                    setFineTuneSlot(null);
                    setStatsInspector({ slotIndex: idx, tab });
                  }}
                  onInspectOperator={onInspectOperator}
                />
              );
            })}
          </div>
        )}
      </section>

      <CombatStatsInspectorModal
        open={statsInspector !== null}
        initialTab={statsInspector?.tab ?? "attributes"}
        activeSlotIndex={statsInspector?.slotIndex ?? 0}
        slots={state.squad.map((slot, idx) => {
          const wSlot = workingSquad[idx] ?? slot;
          const effSlot = effectiveSquad[idx] ?? wSlot;
          const panel =
            (slot.operatorName
              ? activeSolution?.panels.find(
                  (p) => p.operatorName === slot.operatorName
                )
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
        })}
        gearScope={state.gearScope}
        onSelectSlot={(slotIdx) =>
          setStatsInspector((prev) =>
            prev ? { ...prev, slotIndex: slotIdx } : { slotIndex: slotIdx, tab: "attributes" }
          )
        }
        onInspectOperator={onInspectOperator}
        onClose={() => setStatsInspector(null)}
      />

      {/* Optional Rotation Text Blueprint Import/Export Modal */}
      <CombatImportModal
        open={showImportModal}
        squad={effectiveSquad}
        mainControlOp={resolvedMainControl}
        scenario={state.scenario}
        currentProgram={editableProgram}
        onClose={() => setShowImportModal(false)}
        onImportProgram={({
          program,
          syncSquadOperators,
          mentionedOperators,
          detectedMainControl,
          detectedScenario,
        }) => {
          setSelectedProgramIndex(null);
          onChangeState(
            (prev) => {
              let nextSquad = prev.squad;
              if (syncSquadOperators && mentionedOperators.length > 0) {
                const kept = prev.squad.filter((s) =>
                  mentionedOperators.includes(s.operatorName)
                );
                const added = mentionedOperators
                  .filter(
                    (nm) => !kept.some((s) => s.operatorName === nm)
                  )
                  .map((nm) =>
                    createOperatorLoadout(
                      nm,
                      prev.progressionSource === "roster"
                        ? roster[nm]
                        : undefined
                    )
                  );
                const merged = [...kept, ...added, ...prev.squad].reduce<
                  SlotLoadoutState[]
                >((acc, item) => {
                  if (
                    acc.length < 4 &&
                    !acc.some((x) => x.operatorName === item.operatorName)
                  ) {
                    acc.push(item);
                  }
                  return acc;
                }, []);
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

      {/* 3. Primary Stage: Hero DPS + 3-Tier Switcher + Player Cue Track + Live Stage Player + Multi-Lane Timeline */}
      <CombatCueTrack
        tiers={tiers}
        activeTier={state.activeTier}
        activeSolution={activeSolution}
        heroSolution={toolbarSolution}
        synergyScore={
          synergyReport
            ? {
                score: synergyReport.compatibilityScore,
                verdictLabel: synergyReport.verdictLabel,
                tone: synergyReport.verdictTone,
              }
            : null
        }
        isSolving={isSolving || isOptimizingCustomGear}
        isPendingSolve={!isExactSolveMatch && !isCustom && workerError === null}
        isStale={isSameSquadStale && !isCustom && workerError === null}
        isCustom={isCustom}
        hasUnlockedGearDiff={hasUnlockedGearDiff}
        squad={effectiveSquad}
        squadNames={squadNames}
        paletteBySlot={syncPanelsRes.paletteBySlot}
        enemyId={state.target.enemyId}
        enemyLevel={state.target.level}
        derivedPoliciesMeta={derivedPoliciesMeta}
        derivedPolicyValues={state.derivedPolicies}
        selectedProgramIndex={selectedProgramIndex}
        playback={playback}
        trackContainerRef={trackContainerRef}
        onSelectTier={(tier: TierKey) => {
          setSelectedProgramIndex(null);
          onChangeState(
            (prev) => ({
              ...prev,
              activeTier: tier,
              customProgram: null,
            }),
            { label: `切换排轴方案至「${tier}」` }
          );
        }}
        onSelectProgramIndex={setSelectedProgramIndex}
        onApplyMatchedGearToCards={handleApplyMatchedGearToCards}
        onOptimizeGearForCustomProgram={handleOptimizeGearForCustomProgram}
        onResetToRecommended={() => {
          setSelectedProgramIndex(null);
          commitCustomProgram(null, "恢复推荐排轴");
        }}
        onOpenImportModal={() => setShowImportModal(true)}
        onInspectSynergy={() => {
          setReferenceTab("synergy");
          referenceSectionRef.current?.scrollIntoView({
            behavior: "smooth",
            block: "nearest",
          });
        }}
        onChangeDerivedPolicy={(key: string, mode: DerivedMovePolicyMode) => {
          onChangeState(
            (prev) => ({
              ...prev,
              derivedPolicies: {
                ...prev.derivedPolicies,
                [key]: mode,
              },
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
            scenario: state.scenario,
          });
          setSelectedProgramIndex(res.nextSelectedIndex);
          commitCustomProgram(res.program, res.label);
        }}
        onInsertHold={(holdKind: HoldKind, holdMs?: number) => {
          const res = insertProgramInstruction(editableProgram, effectiveSquad, {
            operatorName: resolvedMainControl,
            action: "hold",
            holdKind,
            holdMs,
            afterProgramIndex: selectedProgramIndex,
            scenario: state.scenario,
          });
          setSelectedProgramIndex(res.nextSelectedIndex);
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
            setSelectedProgramIndex(res.nextSelectedIndex);
            commitCustomProgram(res.program, res.label);
          }
        }}
      />

      {/* 4. Selected Cue Inspector & Multiplier Breakdown */}
      {selectedCue && activeSolution && (
        <CombatStepInspector
          cue={selectedCue}
          instruction={selectedInstruction}
          totalCues={activeSolution.cues.length}
          squad={effectiveSquad}
          activeStance={
            activeSolution.panels.find(
              (p) => p.operatorName === selectedCue.operatorName
            )?.activeStance
          }
          dockedMobile={!playback.isPlayerOpen}
          onSelectPrev={() =>
            setSelectedProgramIndex((prev) =>
              prev != null && prev > 0 ? prev - 1 : prev
            )
          }
          onSelectNext={() =>
            setSelectedProgramIndex((prev) =>
              prev != null && prev + 1 < activeSolution.cues.length
                ? prev + 1
                : prev
            )
          }
          onPlayFromCue={() => {
            playback.setIsPlayerOpen(true);
            playback.handleSeekTime(selectedCue.pressElapsedMs / 1000);
            playback.setIsPlaying(true);
          }}
          onMoveStep={(delta) => {
            const res = moveProgramInstruction(
              editableProgram,
              selectedCue.programIndex,
              delta
            );
            if (res) {
              setSelectedProgramIndex(res.nextSelectedIndex);
              commitCustomProgram(res.program, "调整步骤顺序");
            }
          }}
          onDuplicateStep={() => {
            const res = duplicateProgramInstruction(
              editableProgram,
              selectedCue.programIndex
            );
            if (res) {
              setSelectedProgramIndex(res.nextSelectedIndex);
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
              setSelectedProgramIndex(res.nextSelectedIndex);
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
            if (next) {
              commitCustomProgram(next, "修改施放时机");
            }
          }}
          onInspectOperator={onInspectOperator}
          onClose={() => setSelectedProgramIndex(null)}
        />
      )}

      {/* 5. Rotation Audit & Custom-vs-Recommended Comparison */}
      {activeSolution ? (
        <div
          className={`transition-opacity ${
            isSameSquadStale && !isCustom ? "opacity-55" : ""
          }`}
        >
          <CombatRotationAuditPanel
            activeSolution={activeSolution}
            benchmarkSolution={recommendedSolution}
            comparison={customReplay?.comparison}
            isCustom={isCustom}
            onSelectProgramIndex={(idx) => setSelectedProgramIndex(idx)}
            onOptimizeGearForCustom={handleOptimizeGearForCustomProgram}
            onResetToRecommended={() => {
              setSelectedProgramIndex(null);
              commitCustomProgram(null, "恢复推荐排轴");
            }}
          />
        </div>
      ) : null}

      {/* 6. Bottom Reference Tabs: Recessed Underline Tabs for Deep Theorycraft / Analytics / Cue Ledger */}
      {activeSolution ? (
        <div
          ref={referenceSectionRef}
          className={`mt-1 space-y-3 transition-opacity ${
            isSameSquadStale && !isCustom ? "opacity-55" : ""
          }`}
        >
          <div
            role="tablist"
            aria-label="深度数据分析视图"
            className="grid grid-cols-4 border-b border-[var(--border)] sm:flex sm:items-center sm:gap-1"
          >
            {(
              [
                ["theorycraft", "充能阈值与配装拉表", "充能拉表", Table2],
                ["synergy", "配队契合与连携", "配队连携", GitBranch],
                ["analytics", "抗性曲线与输出占比", "抗性占比", BarChart3],
                ["steps", "伤害明细表", "伤害明细", ListOrdered],
              ] as const
            ).map(([tabId, desktopTitle, mobileTitle, Icon]) => {
              const active = referenceTab === tabId;
              return (
                <button
                  key={tabId}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => setReferenceTab(tabId)}
                  className={`relative -mb-px inline-flex h-9 items-center justify-center gap-1.5 border-b-2 px-2 text-xs transition-colors sm:px-3.5 ${
                    active
                      ? "border-[var(--ink)] font-bold text-[var(--ink)]"
                      : "border-transparent font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  <Icon className="h-3.5 w-3.5 shrink-0" />
                  <span className="hidden sm:inline">{desktopTitle}</span>
                  <span className="truncate sm:hidden">{mobileTitle}</span>
                </button>
              );
            })}
          </div>

          {referenceTab === "theorycraft" && (
            <CombatTheorycraftPanel
              state={state}
              effectiveSquad={effectiveSquad}
              solution={activeSolution}
              focusSlotIndex={theorycraftSlot}
              onSelectFocusSlot={setTheorycraftSlot}
              onSwapSquadSlots={handleSwapSquadSlots}
              onDropWeaponOnSlot={handleDropWeaponOnSlot}
              onDropSuitOnSlot={handleDropSuitOnSlot}
              onChangeSlot={(slotIdx, nextSlot, lbl) =>
                handleChangeSlot(slotIdx, nextSlot, true, lbl)
              }
            />
          )}

          {referenceTab === "synergy" && synergyReport && (
            <CombatSynergyPanel synergy={synergyReport} onInspectOperator={onInspectOperator} />
          )}

          {referenceTab === "analytics" && (
            <CombatAnalyticsPanel
              state={state}
              solution={activeSolution}
              onChangeTarget={(nextTarget) =>
                onChangeState(
                  (prev) => ({ ...prev, target: nextTarget }),
                  { label: "修改靶场抗性配置" }
                )
              }
            />
          )}

          {referenceTab === "steps" && (
            <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-2.5 sm:p-3">
              {/* Mobile Zero-Horizontal-Scroll Step Damage Cards (< md) */}
              <div className="divide-y divide-[var(--border-subtle)] text-xs tabular-nums md:hidden">
                {activeSolution.cues.map((c) => {
                  const isSel = selectedProgramIndex === c.programIndex;
                  return (
                    <button
                      key={`m-row-cue-${c.programIndex}`}
                      type="button"
                      onClick={() => setSelectedProgramIndex(c.programIndex)}
                      className={`flex w-full flex-col gap-1 px-1.5 py-2 text-left transition-colors ${
                        isSel
                          ? "bg-[var(--accent-bg)]/45"
                          : "active:bg-[var(--surface-subtle)]"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <span className="w-6 shrink-0 font-display-num font-bold text-[var(--ink-secondary)]">
                            {c.pressNumber != null ? `#${c.pressNumber}` : "等"}
                          </span>
                          <span className="shrink-0 font-display-num text-[11px] font-semibold text-[var(--ink-muted)]">
                            {(c.pressElapsedMs / 1000).toFixed(2)}s
                          </span>
                          <OperatorAvatar name={c.operatorName} size="xs" />
                          <span className="truncate font-bold text-[var(--ink)]">
                            {c.operatorName} {c.actionLabel}
                          </span>
                        </div>
                        <div className="shrink-0 text-right">
                          <span className="font-bold text-[var(--ink)]">
                            {c.totalDamage > 0 ? formatWan(c.totalDamage) : "—"}
                          </span>
                          <span className="ml-1 font-display-num text-[10.5px] text-[var(--ink-muted)]">
                            累{formatWan(c.cumulativeDamage)}
                          </span>
                        </div>
                      </div>

                      <div className="flex items-center justify-between gap-2 pl-6 text-[10.5px] text-[var(--ink-muted)]">
                        <span className="min-w-0 truncate">
                          {c.blockedReason ? (
                            <strong className="text-[var(--danger)]">
                              {c.blockedReason}
                            </strong>
                          ) : c.coverageWarning ? (
                            <strong className="text-[var(--warn)]">
                              {c.coverageWarning}
                            </strong>
                          ) : (
                            [c.cueBadge, c.isOffField ? "脱手" : ""]
                              .filter(Boolean)
                              .join(" / ") || "—"
                          )}
                          {(c.blockedReason || c.coverageWarning) && c.isOffField
                            ? " / 脱手"
                            : ""}
                        </span>
                        <span className="shrink-0">
                          技力 {formatSpBars(c.spBefore)} →{" "}
                          {formatSpBars(c.spAfter)}
                        </span>
                      </div>
                    </button>
                  );
                })}
              </div>

              {/* Desktop Multi-Column Step Damage Ledger (md and up) */}
              <div className="hidden overflow-x-auto md:block">
                <table className="w-full min-w-[760px] border-collapse text-xs tabular-nums">
                <thead>
                  <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
                    <th className="px-2 py-2">#</th>
                    <th className="px-2 py-2">阶段</th>
                    <th className="px-2 py-2">操作时间</th>
                    <th className="px-2 py-2">停表时间</th>
                    <th className="px-2.5 py-2">干员与动作</th>
                    <th className="px-2 py-2">本步作用</th>
                    <th className="px-2 py-2 text-right">技力变化</th>
                    <th className="px-2 py-2 text-right">本步伤害</th>
                    <th className="px-2.5 py-2 text-right">累计总伤</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border-subtle)]">
                  {activeSolution.cues.map((c) => {
                    const isSel = selectedProgramIndex === c.programIndex;
                    return (
                      <tr
                        key={`row-cue-${c.programIndex}`}
                        onClick={() => setSelectedProgramIndex(c.programIndex)}
                        className={`cursor-pointer transition-colors ${
                          isSel
                            ? "bg-[var(--accent-bg)]/45"
                            : "hover:bg-[var(--surface-subtle)]/60"
                        }`}
                      >
                        <td className="px-2 py-1.5 font-display-num font-bold text-[var(--ink-secondary)]">
                          {c.pressNumber != null ? `#${c.pressNumber}` : "等"}
                        </td>
                        <td className="px-2 py-1.5 text-[var(--ink-muted)]">
                          {SECTION_KIND_LABELS[c.section]}
                        </td>
                        <td className="px-2 py-1.5 font-display-num font-semibold text-[var(--ink)]">
                          {(c.pressElapsedMs / 1000).toFixed(2)}s
                        </td>
                        <td className="px-2 py-1.5 font-display-num text-[var(--ink-secondary)]">
                          {(c.pressCombatMs / 1000).toFixed(2)}s
                        </td>
                        <td className="px-2.5 py-1.5">
                          <div className="flex items-center gap-1.5">
                            <OperatorAvatar name={c.operatorName} size="xs" />
                            <span className="font-bold text-[var(--ink)]">
                              {c.operatorName} {c.actionLabel}
                            </span>
                            {c.isOffField && (
                              <span className="rounded bg-[var(--surface-subtle)] px-1 text-[10px] text-[var(--ink-muted)]">
                                脱手
                              </span>
                            )}
                          </div>
                        </td>
                        <td className="px-2 py-1.5 text-[var(--ink-secondary)]">
                          {c.blockedReason ? (
                            <span className="font-bold text-[var(--danger)]">
                              {c.blockedReason}
                            </span>
                          ) : c.coverageWarning ? (
                            <span className="font-bold text-[var(--warn)]">
                              {c.coverageWarning}
                            </span>
                          ) : (
                            c.cueBadge || "—"
                          )}
                        </td>
                        <td className="px-2 py-1.5 text-right text-[var(--ink-secondary)]">
                          {formatSpBars(c.spBefore)} → {formatSpBars(c.spAfter)}
                        </td>
                        <td className="px-2 py-1.5 text-right font-semibold text-[var(--ink)]">
                          {c.totalDamage > 0 ? formatWan(c.totalDamage) : "—"}
                        </td>
                        <td className="px-2.5 py-1.5 text-right font-display-num font-bold text-[var(--ink)]">
                          {formatWan(c.cumulativeDamage)}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              </div>
            </section>
          )}
        </div>
      ) : (
        !isCustom &&
        workerError === null && (
          <section
            aria-hidden="true"
            className="space-y-3 rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5"
          >
            <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
              <span className="h-4 w-44 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
              <span className="h-6 w-28 rounded bg-[var(--border)]/60 animate-pulse motion-reduce:animate-none" />
            </div>
            <div className="space-y-2">
              {[0, 1, 2, 3].map((row) => (
                <div
                  key={`skel-sheet-${row}`}
                  className="flex h-8 items-center justify-between gap-3 rounded bg-[var(--surface-subtle)]/65 px-2.5"
                >
                  <span className="h-3.5 w-24 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
                  <span className="h-3 w-48 max-w-[50vw] rounded bg-[var(--border)]/60 animate-pulse motion-reduce:animate-none" />
                  <span className="h-3.5 w-20 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
                </div>
              ))}
            </div>
          </section>
        )
      )}
    </div>
  );
}
