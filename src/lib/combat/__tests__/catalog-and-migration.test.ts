import { describe, expect, it } from "vitest";
import {
  buildEfkitArchive,
  loadInitialSnapshot,
  parseImportedArchiveOrWorkspace,
} from "../../account-store";
import { createDefaultProfileRoster } from "../../profile";
import {
  ACTIVE_T4_SUITS,
  ALL_OPERATOR_IDS,
  areTierSolutionsIdentical,
  buildCombatSolveV2Request,
  COMBAT_CATALOG,
  COMBAT_SQUAD_PRESETS,
  computeCombatPanelsSync,
  createDefaultCombatState,
  createOperatorLoadout,
  FEATURED_SQUAD_PRESETS,
  formatProgramBlueprint,
  getTierAvailability,
  interpolateGameDesc,
  OPERATOR_ID,
  OPERATOR_META,
  OPERATOR_SLUG,
  parseRotationText,
  resolveOperatorId,
  sanitizeCombatState,
  sanitizeTargetCount,
  syncLoadoutFromRoster,
  type TierSolutionReport,
} from "../index";
import { stateForPreset } from "./test-helpers";

describe("catalog, panels, and migrations", () => {
  it("computes exact panels, tactical stances, and gearStatContributions for all 36 operators", () => {
    const allNames = Object.keys(COMBAT_CATALOG.operators);
    expect(allNames.length).toBe(36);
    const panelSummary: Array<{
      id: string;
      name: string;
      panelAtk: number;
      activeStance: string | null;
      activeSuitId: string | null;
      ultChargeEffPct: number;
      critRatePct: number;
    }> = [];

    for (let i = 0; i < allNames.length; i += 4) {
      const chunk = [0, 1, 2, 3].map((k) =>
        createOperatorLoadout(allNames[(i + k) % allNames.length])
      );
      const res = computeCombatPanelsSync(chunk);
      expect(res.ok, res.error).toBe(true);
      expect(res.panels.length).toBe(4);
      for (let k = 0; k < 4; k++) {
        const p = res.panels[k]!;
        expect(p, `missing panel for ${chunk[k].operatorName}`).toBeTruthy();
        expect(p.panelAtk).toBeGreaterThan(400);
        expect(p.ultChargeEff).toBeGreaterThanOrEqual(0.999);
        expect(p.baseHp).toBeGreaterThanOrEqual(4000);
        expect(p.hp).toBeGreaterThanOrEqual(p.baseHp + p.strVal * 5);
        expect(p.equipDef).toBeGreaterThan(80);
        expect(p.def).toBeGreaterThanOrEqual(p.equipDef);
        expect(p.baseAttrs.length).toBe(4);
        expect(p.physRes).toBeGreaterThan(0);
        expect(p.physRes).toBeLessThanOrEqual(0.9);
        expect(p.spellRes).toBeGreaterThan(0);
        expect(p.spellRes).toBeLessThanOrEqual(0.9);
        expect(p.healTakenBonus).toBeGreaterThan(0);
        expect(Array.isArray(p.gearStatContributions)).toBe(true);
        expect(p.gearStatContributions!.length).toBeGreaterThanOrEqual(3);
        panelSummary.push({
          id: p.operatorId,
          name: p.operatorName,
          panelAtk: Math.round(p.panelAtk),
          activeStance: p.activeStance ?? null,
          activeSuitId: p.activeSuitId ?? null,
          ultChargeEffPct: Number((p.ultChargeEff * 100).toFixed(1)),
          critRatePct: Number((p.critRate * 100).toFixed(1)),
        });
      }
    }
    panelSummary.sort((a, b) => a.id.localeCompare(b.id));
    expect(panelSummary).toMatchSnapshot("all-36-operator-panels");

    for (const eq of COMBAT_CATALOG.t4Equips) {
      expect(eq.baseDef ?? 0, `expected non-zero baseDef for ${eq.name}`).toBeGreaterThan(0);
    }
    const sword6 = COMBAT_CATALOG.weapons["wpn_sword_0006"]!;
    const rank4Desc = interpolateGameDesc(
      sword6.skills[2]?.rawDesc,
      sword6.skills[2]?.ranks[3],
      sword6.skills[2]?.desc
    );
    expect(rank4Desc).toContain("25.6%");
    expect(rank4Desc).toContain("120.0%");

    const icePanels = computeCombatPanelsSync(stateForPreset("cryst_jsspsi_lastrite").squad);
    expect(icePanels.panels[3]?.activeStance).toBe("阵诀 意");

    const jueMainPanels = computeCombatPanelsSync(stateForPreset("nature_jue_main").squad);
    expect(jueMainPanels.panels[0]?.activeStance).toBe("阵诀 智");

    const jetPanels = computeCombatPanelsSync(stateForPreset("nature_jet_offmeta").squad);
    const kayRole = jetPanels.resolvedRoles.find((r) => r.operatorName === "小刻");
    expect(kayRole?.resolved).toBe("sub_core");
  });

  it("defaults profile roster and combat state to Lv.90 / E4 / M3 / weapon Lv.90", () => {
    const maxedRoster = createDefaultProfileRoster("maxed");
    for (const entry of Object.values(maxedRoster)) {
      expect(entry.owned).toBe(true);
      expect(entry.elite).toBe(4);
      expect(entry.level).toBe(90);
      expect(entry.skills).toEqual([12, 12, 12, 12]);
      expect(entry.weaponBreak).toBe(4);
      expect(entry.weaponLevel).toBe(90);
    }
    const defCombat = createDefaultCombatState(maxedRoster);
    for (const slot of defCombat.squad) {
      expect(slot.elite).toBe(4);
      expect(slot.level).toBe(90);
      expect(slot.skillLevels).toEqual([12, 12, 12, 12]);
      expect(slot.weaponLevel).toBe(90);
      expect(slot.equipForge).toBe(3);
    }
  });

  it("verifies preset library coverage, featured deduplication, and asset paths", () => {
    expect(COMBAT_SQUAD_PRESETS.length).toBeGreaterThanOrEqual(32);
    expect(FEATURED_SQUAD_PRESETS.length).toBeGreaterThanOrEqual(8);
    expect(FEATURED_SQUAD_PRESETS.length).toBeLessThan(COMBAT_SQUAD_PRESETS.length);

    const featuredArchetypeKeys = new Set<string>();
    for (const fp of FEATURED_SQUAD_PRESETS) {
      expect(featuredArchetypeKeys.has(fp.archetypeKey)).toBe(false);
      featuredArchetypeKeys.add(fp.archetypeKey);
    }

    const coveredOperatorIds = new Set<string>();
    for (const p of COMBAT_SQUAD_PRESETS) {
      expect(p.members.length).toBe(4);
      for (const m of p.members) {
        expect(m.portrait.startsWith("/images/operators/")).toBe(true);
        expect(m.weaponIcon.startsWith("/images/weapons/")).toBe(true);
        coveredOperatorIds.add(m.operatorId);
      }
    }
    expect(coveredOperatorIds.size).toBe(ALL_OPERATOR_IDS.length);
  });

  it("losslessly migrates legacy v1..v8 saves and round-trips efkit-archive", () => {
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
        { id: "s5", operatorName: "提弗洛斯", kind: "ultimate_skill", phase: "burst" },
      ],
    };

    const migrated = sanitizeCombatState(legacyV8Save);
    expect(migrated.version).toBe(9);
    expect(migrated.scenario).toBe("sustained");
    expect(migrated.timedSeconds).toBe(45);
    expect(sanitizeCombatState({ ...legacyV8Save, windowMode: "full_cycle", horizonSeconds: 45 }).scenario).toBe("sustained");
    const explicitTimed = sanitizeCombatState({ ...legacyV8Save, windowMode: "timed", horizonSeconds: 24 });
    expect(explicitTimed.scenario).toBe("timed");
    expect(explicitTimed.timedSeconds).toBe(24);
    const explicitHorizon = sanitizeCombatState({ ...legacyV8Save, windowMode: "horizon", horizonSeconds: 45 });
    expect(explicitHorizon.scenario).toBe("timed");
    expect(explicitHorizon.timedSeconds).toBe(45);
    expect(sanitizeCombatState({ ...legacyV8Save, startMode: "hot", horizonSeconds: 45 }).scenario).toBe("hot_burst");

    expect(migrated.activeTier).toBe("easy");
    expect(migrated.progressionSource).toBe("custom");
    expect(migrated.pinnedMainControl).toBe("提弗洛斯");
    expect(migrated.squad[0].potential).toBe(2);
    expect(migrated.squad[0].roleIntent).toBe("primary_core");
    expect(migrated.squad[1].roleIntent).toBe("sub_core");
    expect(migrated.squad[1].weaponLocked).toBe(true);
    expect(migrated.derivedPolicies["liino_toggle"]).toBe("prefer");
    expect(migrated.customProgram?.map((p) => p.action)).toEqual(["battle", "combo", "ultimate"]);
    expect(migrated).toMatchSnapshot("legacy-v8-migrated-state");

    const snap = loadInitialSnapshot();
    const archive = buildEfkitArchive({ ...snap, combatState: migrated });
    const imported = parseImportedArchiveOrWorkspace(JSON.stringify(archive), snap);
    expect(imported.snapshot.combatState.version).toBe(9);
    expect(imported.snapshot.combatState.squad[0].operatorName).toBe("提弗洛斯");
    expect(imported.snapshot.combatState.customProgram?.length).toBe(3);
  });

  it("preserves Lv.80 / [9,9,9,9] saves and <80 roster weapon levels during migration", () => {
    const baseSlot = createOperatorLoadout("别礼");
    const synced = syncLoadoutFromRoster(baseSlot, {
      owned: true,
      elite: 3,
      level: 80,
      skills: [9, 9, 9, 9],
      weaponId: baseSlot.weaponId,
      weaponLevel: 60,
    });
    expect(synced.level).toBe(80);
    expect(synced.elite).toBe(3);
    expect(synced.skillLevels).toEqual([9, 9, 9, 9]);
    expect(synced.weaponLevel).toBe(60);

    const legacyLv80Save = {
      version: 8,
      presetId: "cryst_jsspsi_lastrite",
      squad: ["祀", "别礼", "汤汤", "诀"].map((name) => ({
        ...createOperatorLoadout(name),
        level: 80,
        elite: 3,
        potential: 0,
        skillLevels: [9, 9, 9, 9],
        weaponLevel: 70,
        weaponRanks: [1, 1, 1],
        equipForge: 3,
      })),
    };
    const migratedCustom = sanitizeCombatState(legacyLv80Save);
    expect(migratedCustom.progressionSource).toBe("custom");
    for (const slot of buildCombatSolveV2Request(migratedCustom).squad) {
      expect(slot.level).toBe(80);
      expect(slot.elite).toBe(3);
      expect(slot.skillLevels).toEqual([9, 9, 9, 9]);
      expect(slot.weaponLevel).toBe(70);
    }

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
    expect(migratedRoster.progressionSource).toBe("roster");
    for (const slot of buildCombatSolveV2Request(migratedRoster, matchingRoster).squad) {
      expect(slot.level).toBe(80);
      expect(slot.skillLevels).toEqual([9, 9, 9, 9]);
      expect(slot.weaponLevel).toBe(70);
    }

    const partialLegacyRoster = Object.fromEntries(
      Object.entries(matchingRoster).map(([k, v]) => [k, { ...v, weaponLevel: 60 }])
    );
    const partialLegacySave = {
      version: 7,
      presetId: "cryst_jsspsi_lastrite",
      squad: ["祀", "别礼", "汤汤", "诀"].map((name) => {
        const s = createOperatorLoadout(name);
        return { operatorName: name, level: 80, skillLevels: [9, 9, 9, 9], weaponId: s.weaponId, equipIds: s.equipIds };
      }),
    };
    const migratedPartial = sanitizeCombatState(partialLegacySave, partialLegacyRoster);
    expect(migratedPartial.progressionSource).toBe("roster");
    for (const slot of buildCombatSolveV2Request(migratedPartial, partialLegacyRoster).squad) {
      expect(slot.level).toBe(80);
      expect(slot.elite).toBe(3);
      expect(slot.skillLevels).toEqual([9, 9, 9, 9]);
      expect(slot.weaponLevel).toBe(60);
    }
  });

  it("exposes heal/general suits and parses all 36 operators official skills, dualForms, and compound labels", () => {
    expect(ACTIVE_T4_SUITS.some((s) => s.id === "suit_heal01")).toBe(true);
    expect(ACTIVE_T4_SUITS.some((s) => s.id === "suit_generaltype")).toBe(true);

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
          expect(parsed.unparsedTokens, `failed to parse "${sample}"`).toEqual([]);
          expect(parsed.program.length).toBeGreaterThanOrEqual(1);
          expect(parsed.program[0]?.operatorName).toBe(opName);
        }
      }
    }

    const mifuSquad = [
      createOperatorLoadout("明河"),
      createOperatorLoadout("陈千语"),
      createOperatorLoadout("弭弗"),
      createOperatorLoadout("骏卫"),
    ];
    for (const [sample, expOp, expAct, expForm] of [
      ["弭弗 清波三艺 断云", "弭弗", "battle", undefined],
      ["弭弗:断云", "弭弗", "battle", undefined],
      ["弭弗 清波三艺 追形", "弭弗", "battle", "mifu_s2"],
      ["弭弗 清波三艺 开天", "弭弗", "battle", "mifu_s3"],
      ["明河 奔霆", "明河", "battle", "argent_flow_benting"],
      ["明河:奔霆", "明河", "battle", "argent_flow_benting"],
    ] as const) {
      const p = parseRotationText(sample, mifuSquad);
      expect(p.unparsedTokens).toEqual([]);
      expect(p.program.length).toBe(1);
      expect(p.program[0]?.operatorName).toBe(expOp);
      expect(p.program[0]?.action).toBe(expAct);
      expect(p.program[0]?.formId).toBe(expForm);
    }

    for (const [sample, squadForParse, expOp, expAct, expForm] of [
      [
        "洛茜 燎影时刻 二段",
        [createOperatorLoadout("洛茜"), createOperatorLoadout("佩丽卡"), createOperatorLoadout("卡缪"), createOperatorLoadout("安塔尔")],
        "洛茜",
        "combo",
        "rossi_combo_p2",
      ],
      [
        "诀 摧玉网格 引爆囹圄",
        [createOperatorLoadout("诀"), createOperatorLoadout("佩丽卡"), createOperatorLoadout("祀"), createOperatorLoadout("洁尔佩塔")],
        "诀",
        "battle",
        "arcane_detonate",
      ],
    ] as const) {
      const parsed = parseRotationText(sample, squadForParse);
      expect(parsed.unparsedTokens).toEqual([]);
      expect(parsed.program.length).toBe(1);
      expect(parsed.program[0]?.operatorName).toBe(expOp);
      expect(parsed.program[0]?.action).toBe(expAct);
      expect(parsed.program[0]?.formId).toBe(expForm);
    }
  });

  it("resolves canonical OperatorId/OperatorSlug registry and migrates legacy aliases", () => {
    expect(ALL_OPERATOR_IDS.length).toBe(36);
    for (const id of ALL_OPERATOR_IDS) {
      const slug = OPERATOR_SLUG[id];
      const meta = OPERATOR_META[id];
      expect(OPERATOR_ID[slug]).toBe(id);
      expect(resolveOperatorId(id)).toBe(id);
      expect(resolveOperatorId(slug)).toBe(id);
      expect(resolveOperatorId(meta.name)).toBe(id);
      expect(resolveOperatorId(meta.enName)).toBe(id);
    }
    expect(resolveOperatorId("chr_0002_endminm")).toBe(OPERATOR_ID.endministrator);
    expect(resolveOperatorId("chr_0003_endminf")).toBe(OPERATOR_ID.endministrator);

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
    expect(migrated.squad[0].operatorId).toBe(OPERATOR_ID.endministrator);
    expect(migrated.squad[0].operatorName).toBe("管理员");
    expect(migrated.pinnedMainControl).toBe("管理员");
    expect(migrated.derivedPolicies).toEqual({
      si_ink_soul: "prefer",
      tangtang_plunge: "forbid",
      arcane_prison_detonate: "prefer",
      rossi_combo_p2: "once_per_round",
      kay_pickup: "prefer",
    });
    expect(migrated.customProgram?.map((p) => [p.operatorId, p.formId])).toEqual([
      [OPERATOR_ID.si, "si_ink_open"],
      [OPERATOR_ID.si, "si_ink_close"],
      [OPERATOR_ID.rossi, "rossi_combo_p2"],
      [OPERATOR_ID.arcane, "arcane_detonate"],
    ]);
  });



  it("evaluates strict tier equivalence, 同标准 disabling, targetCount clamping, and end_takeover IO", () => {
    const mkTier = (
      tier: "easy" | "standard" | "limit",
      overrides?: Partial<TierSolutionReport>
    ): TierSolutionReport =>
      ({
        tier,
        mainControlOperator: "庄方宜",
        program: [
          {
            id: "p1",
            slot: 0,
            operatorId: OPERATOR_ID.zhuang_fangyi,
            operatorName: "庄方宜",
            action: "ultimate",
            cue: "on_ready",
            cueValue: 0,
            section: "burst_payoff",
            loopRound: 0,
          },
          {
            id: "p2",
            slot: 0,
            operatorId: OPERATOR_ID.zhuang_fangyi,
            operatorName: "庄方宜",
            action: "hold",
            cue: "immediate",
            cueValue: 0,
            holdKind: "end_takeover",
            section: "burst_payoff",
            loopRound: 0,
          },
        ],
        squadLoadout: [
          {
            slot: 0,
            operatorId: OPERATOR_ID.zhuang_fangyi,
            operatorName: "庄方宜",
            weaponId: "wpn_funnel_0017",
            equipIds: ["eq1", "eq2", "eq3", "eq4"],
            changedWeapon: false,
            changedEquips: false,
          },
        ],
        ...overrides,
      }) as TierSolutionReport;

    const std = mkTier("standard");
    const sameEasy = mkTier("easy");
    const sameLim = mkTier("limit");
    const diffGearEasy = mkTier("easy", {
      squadLoadout: [
        {
          slot: 0,
          operatorId: OPERATOR_ID.zhuang_fangyi,
          operatorName: "庄方宜",
          weaponId: "wpn_funnel_0017",
          equipIds: ["eq1", "eq2", "eq3", "eq_charge_alt"],
          changedWeapon: false,
          changedEquips: true,
        },
      ],
    });
    const diffStepLim = mkTier("limit", {
      program: std.program.slice(0, 1),
    });

    // Identical buttons + identical gear => identical
    expect(areTierSolutionsIdentical(sameEasy, std)).toBe(true);
    // Identical buttons + different equip piece => NOT identical!
    expect(areTierSolutionsIdentical(diffGearEasy, std)).toBe(false);
    // Different steps => NOT identical
    expect(areTierSolutionsIdentical(diffStepLim, std)).toBe(false);

    // All 3 identical -> only standard enabled
    const allSame = getTierAvailability([sameEasy, std, sameLim]);
    expect(allSame.standard.disabled).toBe(false);
    expect(allSame.easy.disabled).toBe(true);
    expect(allSame.easy.sameAsStandard).toBe(true);
    expect(allSame.easy.tooltip).toContain("高容错");
    expect(allSame.limit.disabled).toBe(true);
    expect(allSame.limit.sameAsStandard).toBe(true);
    expect(allSame.limit.tooltip).toContain("上限");

    // All 3 distinct (easy differs only in gear, limit differs in steps) -> all 3 enabled
    const allDiff = getTierAvailability([diffGearEasy, std, diffStepLim]);
    expect(allDiff.easy.disabled).toBe(false);
    expect(allDiff.standard.disabled).toBe(false);
    expect(allDiff.limit.disabled).toBe(false);

    // targetCount sanitization & default
    expect(sanitizeTargetCount(undefined)).toBe(1);
    expect(sanitizeTargetCount(0)).toBe(1);
    expect(sanitizeTargetCount(2)).toBe(2);
    expect(sanitizeTargetCount(4)).toBe(4);
    expect(sanitizeTargetCount(9)).toBe(1);
    expect(createDefaultCombatState().target.targetCount).toBe(1);
    expect(sanitizeCombatState({ target: { targetCount: 3 } }).target.targetCount).toBe(3);
    expect(sanitizeCombatState({ target: { targetCount: 99 } }).target.targetCount).toBe(1);

    // end_takeover rotation-io round-trip
    const squad = stateForPreset("pulse_zhuangfy_conduct").squad;
    const text = formatProgramBlueprint(std.program, squad, "庄方宜", "sustained");
    expect(text).toContain("提前切出");
    const parsed = parseRotationText(text, squad);
    expect(parsed.unparsedTokens).toEqual([]);
    expect(parsed.program[1]?.action).toBe("hold");
    expect(parsed.program[1]?.holdKind).toBe("end_takeover");
  });
});
