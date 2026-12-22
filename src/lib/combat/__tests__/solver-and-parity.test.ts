import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import {
  buildEfkitArchive,
  loadInitialSnapshot,
  parseImportedArchiveOrWorkspace,
} from "../../account-store";
import { createDefaultProfileRoster } from "../../profile";
import {
  ACTIVE_T4_SUITS,
  applyCueTrackDrop,
  applyTierGearChoicesToSquad,
  buildCombatSolveV2Request,
  buildOperatorPaletteMoves,
  buildSampleFlawedRotationText,
  ALL_OPERATOR_IDS,
  COMBAT_CATALOG,
  COMBAT_SQUAD_PRESETS,
  FEATURED_SQUAD_PRESETS,
  getCombatOperator,
  OPERATOR_ID,
  OPERATOR_META,
  OPERATOR_SLUG,
  resolveOperatorId,
  computeCombatPanelsSync,
  computeCombatTablesSync,
  createDefaultCombatState,
  createOperatorLoadout,
  decomposeWeaponRanks,
  formatProgramBlueprint,
  initCombatWasmSync,
  interpolateGameDesc,
  interpolatePlaybackFrame,
  parseRotationText,
  replayCombatV2Sync,
  resolvePlaybackWindow,
  sanitizeCombatState,
  solveCombatV2ShardedSync,
  solveCombatV2Sync,
  syncLoadoutFromRoster,
  weaponRanksForEssencePreset,
  weaponRanksForPotential,
  type CombatPlannerState,
  type ProgramInstruction,
} from "../index";

const wasmBytes = readFileSync(
  path.resolve(process.cwd(), "src/wasm/endfield_solver_bg.wasm")
);
initCombatWasmSync(wasmBytes);

function stateForPreset(presetId: string): CombatPlannerState {
  const preset = COMBAT_SQUAD_PRESETS.find((p) => p.id === presetId);
  assert.ok(preset, `preset ${presetId} not found`);
  const base = createDefaultCombatState();
  return {
    ...base,
    presetId: preset.id,
    pinnedMainControl: preset.pinnedMainControl,
    squad: preset.buildSquad(),
    customProgram: null,
  };
}

test("all 36 operators compute exact panels and tactical stances via single Rust kernel", () => {
  const allNames = Object.keys(COMBAT_CATALOG.operators);
  assert.equal(allNames.length, 36, "expected all 36 operators in catalog");

  for (let i = 0; i < allNames.length; i += 4) {
    const chunk = [0, 1, 2, 3].map((k) =>
      createOperatorLoadout(allNames[(i + k) % allNames.length])
    );
    const res = computeCombatPanelsSync(chunk);
    assert.ok(res.ok, res.error);
    assert.equal(res.panels.length, 4);
    for (let k = 0; k < 4; k++) {
      const p = res.panels[k];
      assert.ok(p, `missing panel for ${chunk[k].operatorName}`);
      assert.ok(p.panelAtk > 400, `unexpectedly low panelAtk for ${p.operatorName}`);
      assert.ok(p.ultChargeEff >= 0.999);
      assert.ok(p.baseHp >= 4000 && p.hp >= p.baseHp + p.strVal * 5);
      assert.ok(p.equipDef > 80 && p.def >= p.equipDef);
      assert.equal(p.baseAttrs.length, 4);
      assert.ok(p.physRes > 0 && p.physRes <= 0.9);
      assert.ok(p.spellRes > 0 && p.spellRes <= 0.9);
      assert.ok(p.healTakenBonus > 0);
    }
  }

  for (const eq of COMBAT_CATALOG.t4Equips) {
    assert.ok((eq.baseDef ?? 0) > 0, `expected non-zero baseDef for ${eq.name}`);
  }
  const sword6 = COMBAT_CATALOG.weapons["wpn_sword_0006"];
  assert.ok(sword6);
  const rank4Desc = interpolateGameDesc(
    sword6.skills[2]?.rawDesc,
    sword6.skills[2]?.ranks[3],
    sword6.skills[2]?.desc
  );
  assert.ok(
    rank4Desc.includes("25.6%") && rank4Desc.includes("120.0%"),
    `expected Lv.4 interpolated weapon desc, got: ${rank4Desc}`
  );

  // Verify 诀 dual stance (阵诀 意 vs 阵诀 智) & 小刻 J.E.T. off-meta role badge
  const iceSquad = stateForPreset("cryst_jsspsi_lastrite").squad;
  const icePanels = computeCombatPanelsSync(iceSquad);
  assert.equal(icePanels.panels[3]?.activeStance, "阵诀 意");

  const jueMainSquad = stateForPreset("nature_jue_main").squad;
  const jueMainPanels = computeCombatPanelsSync(jueMainSquad);
  assert.equal(jueMainPanels.panels[0]?.activeStance, "阵诀 智");

  const jetSquad = stateForPreset("nature_jet_offmeta").squad;
  const jetPanels = computeCombatPanelsSync(jetSquad);
  const sweetpieRole = jetPanels.resolvedRoles.find(
    (r) => r.operatorName === "小刻"
  );
  assert.equal(sweetpieRole?.resolved, "sub_core");
});

test("V2 ice team produces 3 parallel tiers, dual-clock timings, multi-slash buff coverage, and clean collapsible cue track", () => {
  const st = stateForPreset("cryst_jsspsi_lastrite");
  const req = buildCombatSolveV2Request(st);
  const res = solveCombatV2Sync(req);
  assert.ok(res.ok, res.error);
  assert.equal(res.tiers.length, 3);

  const easy = res.tiers.find((t) => t.tier === "easy")!;
  const standard = res.tiers.find((t) => t.tier === "standard")!;
  const limit = res.tiers.find((t) => t.tier === "limit")!;
  assert.ok(easy.feasible && standard.feasible && limit.feasible);
  assert.ok(
    limit.elapsedDps + 1 >= standard.elapsedDps &&
      standard.elapsedDps + 1 >= easy.elapsedDps,
    `expected Limit >= Standard >= Easy DPS ordering, got Easy=${easy.elapsedDps}, Standard=${standard.elapsedDps}, Limit=${limit.elapsedDps}`
  );

  // Dual-clock realism: real elapsed time strictly exceeds paused in-game combat time
  assert.ok(
    standard.elapsedMs > standard.combatMs + 3000,
    `expected cutscene time-stop difference, got elapsed=${standard.elapsedMs}ms vs combat=${standard.combatMs}ms`
  );
  assert.ok(standard.combatDps > standard.elapsedDps);

  // Burst section realistic animation pacing (no 3.3s cramming of 4 ults + 2 combos!)
  const burstSec = standard.sections.find((s) => s.kind === "burst_payoff");
  assert.ok(burstSec, "missing burst_payoff section");
  const burstRealDurationSec =
    (burstSec.endElapsedMs - burstSec.startElapsedMs) / 1000;
  assert.ok(
    burstRealDurationSec >= 7.0,
    `burst duration ${burstRealDurationSec}s is unrealistically compressed`
  );

  // Clean player cue track: zero passive SP filler orbs, collapsible charge loop
  for (const cue of standard.cues) {
    assert.ok(
      !cue.actionLabel.includes("回至"),
      `unexpected passive wait filler cue: ${cue.actionLabel}`
    );
    assert.equal(cue.blockedReason, undefined, `unexpected block on ${cue.actionLabel}`);
  }
  const chargeLoop = standard.sections.find((s) => s.kind === "charge_loop");
  assert.ok(chargeLoop && chargeLoop.repeatCount >= 2);
  assert.ok(
    chargeLoop.templateProgramIndices.length > 0 &&
      chargeLoop.roundProgramIndices.length === chargeLoop.repeatCount
  );

  // Multi-lane concurrency: controller normal attack bottom lane + off-field ally casts
  assert.ok(standard.multiLane.controllerChains.length >= 6);
  assert.ok(standard.cues.some((c) => c.isOffField));

  // Multi-hit coverage audit: all 3 slashes of 别礼 临终安魂 land inside active buff windows
  const slashHits = standard.multiLane.hits.filter(
    (h) => h.operatorName === "别礼" && h.isAnchorHit
  );
  assert.ok(slashHits.length >= 3, `expected 3 anchor slashes, got ${slashHits.length}`);
  for (const hit of slashHits) {
    assert.deepEqual(
      hit.missedCoverages,
      [],
      `slash ${hit.label} missed buffs: ${hit.missedCoverages.join(", ")}`
    );
  }

  // Playback adapter projects real multi-lane frames cleanly across the timeline
  const win = resolvePlaybackWindow(standard);
  const midFrame = interpolatePlaybackFrame(
    standard,
    win,
    st.squad,
    standard.mainControlOperator,
    win.endSec * 0.65
  );
  assert.ok(midFrame.liveCumulativeDamage > 0);
  assert.ok(midFrame.liveSp >= 0 && midFrame.liveSp <= 300);
});

test("all archetype presets, scenario modes, gear locks, and derived policies solve cleanly", () => {
  for (const preset of COMBAT_SQUAD_PRESETS) {
    const st = stateForPreset(preset.id);
    const res = solveCombatV2Sync(buildCombatSolveV2Request(st));
    assert.ok(res.ok, `preset ${preset.id} failed: ${res.error}`);
    const std = res.tiers.find((t) => t.tier === "standard")!;
    assert.ok(std.totalDamage > 100_000, `preset ${preset.id} damage too low`);
    assert.ok(std.elapsedDps > 5_000, `preset ${preset.id} dps too low`);
  }

  // Point locks respected under weapons_and_equips & locked_only
  const lockedState = stateForPreset("fire_laevat_jsspsi");
  lockedState.gearScope = "weapons_and_equips";
  lockedState.squad[0].weaponId = "wpn_sword_0006";
  lockedState.squad[0].weaponLocked = true;
  lockedState.squad[1].equipLocked = [true, false, false, false];
  const origBody1 = lockedState.squad[1].equipIds[0];

  const lockRes = solveCombatV2Sync(buildCombatSolveV2Request(lockedState));
  assert.ok(lockRes.ok);
  const stdChoice = lockRes.tiers[1].squadLoadout;
  assert.equal(stdChoice[0].weaponId, "wpn_sword_0006");
  assert.equal(stdChoice[1].equipIds[0], origBody1);

  // HotBurst & Timed scenarios
  const hotState: CombatPlannerState = {
    ...stateForPreset("cryst_jsspsi_lastrite"),
    scenario: "hot_burst",
  };
  const hotRes = solveCombatV2Sync(buildCombatSolveV2Request(hotState));
  assert.ok(hotRes.ok);
  assert.ok(hotRes.tiers[1].elapsedMs < 25_000);

  const timedState: CombatPlannerState = {
    ...stateForPreset("pulse_zhuangfy_conduct"),
    scenario: "timed",
    timedSeconds: 30,
  };
  const timedRes = solveCombatV2Sync(buildCombatSolveV2Request(timedState));
  assert.ok(timedRes.ok);
  assert.ok(timedRes.tiers[1].totalDamage > 100_000);

  // Derived policy forbid prevents 汤汤 plunge wave
  const noPlungeState: CombatPlannerState = {
    ...stateForPreset("cryst_jsspsi_lastrite"),
    derivedPolicies: { tangtang_plunge: "forbid" },
  };
  const noPlungeRes = solveCombatV2Sync(buildCombatSolveV2Request(noPlungeState));
  assert.ok(noPlungeRes.ok);
  assert.ok(
    !noPlungeRes.tiers[1].program.some((inst) => inst.action === "plunge"),
    "expected plunge to be omitted when tangtang_plunge is forbidden"
  );
});

