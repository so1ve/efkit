import {
  COMBAT_CATALOG,
  EQUIP_BY_ID,
  type CombatElement,
  type RotationStepSpec,
  type TimelineActionKind,
} from "./catalog";
import {
  buildEquipCandidatesForSlot,
  prepareWorkingSquadForTier,
  resolveMainControlOp,
  resolvePrimaryCarryLoadout,
  type CombatPlannerState,
} from "./loadout";
import {
  compileOperatorSkillSpec,
  computeOperatorPanelStats,
  type CompiledSkillCoeffs,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
} from "./panel";

export type CombatWasmMode = "optimize_gear" | "beam_search_rotation";

export interface RustPanelSpec {
  base_atk_total: number;
  permanent_atk_pct: number;
  flat_atk: number;
  ability_atk_scalar: number;
  panel_atk: number;
  wisd: number;
  will: number;
  crit_rate: number;
  crit_dmg: number;
  ult_charge_eff: number;
  effective_ult_cost: number;
  arts_intensity: number;
  combo_cd_reduction: number;
  poise_bonus: number;
  broken_dmg_bonus: number;
  normal_atk_bonus: number;
  battle_dmg_bonus: number;
  combo_dmg_bonus: number;
  ult_dmg_bonus: number;
  all_skill_bonus: number;
  all_dmg_bonus: number;
  spell_dmg_bonus: number;
  elem_dmg_bonus: [number, number, number, number, number];
  suit_code: number;
  suit_val1: number;
  suit_val2: number;
  suit_dur: number;
  stance_is_will: boolean;
  wpn_code: number;
  wpn_vals: [number, number, number, number, number, number, number, number];
}

export interface RustEquipCandidateSpec {
  equip_ids: [string, string, string, string];
  charge_piece_mask: number;
  panel: RustPanelSpec;
}

export interface RustOperatorSlotSpec {
  name: string;
  op_code: number;
  element: number;
  role: number;
  battle_rule: number;
  ult_rule: number;
  potential: number;
  level: number;
  battle_tags_mask: number;
  skills: CompiledSkillCoeffs;
  current_cand_idx: number;
  candidates: RustEquipCandidateSpec[];
}

export interface RustCombatSolveRequest {
  mode: CombatWasmMode;
  start_mode: "cold" | "hot";
  horizon_seconds: number;
  charge_rounds: number;
  main_control_slot: number;
  primary_carry_slot: number;
  max_resistance: number;
  beam_width: number;
  target: {
    def: number;
    poise: number;
    break_atb: number;
    res: [number, number, number, number, number];
  };
  micro: {
    liino_toggle_charge: boolean;
    jue_prison_pull_and_detonate: boolean;
    tang_plunge_detonate: boolean;
    jsspsi_ink_soul_detonate: boolean;
    sweetpie_field_pickup: boolean;
    early_bomb_and_derived_tech: boolean;
  };
  slots: RustOperatorSlotSpec[];
}

export interface RustCombatSolveResponse {
  ok: boolean;
  error?: string;
  equip_ids_by_slot: Array<[string, string, string, string]>;
  timeline?: Array<{
    id: string;
    operatorName: string;
    kind: TimelineActionKind;
    phase: "charge" | "ready" | "setup" | "burst";
    roundIndex: number;
    waitSeconds?: number;
  }>;
  total_damage: number;
  dps: number;
  burst_damage: number;
  duration_seconds: number;
  sims_evaluated: number;
  nodes_visited: number;
}

const ELEMENT_TO_CODE: Record<CombatElement, number> = {
  Physical: 0,
  Fire: 1,
  Pulse: 2,
  Cryst: 3,
  Natural: 4,
};

const ROLE_TO_CODE: Record<OperatorCombatLoadout["role"], number> = {
  main_dps: 0,
  sub_dps: 1,
  battery: 2,
  support: 3,
};

