export {
  ATTR_LABELS,
  COMBAT_CATALOG,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  EQUIP_BY_ID,
  EQUIPS_BY_PART,
  formatSpBars,
  RESISTANCE_GRADES,
  resistanceToGrade,
  resolveStepSkillIcon,
  ROLE_LABELS,
  TIMELINE_ACTION_LABELS,
  type AttrKey,
  type BattleSkillRule,
  type CombatCatalogOperator,
  type CombatElement,
  type CombatEquipSuit,
  type CombatRole,
  type CombatT4Equip,
  type EnemyTargetConfig,
  type RotationStepSpec,
  type StartMode,
  type TimelineActionKind,
  type UltRule,
} from "./catalog";

export {
  compileOperatorSkillSpec,
  computeOperatorPanelStats,
  weaponRanksFromRefine,
  weaponRefineFromRanks,
  type CompiledSkillCoeffs,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
} from "./panel";

export {
  allowedRolesForOperator,
  buildEquipCandidatesForSlot,
  COMBAT_SQUAD_PRESETS,
  createDefaultCombatState,
  createOperatorLoadout,
  DEFAULT_MICRO_TECHS,
  FIXED_UTILITY_OPERATORS,
  isFixedUtilityOperator,
  loadCombatState,
  MICRO_TECH_ITEMS,
  pickEquipSetForSuit,
  prepareWorkingSquadForTier,
  PURE_UTILITY_SUIT_OPERATORS,
  recommendGearForRole,
  recommendRoleForOperator,
  resolveMainControlOp,
  resolvePrimaryCarryLoadout,
  sanitizeCombatState,
  saveCombatState,
  type CombatMicroTechConfig,
  type CombatPlannerState,
  type CombatSquadPreset,
} from "./loadout";

export {
  analyzeSquadSynergy,
  type OffMetaBuildPrediction,
  type SquadSynergyReport,
  type SynergyConflictItem,
  type SynergyEdge,
  type SynergySimulationSnapshot,
} from "./synergy";

export {
  AXIS_LABELS,
  PHASE_LABELS,
  SP_NATURAL_REGEN_PER_SEC,
  type ActiveBuffChip,
  type DamageMultiplierBreakdown,
  type JueP2HudState,
  type OperatorMechanismBadge,
  type RotationAxis,
  type RotationPhase,
  type SimulatedTimelineStep,
  type StepHudSnapshot,
  type StepRuntimeDiagnostics,
} from "./runtime";

export {
  effectiveMicroForSimplicity,
  planAutoRotation,
  type PlannedStepMeta,
  type PlannerSimplicityLevel,
  type TeamReactionContract,
} from "./rotation-planner";

export {
  computeChargeRoundRegularityPct,
  computeRotationErgonomics,
  computeTolerantChargeThreshold,
  resolveTolerantRotation,
  TOLERANCE_PRESET_OPTIONS,
  type RotationErgonomicsReport,
  type TolerantRotationResolution,
} from "./tolerance";

export {
  evaluateCombatSquad,
  normalizeCustomTimelineMeta,
  simulateMode,
  type AxisSegmentSummary,
  type FullCombatEvaluation,
  type OperatorChargeBreakdown,
  type OperatorDamageContribution,
  type ResistanceTierEval,
  type RotationRoundSummary,
  type SingleModeSimulationResult,
} from "./evaluate";

export {
  buildSampleFlawedRotationText,
  formatRotationBlueprint,
  formatStepShortToken,
  parseRotationText,
  type ParsedRotationResult,
} from "./rotation-io";

export {
  auditRotation,
  compareRotations,
  type AuditCategory,
  type AuditSeverity,
  type OperatorComparisonRow,
  type RotationAuditIssue,
  type RotationAuditReport,
  type RotationBenchmarkComparison,
  type RoundSequenceDiffRow,
} from "./rotation-diagnostics";

export {
  applyRustCombatResponseToSquad,
  buildCombatSolveRequest,
  type CombatWasmMode,
  type RustCombatSolveRequest,
  type RustCombatSolveResponse,
  type RustEquipCandidateSpec,
  type RustOperatorSlotSpec,
  type RustPanelSpec,
} from "./wasm-bridge";

export {
  computeChargeGearTierTable,
  computePotentialRefineLadder,
  computeSuitSpreadsheet,
  computeWeaponSpreadsheet,
  evaluateCustomChargeFormula,
  formatTheorycraftMarkdown,
  optimizeSquadLoadoutsDirect,
  type ChargeGearTierRow,
  type CustomChargeCalcInput,
  type CustomChargeCalcOutput,
  type PotentialLadderRow,
  type SuitSpreadsheetRow,
  type WeaponSpreadsheetRow,
} from "./theorycraft-tables";

export {
  buildStepOperationGuide,
  describeElementStackTitle,
  interpolatePlaybackFrame,
  parseEnemyVisualState,
  PLAYBACK_SPEED_OPTIONS,
  resolvePlaybackWindow,
  resolveStepActionElement,
  type BeatMotionKind,
  type KeyTokenCategory,
  type LitComboPrompt,
  type ParsedEnemyVisualState,
  type PlaybackFrameSnapshot,
  type PlaybackSpeed,
  type PlaybackSubBeat,
  type PlaybackWindow,
  type RecentKeyToken,
  type StepOperationGuide,
} from "./playback";

export {
  OFFICIAL_INFLICTION_ICONS,
  resolveEnemyOfficialStatusTiles,
  resolveOfficialSubNoteIcon,
  type OfficialHudStatusTile,
} from "./status-icons";