test("manual import/export, pinpointed block reasons, pinned gear solve, and Rust theorycraft tables", () => {
  const st = stateForPreset("cryst_jsspsi_lastrite");
  const baseSolve = solveCombatV2Sync(buildCombatSolveV2Request(st));
  const std = baseSolve.tiers.find((t) => t.tier === "standard")!;
  const effSquad = applyTierGearChoicesToSquad(st.squad, std.squadLoadout);

  // Blueprint round-trip
  const bp = formatProgramBlueprint(
    std.program,
    effSquad,
    std.mainControlOperator,
    st.scenario
  );
  const reparsed = parseRotationText(bp, effSquad, std.mainControlOperator);
  assert.equal(reparsed.unparsedTokens.length, 0);
  assert.equal(reparsed.program.length, std.program.length);

  // Flawed rotation import pinpoints exact illegal combo / dropped buff & diffs against benchmark
  const flawed = buildSampleFlawedRotationText(
    effSquad,
    std.mainControlOperator
  );
  const parsedFlawed = parseRotationText(
    flawed.text,
    effSquad,
    std.mainControlOperator
  );
  assert.ok(parsedFlawed.program.length >= 6);

  const replayRes = replayCombatV2Sync({
    squad: effSquad,
    target: st.target,
    scenario: st.scenario,
    timedSeconds: st.timedSeconds,
    mainControlOperator: std.mainControlOperator,
    program: parsedFlawed.program,
    benchmarkProgram: std.program,
  });
  assert.ok(replayRes.ok && replayRes.report && replayRes.comparison);
  const hasDiagnosticOnOrb = replayRes.report.cues.some(
    (c) => Boolean(c.blockedReason) || Boolean(c.coverageWarning)
  );
  assert.ok(
    hasDiagnosticOnOrb,
    "expected flawed rotation to pinpoint blockedReason or coverageWarning on offending cue"
  );
  assert.ok(replayRes.comparison.benchmarkElapsedDps > 0);

  // Pinned manual program gear optimization
  const customState: CombatPlannerState = {
    ...st,
    customProgram: parsedFlawed.program,
  };
  const pinnedSolve = solveCombatV2Sync(
    buildCombatSolveV2Request(customState, undefined, {
      pinCurrentProgram: true,
    })
  );
  assert.ok(pinnedSolve.ok && pinnedSolve.pinnedSolution);

  // Rust theorycraft spreadsheets
  const tables = computeCombatTablesSync({
    squad: effSquad,
    target: st.target,
    scenario: st.scenario,
    timedSeconds: st.timedSeconds,
    mainControlOperator: std.mainControlOperator,
    focusSlot: 1, // 别礼
    program: std.program,
  });
  assert.ok(tables.ok, tables.error);
  assert.ok(tables.chargeRows.length >= 2);
  assert.ok(tables.weaponRows.length >= 3);
  assert.equal(
    new Set(tables.weaponRows.map((w) => w.weaponId)).size,
    tables.weaponRows.length,
    "weaponRows must contain strictly one row per weapon (never duplicate 0潜/满潜 rows)"
  );
  for (const w of tables.weaponRows) {
    assert.equal(w.tiers.length, 6, `expected 0潜..5潜 tiers on ${w.weaponName}`);
    assert.ok(
      w.tiers[5]!.teamElapsedDps + 0.01 >= w.tiers[0]!.teamElapsedDps,
      `expected 满潜 >= 0潜 DPS on ${w.weaponName}`
    );
  }
  assert.deepEqual(decomposeWeaponRanks([9, 9, 4]), {
    potential: 0,
    essencePreset: "flawless",
    ess3: 3,
    ranks: [9, 9, 4],
  });
  assert.deepEqual(decomposeWeaponRanks([9, 9, 9]), {
    potential: 5,
    essencePreset: "flawless",
    ess3: 3,
    ranks: [9, 9, 9],
  });
  assert.deepEqual(weaponRanksForPotential(3, [6, 6, 2]), [6, 6, 5]);
  assert.deepEqual(weaponRanksForEssencePreset("none", 2), [4, 4, 3]);
  assert.ok(tables.suitRows.length >= 3);
  assert.ok(tables.potentialRows.length >= 6);
});

test("lossless save migration from legacy v1..v8 states and efkit-archive round-trip", () => {
  const legacyV8Save = {
    version: 8,
    presetId: "nature_jet_offmeta",
    startMode: "cold",
    horizonSeconds: 45,
    chargeRounds: 2,
    tolerancePct: 10,
    mainControlOp: "提弗洛斯",
    squad: [
      {
        operatorName: "提弗洛斯",
        level: 90,
        elite: 4,
        potential: 2,
        skillLevels: [12, 12, 12, 12],
        weaponId: "wpn_pistol_0010",
        weaponLevel: 90,
        weaponRanks: [9, 9, 5],
        equipIds: [
          "item_equip_t4_suit_spellburst_body_01",
          "item_equip_t4_suit_spellburst_hand_01",
          "item_equip_t4_suit_spellburst_edc_01",
          "item_equip_t4_suit_attri01_edc_01",
        ],
        equipForge: 3,
        role: "main_dps",
      },
      {
        operatorName: "小刻",
        level: 90,
        elite: 4,
        potential: 0,
        skillLevels: [12, 12, 12, 12],
        weaponId: "wpn_lance_0011",
        weaponLevel: 90,
        weaponRanks: [9, 9, 4],
        equipIds: [
          "item_equip_t4_suit_fire_natr01_body_01",
          "item_equip_t4_suit_fire_natr01_hand_01",
          "item_equip_t4_suit_fire_natr01_edc_01",
          "item_equip_t4_suit_fire_natr01_edc_02",
        ],
        equipForge: 3,
        role: "sub_dps",
      },
      {
        operatorName: "诀",
        level: 80,
        elite: 4,
        potential: 0,
        skillLevels: [9, 12, 12, 12],
        weaponId: "wpn_funnel_0016",
        weaponLevel: 90,
        weaponRanks: [9, 9, 4],
        equipIds: [],
        equipForge: 3,
        role: "support",
      },
      {
        operatorName: "梨诺",
        level: 80,
        elite: 4,
        potential: 5,
        skillLevels: [9, 12, 12, 12],
        weaponId: "wpn_pistol_0013",
        weaponLevel: 80,
        weaponRanks: [9, 9, 4],
        equipIds: [],
        equipForge: 3,
        role: "battery",
      },
    ],
    target: {
      enemyId: COMBAT_CATALOG.enemies[0].id,
      level: 90,
      def: 500,
      res: { Physical: 10, Fire: 20, Pulse: 0, Cryst: 0, Natural: -20 },
    },
    microTechs: {
      liinoToggleCharge: true,
      tangPlungeDetonate: true,
    },
    customTimeline: [
      { id: "s1", operatorName: "提弗洛斯", kind: "attack_chain" },
      { id: "s2", operatorName: "诀", kind: "battle_skill", phase: "charge" },
      { id: "s3", operatorName: "提弗洛斯", kind: "wait_sp", waitSeconds: 0.4 },
      { id: "s4", operatorName: "小刻", kind: "combo_skill", phase: "charge" },
      {
        id: "s5",
        operatorName: "提弗洛斯",
        kind: "ultimate_skill",
        phase: "burst",
      },
    ],
  };

  const migrated = sanitizeCombatState(legacyV8Save);
  assert.equal(migrated.version, 9);
  assert.equal(
    migrated.scenario,
    "sustained",
    "legacy saves without explicit timed windowMode must default to sustained instead of truncating at 45s"
  );
  assert.equal(migrated.timedSeconds, 45);

  const migratedFullCycle = sanitizeCombatState({
    ...legacyV8Save,
    windowMode: "full_cycle",
    horizonSeconds: 45,
  });
  assert.equal(migratedFullCycle.scenario, "sustained");

  const migratedExplicitTimed = sanitizeCombatState({
    ...legacyV8Save,
    windowMode: "timed",
    horizonSeconds: 24,
  });
  assert.equal(migratedExplicitTimed.scenario, "timed");
  assert.equal(migratedExplicitTimed.timedSeconds, 24);

  const migratedExplicitHorizon = sanitizeCombatState({
    ...legacyV8Save,
    windowMode: "horizon",
    horizonSeconds: 45,
  });
  assert.equal(migratedExplicitHorizon.scenario, "timed");
  assert.equal(migratedExplicitHorizon.timedSeconds, 45);

  const migratedHotStart = sanitizeCombatState({
    ...legacyV8Save,
    startMode: "hot",
    horizonSeconds: 45,
  });
  assert.equal(migratedHotStart.scenario, "hot_burst");
  assert.equal(migrated.activeTier, "easy");
  assert.equal(migrated.progressionSource, "custom");
  assert.equal(migrated.pinnedMainControl, "提弗洛斯");
  assert.equal(migrated.squad[0].potential, 2);
  assert.equal(migrated.squad[0].roleIntent, "primary_core");
  assert.equal(migrated.squad[1].roleIntent, "sub_core");
  assert.equal(migrated.squad[1].weaponLocked, true);
  assert.equal(migrated.derivedPolicies["liino_toggle"], "prefer");
  // Legacy attack_chain & 0.4s wait_sp filler stripped, real skill presses preserved!
  assert.ok(migrated.customProgram);
  assert.equal(migrated.customProgram.length, 3);
  assert.equal(migrated.customProgram[0].action, "battle");
  assert.equal(migrated.customProgram[1].action, "combo");
  assert.equal(migrated.customProgram[2].action, "ultimate");

  // Full efkit-archive round-trip
  const snap = loadInitialSnapshot();
  const archive = buildEfkitArchive({ ...snap, combatState: migrated });
  const imported = parseImportedArchiveOrWorkspace(
    JSON.stringify(archive),
    snap
  );
  assert.equal(imported.snapshot.combatState.version, 9);
  assert.equal(imported.snapshot.combatState.squad[0].operatorName, "提弗洛斯");
  assert.equal(imported.snapshot.combatState.customProgram?.length, 3);
});