const OP_NAME_TO_CODE: Record<string, number> = {
  祀: 1,
  别礼: 2,
  汤汤: 3,
  诀: 4,
  莱万汀: 5,
  卡缪: 6,
  狼卫: 7,
  小刻: 8,
  提弗洛斯: 9,
  梨诺: 10,
  洁尔佩塔: 11,
  萤石: 12,
  艾尔黛拉: 13,
  安塔尔: 14,
  赛希: 15,
  庄方宜: 16,
  佩丽卡: 17,
  弧光: 18,
  艾维文娜: 19,
  明河: 20,
  伊冯: 21,
  阿列什: 22,
  埃特拉: 23,
  管理员: 24,
  陈千语: 25,
  黎风: 26,
  骏卫: 27,
  大潘: 28,
  弭弗: 29,
  洛茜: 30,
  米米诺: 31,
  秋栗: 32,
  噗切娜: 33,
};

const SUIT_ID_TO_CODE: Record<string, number> = {
  suit_atk01: 1,
  suit_atk02: 2,
  suit_attri01: 3,
  suit_burst01: 4,
  suit_spellburst: 5,
  suit_fire_natr01: 6,
  suit_pulse_cryst01: 7,
  suit_usp01: 8,
  suit_usp02: 9,
  suit_atb01: 10,
  suit_combo_cd01: 11,
  suit_poise01: 12,
  suit_crush_fracture: 13,
};

function encodeWeaponSpec(panel: OperatorPanelStats): {
  wpn_code: number;
  wpn_vals: [number, number, number, number, number, number, number, number];
} {
  const wid = panel.weaponSkillId;
  const wbb = panel.weaponSkillBb;
  const z: [number, number, number, number, number, number, number, number] = [
    0, 0, 0, 0, 0, 0, 0, 0,
  ];
  switch (wid) {
    case "sk_wpn_lance_0011":
      z[0] = wbb.spell_dmg_up2 ?? 0;
      z[1] = wbb.spell_dmg_up3 ?? 0;
      return { wpn_code: 1, wpn_vals: z };
    case "sk_wpn_lance_0014":
      z[0] = wbb.atk_up ?? 0;
      return { wpn_code: 2, wpn_vals: z };
    case "sk_wpn_lance_0016":
      z[0] = wbb.spell_dmg_up ?? 0;
      return { wpn_code: 3, wpn_vals: z };
    case "sk_wpn_funnel_0019":
      z[0] = wbb.phy_spell_up ?? 0;
      z[1] = wbb.spell_dmg_up2 ?? 0.08;
      return { wpn_code: 4, wpn_vals: z };
    case "sk_wpn_funnel_0016":
      z[0] = wbb.spell_dmg_up ?? 0;
      z[1] = wbb.atk_up2 ?? 0;
      z[2] = wbb.spell_dmg_taken_up ?? 0.1;
      z[3] = wbb.spell_dmg_taken_up2 ?? 0;
      return { wpn_code: 5, wpn_vals: z };
    case "sk_wpn_funnel_0018":
      z[0] = wbb.atk_up ?? 0;
      z[1] = wbb.atk_up2 ?? 0;
      return { wpn_code: 6, wpn_vals: z };
    case "sk_wpn_funnel_0009":
      z[0] = wbb.spell_dmg_up ?? 0;
      z[1] = wbb.spell_dmg_up2 ?? 0;
      return { wpn_code: 7, wpn_vals: z };
    case "sk_wpn_claym_0018":
      z[0] = wbb.dmg_taken_up ?? 0;
      z[1] = wbb.combo_dmg_up ?? 0;
      return { wpn_code: 8, wpn_vals: z };
    case "sk_wpn_claym_0013":
      z[0] = wbb.cryst_dmg_up ?? 0;
      z[1] = wbb.cryst_dmg_up2 ?? 0;
      return { wpn_code: 9, wpn_vals: z };
    case "sk_wpn_pistol_0011":
      z[0] = wbb.cryst_dmg_up2 ?? 0;
      z[1] = wbb.spell_damage_taken_up ?? 0;
      return { wpn_code: 10, wpn_vals: z };
    case "sk_wpn_funnel_0015":
      z[0] = wbb.pulse_dmg_up2 ?? 0;
      z[1] = wbb.pulse_dmg_up3 ?? 0;
      return { wpn_code: 11, wpn_vals: z };
    case "sk_wpn_sword_0006":
      z[0] = wbb.normal_atk_up ?? 0;
      return { wpn_code: 12, wpn_vals: z };
    case "sk_wpn_sword_0021":
      z[0] = wbb.phy_dmg_up ?? 0;
      return { wpn_code: 13, wpn_vals: z };
    case "sk_wpn_funnel_0011":
      z[0] = wbb.spell_dmg_up ?? 0;
      z[1] = wbb.spell_dmg_up2 ?? 0;
      return { wpn_code: 14, wpn_vals: z };
    case "sk_wpn_funnel_0013":
      z[0] = wbb.spell_dmg_taken_up ?? 0;
      return { wpn_code: 15, wpn_vals: z };
    case "sk_wpn_pistol_0013":
      z[0] = wbb.dmg_up ?? 0;
      return { wpn_code: 16, wpn_vals: z };
    case "sk_wpn_lance_0017":
      z[0] = wbb.atk_up ?? 0;
      z[1] = wbb.spell_dmg_up ?? 0;
      return { wpn_code: 17, wpn_vals: z };
    case "sk_wpn_lance_0018":
      z[1] = wbb.spell_dmg_up ?? 0;
      z[2] = wbb.nature_dmg_up2 ?? 0;
      return { wpn_code: 18, wpn_vals: z };
    case "sk_wpn_lance_0015":
      z[0] = wbb.atk_up ?? 0;
      return { wpn_code: 19, wpn_vals: z };
    case "sk_wpn_sword_0016":
      z[0] = wbb.phy_dmg_up ?? 0;
      z[1] = wbb.phy_dmg_up2 ?? 0;
      return { wpn_code: 20, wpn_vals: z };
    case "sk_wpn_funnel_0020":
      z[0] = wbb.nature_dmg_up ?? 0;
      z[1] = wbb.nature_dmg_up2 ?? 0.12;
      return { wpn_code: 21, wpn_vals: z };
    case "sk_wpn_funnel_0008":
      z[0] = wbb.spell_damage_taken_up ?? 0;
      return { wpn_code: 22, wpn_vals: z };
    case "sk_wpn_funnel_0004":
      z[0] = wbb.dmg_up ?? 0;
      return { wpn_code: 26, wpn_vals: z };
    case "sk_wpn_sword_0026":
      z[0] = wbb.dmg_up ?? 0;
      z[1] = wbb.phy_spell_up ?? 0;
      return { wpn_code: 27, wpn_vals: z };
    case "sk_wpn_sword_0012":
      z[0] = wbb.atk_up2 ?? 0;
      return { wpn_code: 28, wpn_vals: z };
    case "sk_wpn_sword_0020":
      z[0] = wbb.cryst_dmg_up ?? 0;
      return { wpn_code: 29, wpn_vals: z };
    default:
      if (wbb.atk_up && wbb.atk_up < 2) {
        z[0] = wbb.atk_up;
        return { wpn_code: 23, wpn_vals: z };
      }
      if (wbb.phy_dmg_up2) {
        z[0] = wbb.phy_dmg_up2;
        return { wpn_code: 24, wpn_vals: z };
      }
      if (wbb.cryst_dmg_up) {
        z[0] = wbb.cryst_dmg_up;
        return { wpn_code: 25, wpn_vals: z };
      }
      return { wpn_code: 0, wpn_vals: z };
  }
}

function encodePanelSpec(panel: OperatorPanelStats): RustPanelSpec {
  const suit = panel.activeSuit;
  const suitCode = suit ? (SUIT_ID_TO_CODE[suit.id] ?? 0) : 0;
  let suitVal1 = 0;
  let suitVal2 = 0;
  const suitDur = suit?.bb.duration ?? 15;
  if (suit) {
    if (suit.id === "suit_atk01") suitVal1 = suit.bb.atk_up ?? 0;
    else if (suit.id === "suit_usp02" || suit.id === "suit_atb01") {
      suitVal1 = suit.bb.dmg_up ?? 0.16;
    } else if (suit.id === "suit_combo_cd01") {
      suitVal1 = suit.bb.spell_up ?? 0;
    } else if (suit.id === "suit_burst01") {
      suitVal2 = suit.bb.spell_dmg_up ?? 0.35;
    }
  }
  const { wpn_code, wpn_vals } = encodeWeaponSpec(panel);

  return {
    base_atk_total: panel.baseAtkTotal,
    permanent_atk_pct: panel.permanentAtkPct,
    flat_atk: panel.flatAtk,
    ability_atk_scalar: panel.abilityAtkScalar,
    panel_atk: panel.panelAtk,
    wisd: panel.wisd,
    will: panel.will,
    crit_rate: panel.critRate,
    crit_dmg: panel.critDmg,
    ult_charge_eff: panel.ultChargeEff,
    effective_ult_cost: panel.effectiveUltCost,
    arts_intensity: panel.artsIntensity,
    combo_cd_reduction: panel.comboCdReduction,
    poise_bonus: panel.poiseBonus,
    broken_dmg_bonus: panel.brokenDmgBonus,
    normal_atk_bonus: panel.normalAttackDmgBonus,
    battle_dmg_bonus: panel.battleSkillDmgBonus,
    combo_dmg_bonus: panel.comboSkillDmgBonus,
    ult_dmg_bonus: panel.ultSkillDmgBonus,
    all_skill_bonus: panel.allSkillDmgBonus,
    all_dmg_bonus: panel.allDmgBonus,
    spell_dmg_bonus: panel.spellDmgBonus,
    elem_dmg_bonus: [
      panel.elemDmgBonus.Physical,
      panel.elemDmgBonus.Fire,
      panel.elemDmgBonus.Pulse,
      panel.elemDmgBonus.Cryst,
      panel.elemDmgBonus.Natural,
    ],
    suit_code: suitCode,
    suit_val1: suitVal1,
    suit_val2: suitVal2,
    suit_dur: suitDur,
    stance_is_will: panel.activeStance === "阵诀 意",
    wpn_code,
    wpn_vals,
  };
}