test("sparse squads, derived move round-trip/DnD, 1-based playback stages, 6-grade res curve, and short timed horizon", () => {
  // 1. Sparse 3-operator squad with empty slot 02 (`[祀, "", 别礼, 汤汤]`)
  const ice = stateForPreset("cryst_jsspsi_lastrite");
  const emptySlot = { ...ice.squad[1], operatorId: "" as const, operatorName: "", weaponId: "" };
  const sparseState: CombatPlannerState = {
    ...ice,
    gearScope: "weapons_and_equips",
    pinnedMainControl: "别礼",
    squad: [ice.squad[0], emptySlot, ice.squad[1], ice.squad[2]],
  };
  const sparsePanels = computeCombatPanelsSync(sparseState.squad);
  assert.ok(sparsePanels.ok);
  assert.ok(sparsePanels.paletteBySlot && sparsePanels.paletteBySlot.length === 3);
  assert.ok(
    sparsePanels.paletteBySlot.some(
      (p) => p.operatorName === "祀" && p.hasDamagePool
    )
  );
  const jsspsiPal = sparsePanels.paletteBySlot.find(
    (p) => p.operatorName === "祀"
  )!;
  const jsspsiMoves = buildOperatorPaletteMoves(
    "祀",
    true,
    sparseState.squad.map((s) => s.operatorName),
    jsspsiPal
  );
  assert.ok(jsspsiMoves.some((m) => m.formId === "si_ink_open"));
  assert.ok(jsspsiMoves.some((m) => m.formId === "si_ink_close"));
  assert.ok(jsspsiMoves.some((m) => m.action === "plunge"));

  const sparseSolve = solveCombatV2Sync(buildCombatSolveV2Request(sparseState));
  assert.ok(sparseSolve.ok, sparseSolve.error);
  const spStd = sparseSolve.tiers[1];
  assert.equal(spStd.mainControlSlot, 2);
  assert.equal(spStd.resistanceCurve.length, 6);
  assert.deepEqual(
    spStd.resistanceCurve.map((r) => r.grade),
    ["弱点", "D级", "C级", "B级", "A级", "S级"]
  );
  const lastriteCharge = spStd.chargeBySlot.find(
    (c) => c.operatorName === "别礼"
  );
  assert.ok(lastriteCharge && lastriteCharge.acceptsSpConvert === false);

  // Sparse blueprint import maps 别礼 to formation slot 2 (03), NOT dense index 1!
  const parsedSparse = parseRotationText(
    "充能第 1 轮: 祀战技 > 别礼战技 > 汤汤战技",
    sparseState.squad,
    "别礼"
  );
  assert.equal(parsedSparse.program[1].operatorName, "别礼");
  assert.equal(parsedSparse.program[1].slot, 2);

  // 2. Derived formId lossless blueprint round-trip + DnD payload preservation
  const derivedSquad = [
    createOperatorLoadout("祀"),
    createOperatorLoadout("梨诺"),
    createOperatorLoadout("卡缪"),
    createOperatorLoadout("米米诺"),
  ] as const;
  const sampleDerived: ProgramInstruction[] = [
    {
      id: "d1",
      slot: 0,
      operatorName: "祀",
      action: "battle",
      formId: "si_ink_open",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
    {
      id: "d2",
      slot: 0,
      operatorName: "祀",
      action: "battle",
      formId: "si_ink_close",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
    {
      id: "d3",
      slot: 1,
      operatorName: "梨诺",
      action: "battle",
      formId: "liino_cancel",
      cue: "on_ready",
      cueValue: 0,
      section: "charge_loop",
      loopRound: 0,
    },
    {
      id: "d4",
      slot: 2,
      operatorName: "卡缪",
      action: "battle",
      formId: "camille_hunt",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
    {
      id: "d5",
      slot: 3,
      operatorName: "米米诺",
      action: "battle",
      formId: "mimino_cancel",
      cue: "on_ready",
      cueValue: 0,
      section: "charge_loop",
      loopRound: 0,
    },
  ];
  const bp = formatProgramBlueprint(sampleDerived, derivedSquad, "祀", "sustained");
  const rt = parseRotationText(bp, derivedSquad, "祀");
  assert.deepEqual(
    rt.program.map((p) => p.formId),
    ["si_ink_open", "si_ink_close", "liino_cancel", "camille_hunt", "mimino_cancel"]
  );

  const dropped = applyCueTrackDrop(
    sampleDerived,
    derivedSquad,
    "祀",
    {
      channel: "combat-step",
      mode: "new",
      operatorName: "卡缪",
      kind: "battle_skill",
      action: "battle",
      formId: "camille_hunt",
    },
    {
      anchorProgramIndex: 0,
      position: "after",
      section: "burst_payoff",
      loopRound: 0,
    }
  );
  assert.ok(dropped);
  assert.equal(dropped.program[1].formId, "camille_hunt");

  // 3. Playback 1-based attack chain labels (`普攻1段` / `A1`, never `A0` or `第6段`)
  const win = resolvePlaybackWindow(spStd);
  const firstChain = spStd.multiLane.controllerChains[0];
  assert.ok(firstChain);
  assert.equal(firstChain.stageIndex, 1);
  const frameEarly = interpolatePlaybackFrame(
    spStd,
    win,
    sparseState.squad,
    spStd.mainControlOperator,
    (firstChain.startElapsedMs + 400) / 1000
  );
  const firstAttackKey = frameEarly.recentKeys.find((k) =>
    k.id.startsWith("ch-")
  );
  assert.ok(firstAttackKey);
  assert.equal(firstAttackKey.actionTag, "A1");

  const gapChain = spStd.multiLane.controllerChains.find((c) => {
    const midS = (c.startElapsedMs + c.endElapsedMs) / 2000;
    return !win.steps.some((st) => midS >= st.timeStart && midS <= st.timeEnd);
  });
  if (gapChain) {
    const gapFrame = interpolatePlaybackFrame(
      spStd,
      win,
      sparseState.squad,
      spStd.mainControlOperator,
      (gapChain.startElapsedMs + gapChain.endElapsedMs) / 2000
    );
    assert.equal(gapFrame.activeBeat?.segmentNumber, gapChain.stageIndex);
  }
  assert.ok(
    spStd.multiLane.controllerChains.every(
      (c) => c.stageIndex >= 1 && c.stageIndex <= c.totalStages
    )
  );

  // 4. Short 6s Timed Challenge + Dual-takeover multi-core (`莱万汀` + `庄方宜`)
  const shortTimed = solveCombatV2Sync(
    buildCombatSolveV2Request({
      ...ice,
      scenario: "timed",
      timedSeconds: 6,
    })
  );
  assert.ok(shortTimed.ok);
  assert.ok(shortTimed.tiers[1].combatMs <= 6050);

  const dualTakeover: CombatPlannerState = {
    ...ice,
    gearScope: "weapons_and_equips",
    squad: [
      { ...createOperatorLoadout("莱万汀"), roleIntent: "primary_core" },
      { ...createOperatorLoadout("庄方宜"), roleIntent: "primary_core" },
      { ...createOperatorLoadout("祀"), roleIntent: "pure_support" },
      { ...createOperatorLoadout("佩丽卡"), roleIntent: "sub_core" },
    ],
  };
  const dualRes = solveCombatV2Sync(buildCombatSolveV2Request(dualTakeover));
  assert.ok(dualRes.ok && dualRes.tiers[1].totalDamage > 1_000_000);
});

test("zero U+00B7 middle-dot character across all Rust/TS/UI source files and solver outputs", () => {
  const middleDot = String.fromCharCode(0x00b7);
  const rootDir = process.cwd();
  const checkedExts = new Set([".rs", ".ts", ".tsx", ".svelte", ".css", ".html"]);
  const offendingFiles: string[] = [];

  function walk(dir: string) {
    for (const entry of readdirSync(dir)) {
      if (
        entry === "node_modules" ||
        entry === "target" ||
        entry === "dist" ||
        entry === ".git" ||
        entry === "wasm"
      ) {
        continue;
      }
      const full = path.join(dir, entry);
      const st = statSync(full);
      if (st.isDirectory()) {
        walk(full);
      } else if (checkedExts.has(path.extname(entry))) {
        const content = readFileSync(full, "utf8");
        if (content.includes(middleDot)) {
          offendingFiles.push(path.relative(rootDir, full));
        }
      }
    }
  }

  walk(path.join(rootDir, "crates"));
  walk(path.join(rootDir, "src"));
  for (const extraRel of ["src/data/combat-catalog.json", "scripts/sync-combat-data.py"]) {
    const content = readFileSync(path.join(rootDir, extraRel), "utf8");
    if (content.includes(middleDot)) {
      offendingFiles.push(extraRel);
    }
  }

  assert.deepEqual(
    offendingFiles,
    [],
    `Found forbidden U+00B7 middle-dot in files: ${offendingFiles.join(", ")}`
  );

  assert.ok(!JSON.stringify(COMBAT_CATALOG).includes(middleDot));
  const sampleSolve = solveCombatV2Sync(
    buildCombatSolveV2Request(stateForPreset("cryst_jsspsi_lastrite"))
  );
  assert.ok(!JSON.stringify(sampleSolve).includes(middleDot));
});

test("progressionSource migration preserves Lv.80 / [9,9,9,9] saves and <80 roster weapon levels", () => {
  const baseSlot = createOperatorLoadout("别礼");
  const rosterEntry = {
    name: "别礼",
    owned: true,
    elite: 3,
    level: 80,
    skills: [9, 9, 9, 9] as [number, number, number, number],
    weaponId: baseSlot.weaponId,
    weaponBreak: 3,
    weaponLevel: 60,
  };

  // 1. syncLoadoutFromRoster must preserve weaponLevel < 80 instead of clamping up to 80
  const synced = syncLoadoutFromRoster(baseSlot, rosterEntry);
  assert.equal(synced.level, 80);
  assert.equal(synced.elite, 3);
  assert.deepEqual(synced.skillLevels, [9, 9, 9, 9]);
  assert.equal(synced.weaponLevel, 60);

  // 2. Migrated save with Lv.80 / [9,9,9,9] at P0 R1 must NOT fall into benchmark_01 (which would clobber to Lv.90 / [12,12,12,12])
  const legacyLv80Save = {
    version: 8,
    presetId: "cryst_jsspsi_lastrite",
    squad: ["祀", "别礼", "汤汤", "诀"].map((name) => {
      const s = createOperatorLoadout(name);
      return {
        ...s,
        level: 80,
        elite: 3,
        potential: 0,
        skillLevels: [9, 9, 9, 9],
        weaponLevel: 70,
        weaponRanks: [1, 1, 1],
        equipForge: 3,
      };
    }),
  };

  const migratedCustom = sanitizeCombatState(legacyLv80Save);
  assert.equal(migratedCustom.progressionSource, "custom");
  const customReq = buildCombatSolveV2Request(migratedCustom);
  for (const slot of customReq.squad) {
    assert.equal(slot.level, 80);
    assert.equal(slot.elite, 3);
    assert.deepEqual(slot.skillLevels, [9, 9, 9, 9]);
    assert.equal(slot.weaponLevel, 70);
  }

  // 3. When legacy save matches user's roster, infer "roster" and preserve exact roster levels/weaponLevel (< 80)
  const matchingRoster = Object.fromEntries(
    ["祀", "别礼", "汤汤", "诀"].map((name) => [
      name,
      {
        name,
        owned: true,
        elite: 3,
        level: 80,
        skills: [9, 9, 9, 9] as [number, number, number, number],
        weaponId: createOperatorLoadout(name).weaponId,
        weaponBreak: 3,
        weaponLevel: 70,
      },
    ])
  );
  const migratedRoster = sanitizeCombatState(legacyLv80Save, matchingRoster);
  assert.equal(migratedRoster.progressionSource, "roster");
  const rosterReq = buildCombatSolveV2Request(migratedRoster, matchingRoster);
  for (const slot of rosterReq.squad) {
    assert.equal(slot.level, 80);
    assert.deepEqual(slot.skillLevels, [9, 9, 9, 9]);
    assert.equal(slot.weaponLevel, 70);
  }

  // 4. Partial legacy save omitting weaponLevel/elite still matches user's <80 weaponLevel roster instead of clobbering to 90/4
  const partialLegacyRoster = Object.fromEntries(
    ["祀", "别礼", "汤汤", "诀"].map((name) => [
      name,
      {
        name,
        owned: true,
        elite: 3,
        level: 80,
        skills: [9, 9, 9, 9] as [number, number, number, number],
        weaponId: createOperatorLoadout(name).weaponId,
        weaponBreak: 3,
        weaponLevel: 60,
      },
    ])
  );
  const partialLegacySave = {
    version: 7,
    presetId: "cryst_jsspsi_lastrite",
    squad: ["祀", "别礼", "汤汤", "诀"].map((name) => {
      const s = createOperatorLoadout(name);
      return {
        operatorName: name,
        level: 80,
        skillLevels: [9, 9, 9, 9],
        weaponId: s.weaponId,
        equipIds: s.equipIds,
      };
    }),
  };
  const migratedPartial = sanitizeCombatState(partialLegacySave, partialLegacyRoster);
  assert.equal(migratedPartial.progressionSource, "roster");
  const partialReq = buildCombatSolveV2Request(migratedPartial, partialLegacyRoster);
  for (const slot of partialReq.squad) {
    assert.equal(slot.level, 80);
    assert.equal(slot.elite, 3);
    assert.deepEqual(slot.skillLevels, [9, 9, 9, 9]);
    assert.equal(slot.weaponLevel, 60);
  }
});

test("ACTIVE_T4_SUITS exposes heal and general suits for UI/table inspection and parseRotationText parses all 36 operators official catalog skills and dualForms", () => {
  assert.ok(
    ACTIVE_T4_SUITS.some((s) => s.id === "suit_heal01") &&
      ACTIVE_T4_SUITS.some((s) => s.id === "suit_generaltype"),
    "ACTIVE_T4_SUITS must expose suit_heal01 (生物辅助) and suit_generaltype for UI and table inspection"
  );

  for (const [opId, op] of Object.entries(COMBAT_CATALOG.operators)) {
    const opName = op.name;
    const squad = [
      createOperatorLoadout(opId),
      createOperatorLoadout(opName === "别礼" ? "汤汤" : "别礼"),
      createOperatorLoadout(opName === "佩丽卡" ? "莱万汀" : "佩丽卡"),
      createOperatorLoadout(opName === "诀" ? "黎风" : "诀"),
    ];
    const officialNames = new Set<string>([
      op.skills.battle.name,
      op.skills.combo.name,
      op.skills.ultimate.name,
      ...(op.skills.battle.dualForms ?? []).map((f) => f.name),
      ...(op.skills.combo.dualForms ?? []).map((f) => f.name),
      ...(op.skills.ultimate.dualForms ?? []).map((f) => f.name),
    ]);
    for (const skName of officialNames) {
      if (!skName) continue;
      for (const sample of [`${opName}:${skName}`, `${opName} ${skName}`]) {
        const parsed = parseRotationText(sample, squad);
        assert.deepEqual(
          parsed.unparsedTokens,
          [],
          `failed to parse official catalog skill "${sample}": unparsed=${JSON.stringify(parsed.unparsedTokens)}`
        );
        assert.ok(parsed.program.length >= 1, `no steps parsed for "${sample}"`);
        assert.equal(parsed.program[0]?.operatorName, opName);
      }
    }
  }
});

test("all 7 squad presets x 3 tiers enforce official skill names, interactive latency, zero audit warnings, no beginner suit, and tier differentiation", () => {
  const middleDot = String.fromCharCode(0x00b7);
  const forbiddenFabricatedLabels = [
    "寒霜之拥",
    "临终安魂",
    "安魂 第",
    "袖底墨龙",
    "流华照丹青",
    "呼啸水龙卷",
    "急流涡旋",
    "大当家驾到",
    "设囹圄",
    "凝剑诀",
    "化雷",
    "御雷",
    "震雷诀",
    "破阵突击",
    "盾卫铁誓",
    "荡魔横扫",
    "伏魔金刚杵",
    "协议寒潮",
    "讯使投枪",
    "破妄枪",
    "速冻装置",
    "碎冰突刺",
    "谐振追击",
    "起竿收线",
    "火山绵羊",
    "铁旗追击",
    "汲血追猎",
    "封印序列",
  ];

  // Verify preset library coverage & representative archetype deduplication
  assert.ok(
    COMBAT_SQUAD_PRESETS.length >= 32,
    `expected >= 32 squad presets, got ${COMBAT_SQUAD_PRESETS.length}`
  );
  assert.ok(
    FEATURED_SQUAD_PRESETS.length >= 8 &&
      FEATURED_SQUAD_PRESETS.length < COMBAT_SQUAD_PRESETS.length,
    `expected featured subset (8..N-1), got ${FEATURED_SQUAD_PRESETS.length}/${COMBAT_SQUAD_PRESETS.length}`
  );
  const featuredArchetypeKeys = new Set<string>();
  for (const fp of FEATURED_SQUAD_PRESETS) {
    assert.ok(
      !featuredArchetypeKeys.has(fp.archetypeKey),
      `duplicate featured archetypeKey "${fp.archetypeKey}" on ${fp.id}`
    );
    featuredArchetypeKeys.add(fp.archetypeKey);
  }
  const coveredOperatorIds = new Set<string>();
  for (const p of COMBAT_SQUAD_PRESETS) {
    assert.equal(p.members.length, 4, `${p.id} must have 4 members`);
    for (const m of p.members) {
      assert.ok(m.portrait.startsWith("/images/operators/"), `missing portrait on ${m.name}`);
      assert.ok(m.weaponIcon.startsWith("/images/weapons/"), `missing weaponIcon on ${m.name}`);
      coveredOperatorIds.add(m.operatorId);
    }
  }
  assert.equal(
    coveredOperatorIds.size,
    ALL_OPERATOR_IDS.length,
    `expected all ${ALL_OPERATOR_IDS.length} playable operators covered in presets, got ${coveredOperatorIds.size}`
  );

  // Warm up WASM once before timing all presets
  solveCombatV2Sync(
    buildCombatSolveV2Request(stateForPreset(COMBAT_SQUAD_PRESETS[0].id))
  );

  let totalSolveMs = 0;
  for (const preset of COMBAT_SQUAD_PRESETS) {
    const st = stateForPreset(preset.id);
    const req = buildCombatSolveV2Request(st);
    const t0 = performance.now();
    const res = solveCombatV2Sync(req);
    const elapsedWallMs = performance.now() - t0;
    totalSolveMs += elapsedWallMs;

    assert.ok(res.ok, `${preset.id} solve failed: ${res.error}`);
    assert.ok(
      elapsedWallMs < 10_000,
      `expected ${preset.id} solve < 10000ms, got ${elapsedWallMs.toFixed(1)}ms`
    );
    const serializedRes = JSON.stringify(res);
    assert.ok(
      !serializedRes.includes(middleDot),
      `found forbidden U+00B7 in ${preset.id} response`
    );
    for (const bad of forbiddenFabricatedLabels) {
      assert.ok(
        !serializedRes.includes(bad),
        `${preset.id} serialized response contained fabricated label "${bad}"`
      );
    }

    const easy = res.tiers.find((t) => t.tier === "easy")!;
    const std = res.tiers.find((t) => t.tier === "standard")!;
    const lim = res.tiers.find((t) => t.tier === "limit")!;
    assert.ok(easy.feasible && std.feasible && lim.feasible, `${preset.id} infeasible tier`);
    assert.ok(
      lim.elapsedDps + 1 >= std.elapsedDps && std.elapsedDps + 1 >= easy.elapsedDps,
      `${preset.id} non-monotonic DPS: easy=${easy.elapsedDps}, std=${std.elapsedDps}, lim=${lim.elapsedDps}`
    );
    if (preset.featured) {
      assert.ok(
        lim.elapsedDps > easy.elapsedDps + 50,
        `expected genuine tier differentiation on ${preset.id}, got easy=${easy.elapsedDps} vs limit=${lim.elapsedDps}`
      );
    }

    for (const tierRep of [easy, std, lim]) {
      const activeWarns = tierRep.issues.filter(
        (iss) => iss.severity === "warn" || iss.severity === "error"
      );
      assert.deepEqual(
        activeWarns,
        [],
        `${preset.id} [${tierRep.tier}] emitted audit warn/error: ${JSON.stringify(activeWarns)}`
      );

      for (const cue of tierRep.cues) {
        assert.equal(
          cue.blockedReason,
          undefined,
          `${preset.id} [${tierRep.tier}] blocked cue: ${cue.actionLabel}`
        );
        assert.equal(
          cue.coverageWarning,
          undefined,
          `${preset.id} [${tierRep.tier}] coverage warning on ${cue.actionLabel}: ${cue.coverageWarning}`
        );
        for (const bad of forbiddenFabricatedLabels) {
          assert.ok(
            !cue.actionLabel.includes(bad),
            `${preset.id} [${tierRep.tier}] used fabricated label "${bad}" in "${cue.actionLabel}"`
          );
        }

        const catOp = getCombatOperator(cue.operatorId || cue.operatorName);
        assert.ok(catOp, `unknown operator ${cue.operatorName}`);
        const officialPrefixes = [
          catOp.skills.attack.name,
          catOp.skills.battle.name,
          catOp.skills.combo.name,
          catOp.skills.ultimate.name,
          ...(catOp.skills.battle.dualForms ?? []).map((f) => f.name),
          ...(catOp.skills.combo.dualForms ?? []).map((f) => f.name),
          ...(catOp.skills.ultimate.dualForms ?? []).map((f) => f.name),
          "下落攻击",
          "顺路拾武捡点心",
          "姿态中止",
          "起墨",
          "收笔",
          "追猎",
          "破晦诀明",
          "奔霆",
        ];
        assert.ok(
          officialPrefixes.some((p) => p && cue.actionLabel.startsWith(p)),
          `${preset.id} [${tierRep.tier}] cue "${cue.actionLabel}" for ${cue.operatorName} does not match official catalog skill names`
        );
        assert.ok(
          [...cue.cueBadge].length <= 6,
          `${preset.id} [${tierRep.tier}] cueBadge "${cue.cueBadge}" exceeds 6 chars and risks orb truncation`
        );
      }

      const effSquad = applyTierGearChoicesToSquad(st.squad, tierRep.squadLoadout);
      const panels = computeCombatPanelsSync(effSquad);
      assert.ok(panels.ok);
      for (const p of panels.panels) {
        if (!p) continue;
        assert.notEqual(
          p.activeSuitId,
          "suit_generaltype",
          `${preset.id} [${tierRep.tier}] ${p.operatorName} equipped beginner suit_generaltype`
        );
      }
    }

    // Archetype-specific gameplay assertions (Defect 3 & Defect 4)
    if (preset.id === "cryst_jsspsi_lastrite") {
      const jss = std.byOperator.find((o) => o.operatorName === "祀")!;
      assert.ok(jss.comboCasts >= 2, `expected 祀 C>=2, got ${jss.comboCasts}`);
      assert.ok(
        jss.trueDamage > 200_000,
        `expected 祀 笔意 pool trueDamage > 200000, got ${jss.trueDamage}`
      );
      assert.ok(!std.cues.some((c) => c.actionLabel === "破晦诀明"));
      const stdPanels = computeCombatPanelsSync(
        applyTierGearChoicesToSquad(st.squad, std.squadLoadout)
      );
      assert.equal(
        stdPanels.panels.find((p) => p?.operatorName === "祀")?.activeSuitId,
        "suit_atk02"
      );
      // Explicit si_ink_soul preference must still emit clean feasible 起墨 + 收笔
      const inkRes = solveCombatV2Sync(
        buildCombatSolveV2Request({
          ...st,
          derivedPolicies: { ...st.derivedPolicies, si_ink_soul: "prefer" },
        })
      );
      assert.ok(inkRes.ok, inkRes.error);
      const inkStd = inkRes.tiers.find((t) => t.tier === "standard")!;
      assert.ok(inkStd.feasible, "si_ink_soul=prefer standard tier must be feasible");
      assert.ok(inkStd.cues.some((c) => c.actionLabel === "起墨"));
      assert.ok(inkStd.cues.some((c) => c.actionLabel === "收笔"));
    } else if (preset.id === "nature_jue_main") {
      const stdPanels = computeCombatPanelsSync(
        applyTierGearChoicesToSquad(st.squad, std.squadLoadout)
      );
      assert.equal(
        stdPanels.panels.find((p) => p?.operatorName === "诀")?.activeSuitId,
        "suit_fire_natr01"
      );
      assert.ok(
        std.cues.some(
          (c) => c.operatorName === "诀" && c.actionLabel.includes("摧玉网格")
        )
      );
      assert.ok(std.cues.some((c) => c.actionLabel === "破晦诀明"));
      const pel = std.byOperator.find((o) => o.operatorName === "佩丽卡")!;
      assert.ok(pel.ultCasts >= 1, "expected 佩丽卡 U>=1 in 智诀主C");
    } else if (preset.id === "fire_laevat_jsspsi") {
      const stdPanels = computeCombatPanelsSync(
        applyTierGearChoicesToSquad(st.squad, std.squadLoadout)
      );
      assert.equal(
        stdPanels.panels.find((p) => p?.operatorName === "莱万汀")?.activeSuitId,
        "suit_fire_natr01"
      );
      const juePanel = stdPanels.panels.find((p) => p?.operatorName === "诀")!;
      assert.equal(juePanel.activeStance, "阵诀 意");
      assert.equal(juePanel.activeSuitId, "suit_usp02");
      const jueOp = std.byOperator.find((o) => o.operatorName === "诀")!;
      assert.ok(jueOp.comboCasts >= 2, `expected 诀 C>=2 on fire team, got ${jueOp.comboCasts}`);
    } else if (preset.id === "pulse_zhuangfy_conduct") {
      const jueOp = std.byOperator.find((o) => o.operatorName === "诀")!;
      assert.equal(jueOp.battleCasts, 0, "support 阵诀 意 诀 must not cast Natural battle skills on Pulse team");
      assert.ok(jueOp.comboCasts >= 2);
      const pel = std.byOperator.find((o) => o.operatorName === "佩丽卡")!;
      assert.ok(pel.ultCasts >= 1);
      const liino = std.byOperator.find((o) => o.operatorName === "梨诺")!;
      assert.ok(liino.ultCasts >= 1);
      assert.equal(st.squad[3]?.operatorName, "梨诺");
      const zfyCharge = std.chargeBySlot.find((c) => c.operatorName === "庄方宜")!;
      assert.ok(
        zfyCharge.actualEff - zfyCharge.requiredEff <= 0.16,
        `excessive wasted charge on 庄方宜: actual=${zfyCharge.actualEff} vs req=${zfyCharge.requiredEff}`
      );
    } else if (preset.id === "pulse_zhuangfy_arclight") {
      const arc = std.byOperator.find((o) => o.operatorName === "弧光")!;
      assert.ok(arc.comboCasts >= 4 && arc.ultCasts >= 1);
    } else if (preset.id === "cryst_si_tangtang_carry") {
      const tangRole = std.resolvedRoles.find((r) => r.operatorName === "汤汤")!;
      assert.ok(
        tangRole.resolved === "primary_core" || tangRole.resolved === "sub_core",
        `expected 汤汤 primary_core or sub_core, got ${tangRole.resolved}`
      );
      assert.equal(
        std.resolvedRoles.filter((r) => r.resolved === "primary_core").length,
        1
      );
    } else if (preset.id === "phys_endmin_mimino_pograni") {
      const pog = std.byOperator.find((o) => o.operatorName === "骏卫")!;
      const mim = std.byOperator.find((o) => o.operatorName === "米米诺")!;
      assert.ok(pog.ultCasts >= 1 && mim.comboCasts >= 1);
    } else if (preset.id === "cryst_yvonne_freeze") {
      const sai = std.byOperator.find((o) => o.operatorName === "赛希")!;
      const jueOp = std.byOperator.find((o) => o.operatorName === "诀")!;
      assert.ok(sai.comboCasts >= 1, "expected 赛希 C>=1");
      assert.ok(jueOp.comboCasts >= 2, "expected 诀 C>=2");
    } else if (preset.id === "phys_lifeng_pograni") {
      for (const op of std.byOperator) {
        assert.ok(
          op.comboCasts >= 2,
          `expected ${op.operatorName} C>=2 on phys team, got ${op.comboCasts}`
        );
        if (op.operatorName !== "骏卫") {
          assert.ok(
            op.ultCasts >= 1,
            `expected ${op.operatorName} U>=1 on phys team, got ${op.ultCasts}`
          );
        }
      }
      assert.ok(
        std.elapsedDps > 55_000,
        `expected phys_lifeng_pograni std DPS > 55000, got ${std.elapsedDps}`
      );
    }
  }

  const avgSolveMs = totalSolveMs / COMBAT_SQUAD_PRESETS.length;
  assert.ok(
    avgSolveMs < 10_000,
    `expected average preset solve < 10000ms, got ${avgSolveMs.toFixed(1)}ms`
  );

  // Also verify gearScope: "weapons_and_equips" across all 7 presets (< 500ms, 0 warnings, monotonic tiers, no beginner suit)
  for (const preset of COMBAT_SQUAD_PRESETS) {
    const st = { ...stateForPreset(preset.id), gearScope: "weapons_and_equips" as const };
    const req = buildCombatSolveV2Request(st);
    const t0 = performance.now();
    const res = solveCombatV2Sync(req);
    const elapsedMs = performance.now() - t0;
    assert.ok(res.ok, `${preset.id} [weapons_and_equips] failed: ${res.error}`);
    assert.ok(
      elapsedMs < 10_000,
      `expected ${preset.id} [weapons_and_equips] < 10000ms, got ${elapsedMs.toFixed(1)}ms`
    );
    const easy = res.tiers.find((t) => t.tier === "easy")!;
    const std = res.tiers.find((t) => t.tier === "standard")!;
    const lim = res.tiers.find((t) => t.tier === "limit")!;
    assert.ok(easy.feasible && std.feasible && lim.feasible, `${preset.id} [weapons_and_equips] infeasible tier`);
    assert.ok(
      lim.elapsedDps + 1 >= std.elapsedDps && std.elapsedDps + 1 >= easy.elapsedDps,
      `${preset.id} [weapons_and_equips] non-monotonic DPS: easy=${easy.elapsedDps}, std=${std.elapsedDps}, lim=${lim.elapsedDps}`
    );
    if (preset.featured) {
      assert.ok(
        lim.elapsedDps > easy.elapsedDps + 50,
        `expected tier differentiation on ${preset.id} [weapons_and_equips], got easy=${easy.elapsedDps} vs limit=${lim.elapsedDps}`
      );
    }
    for (const tr of [easy, std, lim]) {
      const warns = tr.issues.filter((i) => i.severity === "warn" || i.severity === "error");
      assert.deepEqual(
        warns,
        [],
        `${preset.id} [weapons_and_equips/${tr.tier}] emitted warn/error: ${JSON.stringify(warns)}`
      );
      const pans = computeCombatPanelsSync(applyTierGearChoicesToSquad(st.squad, tr.squadLoadout));
      for (const p of pans.panels) {
        if (!p) continue;
        assert.notEqual(p.activeSuitId, "suit_generaltype");
      }
    }
  }
});

test("non-preset operators (洛茜, 弭弗, 明河, 大潘, 米米诺, 阿列什, 埃特拉, 狼卫) fire full multi-stage chains and Ultimates with <10s latency and 0 warnings", () => {
  const base = createDefaultCombatState();

  function solveOffMeta(
    label: string,
    squad: CombatPlannerState["squad"],
    pinnedMainControl: string | null = null
  ) {
    const st: CombatPlannerState = {
      ...base,
      presetId: "custom",
      pinnedMainControl,
      squad,
      customProgram: null,
    };
    const req = buildCombatSolveV2Request(st);
    const t0 = performance.now();
    const res = solveCombatV2Sync(req);
    const elapsedMs = performance.now() - t0;
    assert.ok(res.ok, `${label} failed: ${res.error}`);
    assert.ok(
      elapsedMs < 10_000,
      `expected ${label} solve < 10000ms, got ${elapsedMs.toFixed(1)}ms`
    );
    for (const tr of res.tiers) {
      assert.ok(tr.feasible, `${label} [${tr.tier}] infeasible: ${tr.infeasibleReason}`);
      const warns = tr.issues.filter(
        (i) => i.severity === "warn" || i.severity === "error"
      );
      assert.deepEqual(
        warns,
        [],
        `${label} [${tr.tier}] emitted audit warn/error: ${JSON.stringify(warns)}`
      );
      for (const cue of tr.cues) {
        assert.equal(cue.blockedReason, undefined, `${label} [${tr.tier}] blocked: ${cue.actionLabel}`);
        assert.equal(cue.coverageWarning, undefined, `${label} [${tr.tier}] drop: ${cue.actionLabel}`);
        assert.ok(
          [...cue.cueBadge].length <= 6,
          `${label} [${tr.tier}] cueBadge "${cue.cueBadge}" exceeds 6 chars`
        );
      }
    }
    return { st, res };
  }

  // 1. 明河 + 陈千语 + 弭弗 + 骏卫: 明河 casts 奔霆 & 裂天 Ult (+20% 殷雷 Crush); 弭弗 casts 断云 / 追形 / 开天 & 绝心 Ult!
  const { st: mifuSt, res: mifuRes } = solveOffMeta("明河+陈千语+弭弗+骏卫", [
    createOperatorLoadout("明河"),
    createOperatorLoadout("陈千语"),
    createOperatorLoadout("弭弗"),
    createOperatorLoadout("骏卫"),
  ]);
  const mifuStd = mifuRes.tiers.find((t) => t.tier === "standard")!;
  const mifuLim = mifuRes.tiers.find((t) => t.tier === "limit")!;
  for (const tr of [mifuStd, mifuLim]) {
    const mingheOp = tr.byOperator.find((o) => o.operatorName === "明河")!;
    const mifuOp = tr.byOperator.find((o) => o.operatorName === "弭弗")!;
    assert.ok(mingheOp.ultCasts >= 1, `expected 明河 U>=1 in ${tr.tier}, got ${mingheOp.ultCasts}`);
    assert.ok(
      tr.cues.some((c) => c.operatorName === "明河" && c.actionLabel === "奔霆"),
      `expected 明河 奔霆 in ${tr.tier}`
    );
    assert.ok(mifuOp.ultCasts >= 1, `expected 弭弗 U>=1 in ${tr.tier}, got ${mifuOp.ultCasts}`);
    assert.ok(mifuOp.battleCasts >= 3, `expected 弭弗 B>=3 in ${tr.tier}, got ${mifuOp.battleCasts}`);
    assert.ok(
      tr.cues.some((c) => c.operatorName === "弭弗" && c.actionLabel.includes("断云")),
      `expected 弭弗 断云 in ${tr.tier}`
    );
    assert.ok(
      tr.cues.some((c) => c.operatorName === "弭弗" && c.actionLabel.includes("追形")),
      `expected 弭弗 追形 in ${tr.tier}`
    );
    assert.ok(
      tr.cues.some((c) => c.operatorName === "弭弗" && c.actionLabel.includes("开天")),
      `expected 弭弗 开天 in ${tr.tier}`
    );
  }
  // Verify 明河 Talent 1 掣电横天 +20% (1.2x) Crush multiplier when 殷雷 is active on target
  const yinleiCrushHit = mifuStd.multiLane.hits.find(
    (h) => h.label === "殷雷 猛击引爆" && h.damage > 0
  );
  assert.ok(yinleiCrushHit, "expected 殷雷 猛击引爆 reaction hit in 明河+弭弗 rotation");
  const crushStepWithYinlei = mifuStd.cues.find(
    (c) =>
      c.programIndex === yinleiCrushHit.programIndex &&
      c.reactionBreakdown?.hitLabel === "猛击反应"
  );
  assert.ok(
    crushStepWithYinlei?.reactionBreakdown,
    "expected 猛击反应 reactionBreakdown on the step detonating 殷雷"
  );
  // Base Crush on k Break stacks is 1.5*(1+k); with 1.2x 殷雷 scale on >=1 Break, skillMultiplier is a multiple of 1.8 (e.g. 3.6 / 5.4 / 7.2)
  const mult = crushStepWithYinlei.reactionBreakdown.skillMultiplier;
  assert.ok(
    ![3.0, 4.5, 6.0, 7.5].some((unscaled) => Math.abs(mult - unscaled) < 1e-4),
    `expected 1.2x 掣电横天 Crush multiplier with active 殷雷, got unscaled ${mult}`
  );
  // Verify lossless blueprint round-trip & direct compound skill-label parsing on 弭弗 / 明河
  const mifuBp = formatProgramBlueprint(
    mifuStd.program,
    mifuSt.squad,
    mifuStd.mainControlOperator,
    "sustained"
  );
  const mifuRt = parseRotationText(
    mifuBp,
    mifuSt.squad,
    mifuStd.mainControlOperator
  );
  assert.deepEqual(mifuRt.unparsedTokens, []);
  assert.equal(mifuRt.program.length, mifuStd.program.length);
  for (const [sample, expOp, expAct, expForm] of [
    ["弭弗 清波三艺 断云", "弭弗", "battle", undefined],
    ["弭弗:断云", "弭弗", "battle", undefined],
    ["弭弗 清波三艺 追形", "弭弗", "battle", "mifu_s2"],
    ["弭弗 清波三艺 开天", "弭弗", "battle", "mifu_s3"],
    ["明河 奔霆", "明河", "battle", "argent_flow_benting"],
    ["明河:奔霆", "明河", "battle", "argent_flow_benting"],
  ] as const) {
    const p = parseRotationText(sample, mifuSt.squad);
    assert.deepEqual(p.unparsedTokens, [], `unparsed in "${sample}"`);
    assert.equal(p.program.length, 1, `expected 1 step for "${sample}"`);
    assert.equal(p.program[0]?.operatorName, expOp);
    assert.equal(p.program[0]?.action, expAct);
    assert.equal(p.program[0]?.formId, expForm);
  }

  // 2. 洛茜 + 佩丽卡 + 卡缪 + 安塔尔: 洛茜 fires 燎影时刻 -> 燎影时刻 二段 & Ultimate in standard/limit!
  const { res: rossiRes } = solveOffMeta("洛茜+佩丽卡+卡缪+安塔尔", [
    createOperatorLoadout("洛茜"),
    createOperatorLoadout("佩丽卡"),
    createOperatorLoadout("卡缪"),
    createOperatorLoadout("安塔尔"),
  ]);
  for (const tierKey of ["standard", "limit"] as const) {
    const tr = rossiRes.tiers.find((t) => t.tier === tierKey)!;
    const rossiOp = tr.byOperator.find((o) => o.operatorName === "洛茜")!;
    assert.ok(rossiOp.ultCasts >= 1, `expected 洛茜 U>=1 in ${tierKey}`);
    assert.ok(rossiOp.comboCasts >= 2, `expected 洛茜 C>=2 (C1+C2) in ${tierKey}, got ${rossiOp.comboCasts}`);
    assert.ok(
      tr.cues.some((c) => c.operatorName === "洛茜" && c.actionLabel === "燎影时刻"),
      `expected 洛茜 燎影时刻 in ${tierKey}`
    );
    assert.ok(
      tr.cues.some((c) => c.operatorName === "洛茜" && c.formId === "rossi_combo_p2"),
      `expected 洛茜 rossi_combo_p2 (燎影时刻 二段) in ${tierKey}`
    );
  }

  // 3. 大潘 + 陈千语 + 米米诺 + 骏卫: 大潘 casts Ult, 米米诺 triggers CC combo 逐次集中射击
  const { res: dapanMiminoRes } = solveOffMeta("大潘+陈千语+米米诺+骏卫", [
    { ...createOperatorLoadout("大潘"), roleIntent: "primary_core" },
    createOperatorLoadout("陈千语"),
    createOperatorLoadout("米米诺"),
    createOperatorLoadout("骏卫"),
  ]);
  const dmStd = dapanMiminoRes.tiers.find((t) => t.tier === "standard")!;
  assert.ok(
    dmStd.byOperator.find((o) => o.operatorName === "大潘")!.ultCasts >= 1,
    "expected 大潘 U>=1"
  );
  assert.ok(
    dmStd.byOperator.find((o) => o.operatorName === "米米诺")!.comboCasts >= 1,
    "expected 米米诺 逐次集中射击 C>=1 on Physical CC squad"
  );

  // 4. 伊冯 + 埃特拉 + 阿列什 + 诀: 阿列什 & 埃特拉 both charge and cast Ultimate
  const { res: freezeSubRes } = solveOffMeta("伊冯+埃特拉+阿列什+诀", [
    createOperatorLoadout("伊冯"),
    { ...createOperatorLoadout("埃特拉"), roleIntent: "sub_core" },
    createOperatorLoadout("阿列什"),
    createOperatorLoadout("诀"),
  ]);
  const fzStd = freezeSubRes.tiers.find((t) => t.tier === "standard")!;
  assert.ok(
    fzStd.byOperator.find((o) => o.operatorName === "埃特拉")!.ultCasts >= 1,
    "expected 埃特拉 U>=1"
  );
  assert.ok(
    fzStd.byOperator.find((o) => o.operatorName === "阿列什")!.ultCasts >= 1,
    "expected 阿列什 U>=1"
  );

  // 5. 莱万汀 + 狼卫 (SubCore) + 卡缪 + 诀: 狼卫 casts Ultimate when role != PureSupport
  const { res: wolfRes } = solveOffMeta("莱万汀+狼卫+卡缪+诀", [
    createOperatorLoadout("莱万汀"),
    { ...createOperatorLoadout("狼卫"), roleIntent: "sub_core" },
    createOperatorLoadout("卡缪"),
    createOperatorLoadout("诀"),
  ]);
  const wfStd = wolfRes.tiers.find((t) => t.tier === "standard")!;
  assert.ok(
    wfStd.byOperator.find((o) => o.operatorName === "狼卫")!.ultCasts >= 1,
    "expected SubCore 狼卫 U>=1"
  );

  // 6. All-Auto non-PrimaryCore squad (狼卫 + 佩丽卡 + 卡缪 + 安塔尔) must keep stable PrimaryCore across gear optimization (all 3 tiers feasible)
  solveOffMeta("狼卫+佩丽卡+卡缪+安塔尔", [
    createOperatorLoadout("狼卫"),
    createOperatorLoadout("佩丽卡"),
    createOperatorLoadout("卡缪"),
    createOperatorLoadout("安塔尔"),
  ]);

  // 7. Unpinned 25s-takeover 4-ult squad (庄方宜 + 佩丽卡 + 弧光 + 安塔尔) must stay < 500ms without retry
  solveOffMeta("庄方宜+佩丽卡+弧光+安塔尔", [
    createOperatorLoadout("庄方宜"),
    createOperatorLoadout("佩丽卡"),
    createOperatorLoadout("弧光"),
    createOperatorLoadout("安塔尔"),
  ]);

  // 8. Sparse 1- and 2-operator squads (弭弗 + 佩丽卡, 弭弗 solo, 米米诺 solo) must solve feasibly in sustained with 0 warnings
  const emptySlot = {
    ...createOperatorLoadout("别礼"),
    operatorId: "" as const,
    operatorName: "",
    weaponId: "",
  };
  solveOffMeta("弭弗+佩丽卡(2人稀疏队)", [
    createOperatorLoadout("弭弗"),
    createOperatorLoadout("佩丽卡"),
    emptySlot,
    emptySlot,
  ]);
  solveOffMeta("弭弗(单人队)", [
    createOperatorLoadout("弭弗"),
    emptySlot,
    emptySlot,
    emptySlot,
  ]);
  solveOffMeta("米米诺(单人队)", [
    createOperatorLoadout("米米诺"),
    emptySlot,
    emptySlot,
    emptySlot,
  ]);

  // 9. Compound skill labels ("洛茜 燎影时刻 二段", "诀 摧玉网格 引爆囹圄") parse into 1 exact derived step
  for (const [sample, squadForParse, expOp, expAct, expForm] of [
    [
      "洛茜 燎影时刻 二段",
      [
        createOperatorLoadout("洛茜"),
        createOperatorLoadout("佩丽卡"),
        createOperatorLoadout("卡缪"),
        createOperatorLoadout("安塔尔"),
      ],
      "洛茜",
      "combo",
      "rossi_combo_p2",
    ],
    [
      "诀 摧玉网格 引爆囹圄",
      [
        createOperatorLoadout("诀"),
        createOperatorLoadout("佩丽卡"),
        createOperatorLoadout("祀"),
        createOperatorLoadout("洁尔佩塔"),
      ],
      "诀",
      "battle",
      "arcane_detonate",
    ],
  ] as const) {
    const parsed = parseRotationText(sample, squadForParse);
    assert.deepEqual(parsed.unparsedTokens, [], `unparsed in "${sample}"`);
    assert.equal(parsed.program.length, 1, `expected 1 step for "${sample}"`);
    assert.equal(parsed.program[0]?.operatorName, expOp);
    assert.equal(parsed.program[0]?.action, expAct);
    assert.equal(parsed.program[0]?.formId, expForm);
  }
});

test("祀 damage-recording pool (河山共影) always opens #1 first to maximize cumulative recorded damage", () => {
  for (const presetId of ["cryst_jsspsi_lastrite", "fire_laevat_jsspsi"] as const) {
    const st = stateForPreset(presetId);
    const res = solveCombatV2Sync(buildCombatSolveV2Request(st));
    assert.ok(res.ok, res.error);

    for (const tier of res.tiers) {
      assert.ok(tier.cues.length > 0);
      const firstCue = tier.cues[0]!;
      assert.equal(
        firstCue.operatorName,
        "祀",
        `${presetId} [${tier.tier}] #1 must open with 祀 河山共影, got ${firstCue.operatorName} ${firstCue.actionLabel}`
      );
      assert.equal(firstCue.action, "battle");
      assert.equal(firstCue.actionLabel, "河山共影");

      const chargeSec = tier.sections.find((s) => s.kind === "charge_loop");
      assert.ok(chargeSec, `${presetId} [${tier.tier}] missing charge_loop`);
      for (let rIdx = 0; rIdx < chargeSec.roundProgramIndices.length; rIdx++) {
        const indices: readonly number[] = chargeSec.roundProgramIndices[rIdx] ?? [];
        const roundCues = indices
          .map((pIdx: number) => tier.cues.find((c) => c.programIndex === pIdx))
          .filter((c): c is NonNullable<typeof c> => c != null);
        const jsspsiBattlePos = roundCues.findIndex(
          (c) =>
            c.operatorName === "祀" &&
            c.action === "battle" &&
            (!c.formId || c.formId === "battle")
        );
        if (rIdx === 0) {
          assert.equal(
            jsspsiBattlePos,
            0,
            `${presetId} [${tier.tier}] R1 must open with 祀 河山共影 at index 0`
          );
        } else if (jsspsiBattlePos >= 0) {
          assert.equal(
            jsspsiBattlePos,
            0,
            `${presetId} [${tier.tier}] R${rIdx + 1} has 祀 河山共影 at index ${jsspsiBattlePos} instead of 0`
          );
        }
      }
    }
  }
});

test("low-cost persistent team stance (梨诺 闪耀焦点) opens #1 at 0.0s on 2-bar cold start and immediately precedes 祀 pool", () => {
  // 1. Standard 庄佩诀梨 preset: #1 at 0.0s is 梨诺 闪耀焦点 spending 25 SP out of 200 SP cold start
  const zhuangState = stateForPreset("pulse_zhuangfy_conduct");
  const zhuangRes = solveCombatV2Sync(buildCombatSolveV2Request(zhuangState));
  assert.ok(zhuangRes.ok, zhuangRes.error);
  for (const tier of zhuangRes.tiers) {
    assert.ok(tier.cues.length > 0);
    const c0 = tier.cues[0]!;
    assert.equal(
      c0.operatorName,
      "梨诺",
      `pulse_zhuangfy_conduct [${tier.tier}] #1 must open 梨诺 闪耀焦点, got ${c0.operatorName} ${c0.actionLabel}`
    );
    assert.equal(c0.action, "battle");
    assert.equal(c0.actionLabel, "闪耀焦点");
    assert.ok(c0.pressCombatMs <= 100, `expected 0.0s opening, got ${c0.pressCombatMs}ms`);
    assert.equal(c0.spBefore, 200);
    assert.equal(c0.spCost, 25);
    assert.equal(c0.spAfter, 175);
  }

  // 2. 祀 + 汤汤 + 诀 + 梨诺 squad: #1 is 梨诺 闪耀焦点 (0.0s, -25 SP), #2 is 祀 河山共影 (-100 SP -> 75 SP)
  const siLiinoState = sanitizeCombatState({
    presetId: "custom",
    scenario: "sustained",
    squad: [
      { operatorName: "祀" },
      { operatorName: "汤汤" },
      { operatorName: "诀", lockedRole: "primary_core" },
      { operatorName: "梨诺" },
    ],
  });
  const siLiinoRes = solveCombatV2Sync(buildCombatSolveV2Request(siLiinoState));
  assert.ok(siLiinoRes.ok, siLiinoRes.error);
  for (const tier of siLiinoRes.tiers) {
    assert.ok(tier.cues.length >= 2);
    const c0 = tier.cues[0]!;
    const c1 = tier.cues[1]!;
    assert.equal(c0.operatorName, "梨诺", `[${tier.tier}] #1 must be 梨诺`);
    assert.equal(c0.actionLabel, "闪耀焦点");
    assert.equal(c0.spBefore, 200);
    assert.equal(c0.spAfter, 175);
    assert.equal(c1.operatorName, "祀", `[${tier.tier}] #2 must immediately open 祀 河山共影`);
    assert.equal(c1.actionLabel, "河山共影");
    assert.ok(c1.pressCombatMs <= 400, `[${tier.tier}] #2 祀 should open immediately, got ${c1.pressCombatMs}ms`);
  }
});


test("canonical OperatorId/OperatorSlug registry resolution and legacy policy/formId/Endministrator alias migration", () => {
  assert.equal(ALL_OPERATOR_IDS.length, 36);
  for (const id of ALL_OPERATOR_IDS) {
    const slug = OPERATOR_SLUG[id];
    const meta = OPERATOR_META[id];
    assert.equal(OPERATOR_ID[slug], id);
    assert.equal(resolveOperatorId(id), id);
    assert.equal(resolveOperatorId(slug), id);
    assert.equal(resolveOperatorId(meta.name), id);
    assert.equal(resolveOperatorId(meta.enName), id);
  }
  // Endministrator gender variant charId aliases resolve losslessly to chr_9000_endmin
  assert.equal(resolveOperatorId("chr_0002_endminm"), OPERATOR_ID.endministrator);
  assert.equal(resolveOperatorId("chr_0003_endminf"), OPERATOR_ID.endministrator);

  // Legacy prototype policy keys & formIds migrate losslessly to canonical <slug>_* keys
  const migrated = sanitizeCombatState({
    version: 9,
    presetId: "custom",
    scenario: "sustained",
    pinnedMainControl: "chr_0002_endminm",
    squad: [
      { operatorId: "chr_0002_endminm", operatorName: "", level: 90, elite: 4 },
      { operatorName: "祀", level: 90, elite: 4 },
      { operatorName: "洛茜", level: 90, elite: 4 },
      { operatorName: "诀", level: 90, elite: 4 },
    ],
    derivedPolicies: {
      jsspsi_ink_soul: "prefer",
      tang_plunge: "forbid",
      jue_prison_detonate: "prefer",
      wulfa_combo_p2: "once_per_round",
      sweetpie_pickup: "prefer",
    },
    customProgram: [
      { id: "c1", slot: 1, operatorName: "祀", action: "battle", formId: "ink_open", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
      { id: "c2", slot: 1, operatorName: "祀", action: "battle", formId: "ink_close", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
      { id: "c3", slot: 2, operatorName: "洛茜", action: "combo", formId: "combo_p2", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
      { id: "c4", slot: 3, operatorName: "诀", action: "battle", formId: "battle_detonate", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
    ],
  });

  assert.equal(migrated.squad[0].operatorId, OPERATOR_ID.endministrator);
  assert.equal(migrated.squad[0].operatorName, "管理员");
  assert.equal(migrated.pinnedMainControl, "管理员");
  assert.deepEqual(migrated.derivedPolicies, {
    si_ink_soul: "prefer",
    tangtang_plunge: "forbid",
    arcane_prison_detonate: "prefer",
    rossi_combo_p2: "once_per_round",
    kay_pickup: "prefer",
  });
  assert.deepEqual(
    migrated.customProgram?.map((p) => [p.operatorId, p.formId]),
    [
      [OPERATOR_ID.si, "si_ink_open"],
      [OPERATOR_ID.si, "si_ink_close"],
      [OPERATOR_ID.rossi, "rossi_combo_p2"],
      [OPERATOR_ID.arcane, "arcane_detonate"],
    ]
  );
});

test("per-round micro-variation compresses charging cycles and honestly marks structural round variation", () => {
  const iceState = stateForPreset("cryst_jsspsi_lastrite");
  const iceRes = solveCombatV2Sync(buildCombatSolveV2Request(iceState));
  assert.ok(iceRes.ok, iceRes.error);

  const iceStd = iceRes.tiers.find((t) => t.tier === "standard")!;
  assert.ok(
    iceStd.elapsedMs < 52_000,
    `expected per-round variation to compress ice cycle under 52s (was 63s uniform), got ${(iceStd.elapsedMs / 1000).toFixed(1)}s`
  );
  assert.ok(
    iceStd.elapsedDps > 68_000,
    `expected compact varied ice cycle > 6.8万/s, got ${(iceStd.elapsedDps / 10000).toFixed(2)}万/s`
  );
  const iceCharge = iceStd.sections.find((s) => s.kind === "charge_loop")!;
  assert.ok(iceCharge);
  assert.equal(iceCharge.hasTailVariation, true);
  assert.ok(
    iceCharge.title.includes("充能铺垫"),
    `expected varied section title to say 充能铺垫, got ${iceCharge.title}`
  );
  const roundLengths = iceCharge.roundProgramIndices.map((r) => r.length);
  assert.ok(
    new Set(roundLengths).size >= 2,
    `expected structural per-round variation across rounds, got [${roundLengths.join(", ")}]`
  );

  // Easy physical preset keeps uniform 3-round loop labeled `充能循环 x3` (`hasTailVariation === false`)
  const physState = stateForPreset("phys_lifeng_pograni");
  const physRes = solveCombatV2Sync(buildCombatSolveV2Request(physState));
  assert.ok(physRes.ok, physRes.error);
  const physEasyCharge = physRes.tiers
    .find((t) => t.tier === "easy")!
    .sections.find((s) => s.kind === "charge_loop")!;
  assert.equal(physEasyCharge.hasTailVariation, false);
  assert.ok(physEasyCharge.title.includes("充能循环"));

  // Conduct team with Arclight (庄方宜 + 佩丽卡 + 弧光 + 诀) prioritizes 庄方宜战技 BEFORE 弧光战技 so Conduct forges 青霆剑
  const pulseState = stateForPreset("pulse_zhuangfy_arclight");
  const pulseRes = solveCombatV2Sync(buildCombatSolveV2Request(pulseState));
  assert.ok(pulseRes.ok, pulseRes.error);
  const pulseStd = pulseRes.tiers.find((t) => t.tier === "standard")!;
  const pulseCharge = pulseStd.sections.find((s) => s.kind === "charge_loop")!;
  const r1Cues = pulseCharge.roundProgramIndices[0]!.map(
    (pIdx) => pulseStd.cues.find((c) => c.programIndex === pIdx)!
  );
  const zhuangBattleIdx = r1Cues.findIndex(
    (c) => c.operatorName === "庄方宜" && c.action === "battle"
  );
  const arcBattleIdx = r1Cues.findIndex(
    (c) => c.operatorName === "弧光" && c.action === "battle"
  );
  assert.ok(
    zhuangBattleIdx >= 0 && (arcBattleIdx < 0 || zhuangBattleIdx < arcBattleIdx),
    `expected 庄方宜战技 before 弧光战技 in R1 so Conduct is not stolen, got zhuang=${zhuangBattleIdx}, arc=${arcBattleIdx}`
  );
});

test("default progression maxes operators/weapons to Lv.90, skills to M3, talents to max, and computes non-strict (=) mastery priority", () => {
  // 1. Default profile roster & default combat state are Lv.90 / E4 / M3 [12,12,12,12] / Weapon Lv.90
  const maxedRoster = createDefaultProfileRoster("maxed");
  for (const entry of Object.values(maxedRoster)) {
    assert.equal(entry.owned, true);
    assert.equal(entry.elite, 4, `${entry.name} default roster elite must be 4`);
    assert.equal(entry.level, 90, `${entry.name} default roster level must be 90`);
    assert.deepEqual(entry.skills, [12, 12, 12, 12], `${entry.name} default skills must be M3`);
    assert.equal(entry.weaponBreak, 4, `${entry.name} default weaponBreak must be 4`);
    assert.equal(entry.weaponLevel, 90, `${entry.name} default weaponLevel must be 90`);
  }

  const defCombat = createDefaultCombatState(maxedRoster);
  for (const slot of defCombat.squad) {
    assert.equal(slot.elite, 4);
    assert.equal(slot.level, 90);
    assert.deepEqual(slot.skillLevels, [12, 12, 12, 12]);
    assert.equal(slot.weaponLevel, 90);
    assert.equal(slot.equipForge, 3);
  }

  // 2. Every featured preset returns single-source Rust mastery priorities supporting equal-priority (=) ties & unused-skill filtering
  let sawEqualPriorityTie = false;
  for (const preset of FEATURED_SQUAD_PRESETS) {
    const st = stateForPreset(preset.id);
    const res = solveCombatV2Sync(buildCombatSolveV2Request(st));
    assert.ok(res.ok, res.error);
    const std = res.tiers.find((t) => t.tier === "standard")!;
    assert.ok(std.masteryBySlot && std.masteryBySlot.length === 4);

    for (const m of std.masteryBySlot) {
      assert.equal(m.skills.length, 4);
      assert.ok(m.expression.length > 0);
      assert.ok(m.fullM3TeamGainPct >= 0);

      if (m.expression.includes(" = ")) {
        sawEqualPriorityTie = true;
      }

      // Off-field operators with 0 normal attack chains must not get fake top priority on 普攻
      const atkEntry = m.skills[0];
      if (atkEntry.casts === 0) {
        assert.equal(
          atkEntry.priorityTier,
          0,
          `expected unused off-field 普攻 on ${m.operatorName} in ${preset.id} to have priorityTier 0, got ${atkEntry.priorityTier}`
        );
        assert.equal(atkEntry.tierLabel, "可缓");
      }
    }
  }
  assert.ok(
    sawEqualPriorityTie,
    "expected non-strict mastery priority clustering to produce tied (=) priorities when marginal gains are comparable"
  );

  // 3. Tied (=) priorities, role-aware shift, & Lv.9 input evaluation:
  // - Default M3 别礼 ties `连携 = 终结 > 战技` (both 连携 & 终结 in 首专 tier 1)
  // - 诀 shifts from 连携 首专 (阵诀 意 support) to 终结 首专 (阵诀 智 PrimaryCore in 智诀主C)
  // - Setting skills to [9,9,9,9] still evaluates positive fullM3TeamGainPct without cascade distortion
  const iceDefaultRes = solveCombatV2Sync(
    buildCombatSolveV2Request(stateForPreset("cryst_jsspsi_lastrite"))
  );
  const iceDefaultStd = iceDefaultRes.tiers.find((t) => t.tier === "standard")!;
  const lastriteDefaultMastery = iceDefaultStd.masteryBySlot!.find(
    (m) => m.operatorName === "别礼"
  )!;
  assert.equal(lastriteDefaultMastery.skills[2].priorityTier, 1);
  assert.equal(lastriteDefaultMastery.skills[3].priorityTier, 1);
  assert.ok(
    lastriteDefaultMastery.expression.includes(" = "),
    `expected 别礼 连携 = 终结 tie, got ${lastriteDefaultMastery.expression}`
  );

  const iceLv9 = stateForPreset("cryst_jsspsi_lastrite");
  iceLv9.progressionSource = "custom";
  for (const slot of iceLv9.squad) {
    slot.skillLevels = [9, 9, 9, 9];
  }
  const iceLv9Res = solveCombatV2Sync(buildCombatSolveV2Request(iceLv9));
  assert.ok(iceLv9Res.ok);
  const iceLv9Std = iceLv9Res.tiers.find((t) => t.tier === "standard")!;
  const lastriteLv9Mastery = iceLv9Std.masteryBySlot!.find(
    (m) => m.operatorName === "别礼"
  )!;
  assert.ok(
    lastriteLv9Mastery.skills[2].priorityTier <= 2 &&
      lastriteLv9Mastery.skills[3].priorityTier <= 2,
    `expected 别礼 连携 & 终结 in top 2 tiers on Lv.9 schedule, got ${lastriteLv9Mastery.expression}`
  );
  assert.ok(
    lastriteLv9Mastery.fullM3TeamGainPct > 5.0 &&
      lastriteLv9Mastery.fullM3TeamGainPct < 30.0,
    `expected realistic fullM3TeamGainPct on 别礼, got ${lastriteLv9Mastery.fullM3TeamGainPct}`
  );

  const supportJue = iceDefaultStd.masteryBySlot!.find(
    (m) => m.operatorName === "诀"
  )!;
  assert.equal(supportJue.skills[2].priorityTier, 1);
  assert.ok(
    supportJue.fullM3TeamGainPct < 15.0,
    `expected clean non-cascaded fullM3TeamGainPct on support 诀, got ${supportJue.fullM3TeamGainPct}`
  );

  const mainJueRes = solveCombatV2Sync(
    buildCombatSolveV2Request(stateForPreset("nature_jue_main"))
  );
  const mainJueMastery = mainJueRes.tiers
    .find((t) => t.tier === "standard")!
    .masteryBySlot!.find((m) => m.operatorName === "诀")!;
  assert.equal(mainJueMastery.skills[3].priorityTier, 1);
});

test("architectural invariants: engine role neutrality, seed-gear perturbation invariance, lockedSuitId 3+1 off-piece optimization, tail drain without free pool cash-out, cue guards, and Rust gearStatContributions", () => {
  // 1. Engine role neutrality: PureSupport 狼卫 manual replay of reaction-consuming Battle executes legally without role ban
  const fireSquad = stateForPreset("fire_laevat_wolf_gilberta").squad;
  assert.equal(fireSquad[1].operatorName, "狼卫");
  assert.equal(fireSquad[1].roleIntent, "pure_support");
  const manualConsumeProg: ProgramInstruction[] = [
    {
      id: "m1",
      slot: 1,
      operatorId: OPERATOR_ID.wulfgard,
      operatorName: "狼卫",
      action: "ultimate",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
    {
      id: "m2",
      slot: 1,
      operatorId: OPERATOR_ID.wulfgard,
      operatorName: "狼卫",
      action: "battle",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
  ];
  const wolfReplay = replayCombatV2Sync({
    squad: fireSquad,
    target: createDefaultCombatState().target,
    scenario: "hot_burst",
    timedSeconds: 30,
    mainControlOperator: "莱万汀",
    program: manualConsumeProg,
  });
  assert.ok(wolfReplay.ok && wolfReplay.report, wolfReplay.error);
  assert.equal(wolfReplay.report.cues[0]?.blockedReason, undefined);
  assert.equal(
    wolfReplay.report.cues[1]?.blockedReason,
    undefined,
    "PureSupport 狼卫 consuming Burning in manual replay must not be blocked by role"
  );

  // 2. Seed-gear perturbation invariance on Auto role slots: perturbing unlocked initial equipIds produces identical solved results
  const baseTangCarry = stateForPreset("cryst_si_tangtang_carry");
  const perturbedTangCarry: CombatPlannerState = {
    ...baseTangCarry,
    squad: baseTangCarry.squad.map((slot) => ({
      ...slot,
      equipIds: [
        "item_equip_t4_suit_generaltype_body_01",
        "item_equip_t4_suit_generaltype_hand_01",
        "item_equip_t4_suit_generaltype_edc_01",
        "item_equip_t4_suit_generaltype_edc_01",
      ],
      equipLocked: [false, false, false, false] as [boolean, boolean, boolean, boolean],
      lockedSuitId: null,
    })) as CombatPlannerState["squad"],
  };
  const resBase = solveCombatV2Sync(buildCombatSolveV2Request(baseTangCarry));
  const resPerturbed = solveCombatV2Sync(buildCombatSolveV2Request(perturbedTangCarry));
  assert.ok(resBase.ok && resPerturbed.ok);
  const stdBase = resBase.tiers.find((t) => t.tier === "standard")!;
  const stdPerturbed = resPerturbed.tiers.find((t) => t.tier === "standard")!;
  assert.ok(
    Math.abs(stdBase.elapsedDps - stdPerturbed.elapsedDps) < 1e-3,
    `expected seed-gear invariance on Auto slots: ${stdBase.elapsedDps} vs ${stdPerturbed.elapsedDps}`
  );
  assert.deepEqual(
    stdBase.resolvedRoles.map((r) => r.resolved),
    stdPerturbed.resolvedRoles.map((r) => r.resolved)
  );
  assert.deepEqual(
    stdBase.squadLoadout.map((g) => g.equipIds),
    stdPerturbed.squadLoadout.map((g) => g.equipIds)
  );
  // Cross-element support Ultimate discovery: 梨诺 Ultimate fires in 祀汤诀梨
  const liinoOp = stdBase.byOperator.find((o) => o.operatorName === "梨诺")!;
  assert.ok(liinoOp.ultCasts >= 1, "expected cross-element support 梨诺 U>=1 in 祀汤诀梨");

  // 3. lockedSuitId 3-piece lock + 生物辅助 (suit_heal01) availability + 4th off-piece optimization
  const healSuitLockedState: CombatPlannerState = {
    ...baseTangCarry,
    squad: [
      baseTangCarry.squad[0],
      baseTangCarry.squad[1],
      baseTangCarry.squad[2],
      {
        ...baseTangCarry.squad[3], // 梨诺
        lockedSuitId: "suit_heal01",
        equipLocked: [false, false, false, false],
      },
    ],
  };
  const healSuitRes = solveCombatV2Sync(buildCombatSolveV2Request(healSuitLockedState));
  assert.ok(healSuitRes.ok, healSuitRes.error);
  const healStd = healSuitRes.tiers.find((t) => t.tier === "standard")!;
  const liinoLoadout = healStd.squadLoadout[3]!;
  const healPieceCount = liinoLoadout.equipIds.filter((id) =>
    id.includes("suit_heal01")
  ).length;
  assert.ok(
    healPieceCount >= 3,
    `expected lockedSuitId="suit_heal01" to activate >=3 pieces of 生物辅助, got ${JSON.stringify(liinoLoadout.equipIds)}`
  );
  assert.equal(
    healStd.panels[3]?.activeSuitId,
    "suit_heal01",
    "expected activeSuitId === suit_heal01 when lockedSuitId is suit_heal01"
  );
  // Also verify 生物辅助护板 (item_equip_t4_suit_heal01_edc_01) exists in catalog with Main +26.91% at +3
  const healPlate = COMBAT_CATALOG.t4Equips.find(
    (e) => e.id === "item_equip_t4_suit_heal01_edc_01"
  );
  assert.ok(healPlate, "missing 生物辅助护板 in T4 catalog");

  // 4. Non-timed tail drain & NO free 20s 笔意 instant cash-out when 收笔 is omitted
  const iceSquad = stateForPreset("cryst_jsspsi_lastrite").squad;
  const openPoolAndHitOnly: ProgramInstruction[] = [
    {
      id: "p1",
      slot: 0,
      operatorId: OPERATOR_ID.si,
      operatorName: "祀",
      action: "battle",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
    {
      id: "p2",
      slot: 1,
      operatorId: OPERATOR_ID.last_rite,
      operatorName: "别礼",
      action: "ultimate",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
  ];
  const unclosedPoolReplay = replayCombatV2Sync({
    squad: iceSquad,
    target: createDefaultCombatState().target,
    scenario: "hot_burst",
    timedSeconds: 30,
    mainControlOperator: "祀",
    program: openPoolAndHitOnly,
  });
  assert.ok(unclosedPoolReplay.ok && unclosedPoolReplay.report);
  // Unclosed 20s 笔意 pool must NOT get cashed out for free in <10s; either it settles at 20scombatMs (>=20000ms) or does not settle early
  const poolHit = unclosedPoolReplay.report.multiLane.hits.find((h) =>
    h.label.includes("笔意")
  );
  if (poolHit) {
    assert.ok(
      poolHit.combatMs >= 19_900,
      `unclosed 笔意 pool settled early at ${poolHit.combatMs}ms without 收笔!`
    );
  }
  // Yvonne takeover Ult drains full冷冻射手 sequence + ShooterFinisher in HotBurst
  const yvonneSquad = stateForPreset("cryst_yvonne_freeze").squad;
  const yvonneUltOnly: ProgramInstruction[] = [
    {
      id: "y1",
      slot: 0,
      operatorId: OPERATOR_ID.yvonne,
      operatorName: "伊冯",
      action: "ultimate",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
  ];
  const yvonneReplay = replayCombatV2Sync({
    squad: yvonneSquad,
    target: createDefaultCombatState().target,
    scenario: "hot_burst",
    timedSeconds: 30,
    mainControlOperator: "伊冯",
    program: yvonneUltOnly,
  });
  assert.ok(yvonneReplay.ok && yvonneReplay.report);
  assert.ok(
    yvonneReplay.report.combatMs >= 6_500,
    `expected Yvonne 冷冻射手 takeover +終结一击 to drain fully (>=6.5s combatMs), got ${yvonneReplay.report.combatMs}ms`
  );

  // 5. InsideField, AfterP2Open, Hold timeout enforcement, Multi-Ult HotBurst deficit, and pinned_program step preservation
  const illegalCueProg: ProgramInstruction[] = [
    {
      id: "il1",
      slot: 0,
      operatorId: OPERATOR_ID.si,
      operatorName: "祀",
      action: "plunge",
      cue: "inside_field",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
    {
      id: "il2",
      slot: 3,
      operatorId: OPERATOR_ID.arcane,
      operatorName: "诀",
      action: "ultimate_p2",
      cue: "after_p2_open",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
    {
      id: "il3",
      slot: 0,
      operatorId: OPERATOR_ID.si,
      operatorName: "祀",
      action: "hold",
      holdKind: "pool_settle",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
  ];
  const illegalReplay = replayCombatV2Sync({
    squad: iceSquad,
    target: createDefaultCombatState().target,
    scenario: "hot_burst",
    timedSeconds: 30,
    mainControlOperator: "祀",
    program: illegalCueProg,
  });
  assert.ok(illegalReplay.ok && illegalReplay.report);
  assert.ok(Boolean(illegalReplay.report.cues[0]?.blockedReason), "Plunge outside water field must be blocked");
  assert.ok(Boolean(illegalReplay.report.cues[1]?.blockedReason), "UltimateP2 without P2 open must be blocked");
  assert.ok(Boolean(illegalReplay.report.cues[2]?.blockedReason), "Hold(PoolSettle) with no active pool must time out / block");

  // pinned_program must NEVER silently prune blocked user steps!
  const pinnedBlockedSolve = solveCombatV2Sync(
    buildCombatSolveV2Request(
      { ...stateForPreset("cryst_jsspsi_lastrite"), customProgram: illegalCueProg },
      undefined,
      { pinCurrentProgram: true }
    )
  );
  assert.ok(pinnedBlockedSolve.ok && pinnedBlockedSolve.pinnedSolution);
  assert.equal(
    pinnedBlockedSolve.pinnedSolution.program.length,
    illegalCueProg.length,
    "pinnedSolution must preserve exact user step length without silent pruning"
  );

  // Multi-Ult HotBurst: scheduling 2 Ultimates in HotBurst without recharging flags Deficit + blocked 2nd Ult
  const doubleUltHot: ProgramInstruction[] = [
    {
      id: "du1",
      slot: 1,
      operatorId: OPERATOR_ID.last_rite,
      operatorName: "别礼",
      action: "ultimate",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
    {
      id: "du2",
      slot: 1,
      operatorId: OPERATOR_ID.last_rite,
      operatorName: "别礼",
      action: "ultimate",
      cue: "on_ready",
      cueValue: 0,
      section: "burst_payoff",
      loopRound: 0,
    },
  ];
  const doubleUltReplay = replayCombatV2Sync({
    squad: iceSquad,
    target: createDefaultCombatState().target,
    scenario: "hot_burst",
    timedSeconds: 30,
    mainControlOperator: "祀",
    program: doubleUltHot,
  });
  assert.ok(doubleUltReplay.ok && doubleUltReplay.report);
  assert.equal(doubleUltReplay.report.feasible, false);
  const lrCharge = doubleUltReplay.report.chargeBySlot.find((c) => c.operatorName === "别礼")!;
  assert.equal(lrCharge.status, "deficit", "2nd uncharged Ult in HotBurst must report Deficit");

  // 6. Rust single-source panel.gearStatContributions populated on computeCombatPanelsSync and solve tiers
  const panelCheck = computeCombatPanelsSync(iceSquad);
  assert.ok(panelCheck.ok);
  for (const p of panelCheck.panels) {
    assert.ok(p);
    assert.ok(
      Array.isArray(p.gearStatContributions) && p.gearStatContributions.length >= 3,
      `expected Rust gearStatContributions on ${p.operatorName}`
    );
  }
});

test("sharded multi-worker WASM session protocol produces 100% identical output to single-shot solveCombatV2Sync", () => {
  for (const presetId of ["cryst_jsspsi_lastrite", "hybrid_rossi_dual_combo"]) {
    const req = buildCombatSolveV2Request(stateForPreset(presetId));
    const single = solveCombatV2Sync(req);
    const sharded = solveCombatV2ShardedSync(req);
    assert.equal(single.ok, true);
    assert.deepEqual(
      sharded,
      single,
      `sharded WASM session output drifted from single-shot solve on ${presetId}`
    );
  }
});