function encodeChargePieceMask(equipIds: readonly string[]): number {
  let mask = 0;
  for (let i = 0; i < 4; i++) {
    const eq = EQUIP_BY_ID.get(equipIds[i] ?? "");
    if (eq?.mods.some((m) => m.attr === "UltimateSpGainScalar")) {
      mask |= 1 << i;
    }
  }
  return mask;
}

function encodeBattleTagsMask(tags: readonly string[]): number {
  let m = 0;
  if (tags.includes("fireinflict")) m |= 1 << 0;
  if (tags.includes("pulseinflict")) m |= 1 << 1;
  if (tags.includes("crystinflict")) m |= 1 << 2;
  if (tags.includes("naturalinflict")) m |= 1 << 3;
  if (tags.includes("noguard")) m |= 1 << 4;
  if (tags.includes("crush")) m |= 1 << 5;
  if (tags.includes("fracture")) m |= 1 << 6;
  if (tags.includes("airborne")) m |= 1 << 7;
  if (tags.includes("knockdown")) m |= 1 << 8;
  if (tags.includes("return")) m |= 1 << 9;
  return m;
}

export function buildCombatSolveRequest(
  state: CombatPlannerState,
  opts: {
    mode: CombatWasmMode;
    presetTier?: "0+1" | "5+6";
    beamWidth?: number;
  }
): {
  workingSquad: CombatPlannerState["squad"];
  request: RustCombatSolveRequest;
} {
  const workingSquad = prepareWorkingSquadForTier(
    state.squad,
    opts.presetTier
  );
  const activeSlots = workingSquad.filter((s) =>
    Boolean(s.operatorName && COMBAT_CATALOG.operators[s.operatorName])
  );
  const primaryCarryName = resolvePrimaryCarryLoadout(activeSlots).operatorName;
  const mainCtrlName = resolveMainControlOp(activeSlots, state.mainControlOp);
  const primaryCarrySlot = Math.max(
    0,
    activeSlots.findIndex((s) => s.operatorName === primaryCarryName)
  );
  const mainControlSlot = Math.max(
    0,
    activeSlots.findIndex((s) => s.operatorName === mainCtrlName)
  );

  const enemy =
    COMBAT_CATALOG.enemies.find((e) => e.id === state.target.enemyId) ??
    COMBAT_CATALOG.enemies[0];
  const needCandidates = opts.mode === "optimize_gear";

  const slots: RustOperatorSlotSpec[] = activeSlots.map((slot) => {
    const opName = slot.operatorName;
    const op = COMBAT_CATALOG.operators[opName];
    const curPanel = computeOperatorPanelStats(slot, activeSlots);
    const skills = compileOperatorSkillSpec(slot, curPanel);

    const rawCands = needCandidates
      ? buildEquipCandidatesForSlot(slot, activeSlots)
      : curPanel
        ? [
            {
              equipIds: [...slot.equipIds] as [string, string, string, string],
              panel: curPanel,
            },
          ]
        : [];

    if (
      curPanel &&
      !rawCands.some((c) => c.equipIds.join(",") === slot.equipIds.join(","))
    ) {
      rawCands.unshift({
        equipIds: [...slot.equipIds] as [string, string, string, string],
        panel: curPanel,
      });
    }

    const curIdx = Math.max(
      0,
      rawCands.findIndex(
        (c) => c.equipIds.join(",") === slot.equipIds.join(",")
      )
    );

    const candidates: RustEquipCandidateSpec[] = rawCands.map((c) => ({
      equip_ids: c.equipIds,
      charge_piece_mask: encodeChargePieceMask(c.equipIds),
      panel: encodePanelSpec(c.panel),
    }));

    return {
      name: opName,
      op_code: OP_NAME_TO_CODE[opName] ?? 0,
      element: ELEMENT_TO_CODE[op.element],
      role: ROLE_TO_CODE[slot.role],
      battle_rule:
        slot.battleRule === "max_stack"
          ? 1
          : slot.battleRule === "conserve"
            ? 2
            : 0,
      ult_rule: slot.ultRule === "asap" ? 1 : 0,
      potential: slot.potential ?? 0,
      level: slot.level,
      battle_tags_mask: encodeBattleTagsMask(op.skills.battle.tags),
      skills,
      current_cand_idx: curIdx,
      candidates,
    };
  });

  return {
    workingSquad,
    request: {
      mode: opts.mode,
      start_mode: opts.mode === "optimize_gear" ? "cold" : state.startMode,
      horizon_seconds: state.horizonSeconds,
      charge_rounds: state.chargeRounds ?? 0,
      main_control_slot: mainControlSlot,
      primary_carry_slot: primaryCarrySlot,
      max_resistance: COMBAT_CATALOG.battleConst.maxResistance,
      beam_width: opts.beamWidth ?? 64,
      target: {
        def: state.target.def,
        poise: enemy.poise || 65,
        break_atb: enemy.breakAtb || 100,
        res: [
          state.target.res.Physical,
          state.target.res.Fire,
          state.target.res.Pulse,
          state.target.res.Cryst,
          state.target.res.Natural,
        ],
      },
      micro: {
        liino_toggle_charge: state.microTechs.liinoToggleCharge,
        jue_prison_pull_and_detonate: state.microTechs.juePrisonPullAndDetonate,
        tang_plunge_detonate: state.microTechs.tangPlungeDetonate,
        jsspsi_ink_soul_detonate: state.microTechs.jsspsiInkSoulDetonate,
        sweetpie_field_pickup: state.microTechs.sweetpieFieldPickup,
        early_bomb_and_derived_tech: state.microTechs.earlyBombAndDerivedTech,
      },
      slots,
    },
  };
}

export function applyRustCombatResponseToSquad(
  workingSquad: CombatPlannerState["squad"],
  resp: RustCombatSolveResponse
): {
  squad: CombatPlannerState["squad"];
  timeline: RotationStepSpec[] | null;
} {
  let outIdx = 0;
  const nextSquad = workingSquad.map((slot) => {
    if (!slot.operatorName || !COMBAT_CATALOG.operators[slot.operatorName]) {
      return slot;
    }
    const eq = resp.equip_ids_by_slot[outIdx++];
    if (!eq) return slot;
    return {
      ...slot,
      equipIds: [...eq] as [string, string, string, string],
    };
  }) as CombatPlannerState["squad"];

  const timeline: RotationStepSpec[] | null = resp.timeline
    ? resp.timeline.map((st) => {
        const isBurst =
          st.roundIndex === 0 || st.phase === "setup" || st.phase === "burst";
        const rIdx = Math.max(1, st.roundIndex || 1);
        return {
          id: st.id,
          operatorName: st.operatorName,
          kind: st.kind,
          phase: st.phase,
          roundKey: isBurst ? "burst" : `charge-${rIdx}`,
          roundLabel: isBurst ? "爆发轴" : `充能第 ${rIdx} 轮`,
          ...(st.waitSeconds != null ? { waitSeconds: st.waitSeconds } : {}),
        };
      })
    : null;

  return { squad: nextSquad, timeline };
}
