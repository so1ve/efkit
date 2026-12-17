import {
  COMBAT_CATALOG,
  computeOperatorPanelStats,
  EQUIP_BY_ID,
  getSkillBlackboard,
  getSkillCooldown,
  recommendGearForRole,
  resolveMainControlOp,
  resolvePrimaryCarryLoadout,
  weaponRanksFromRefine,
  type CombatElement,
  type CombatPlannerState,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
  type RotationStepSpec,
  type TimelineActionKind,
} from "./combat-data";
import { buildEquipCandidatesForSlot } from "./combat-simulator";

export type CombatWasmMode =
  | "optimize_gear"
  | "beam_search_rotation"
  | "joint_gear_and_beam";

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
  attack_phys: boolean;
  battle_phys: boolean;
  combo_phys: boolean;
  ult_phys: boolean;
  attack_mult: number;
  attack_poise: number;
  attack_atb: number;
  plunge_mult: number;
  battle_sp_cost: number;
  battle_mult: number;
  battle_poise: number;
  battle_vals: [
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
  ];
  combo_base_cd: number;
  combo_mult: number;
  combo_poise: number;
  combo_usp: number;
  combo_atb: number;
  combo_vals: [
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
  ];
  ult_base_cost: number;
  ult_cd: number;
  ult_mult: number;
  ult_poise: number;
  ult_atb: number;
  ult_vals: [
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
    number,
  ];
  current_cand_idx: number;
  candidates: RustEquipCandidateSpec[];
  non_charge_swaps: RustEquipCandidateSpec[];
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

export function prepareWorkingSquadForTier(
  squad: CombatPlannerState["squad"],
  presetTier?: "0+1" | "5+6"
): CombatPlannerState["squad"] {
  return squad.map((slot) => {
    if (!presetTier) {
      return { ...slot, equipForge: 3 as const };
    }
    const isMax = presetTier === "5+6";
    const rec = recommendGearForRole(slot.operatorName, slot.role);
    return {
      ...slot,
      elite: 4,
      level: 90,
      potential: (isMax ? 5 : 0) as 0 | 1 | 2 | 3 | 4 | 5,
      skillLevels: [12, 12, 12, 12] as [number, number, number, number],
      weaponId: rec.weaponId || slot.weaponId,
      weaponLevel: 90,
      weaponRanks: weaponRanksFromRefine(isMax ? 6 : 1),
      equipForge: 3 as const,
    };
  }) as CombatPlannerState["squad"];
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
  const needCandidates =
    opts.mode === "optimize_gear" || opts.mode === "joint_gear_and_beam";

  const slots: RustOperatorSlotSpec[] = activeSlots.map((slot) => {
    const opName = slot.operatorName;
    const op = COMBAT_CATALOG.operators[opName];
    const pot = slot.potential ?? 0;

    // 1. Attack chain & plunge coefficients
    const atkLvIdx = Math.max(0, Math.min(11, slot.skillLevels[0] - 1));
    let attackMult = 0;
    let attackPoise = 17;
    let attackAtb = 19;
    let plungeMult = 1.8;
    for (const sub of op.skills.attack.subSkills) {
      const sbb = sub.levels[atkLvIdx] ?? {};
      if (sub.id.includes("plunging")) {
        plungeMult = sbb.display_atk_scale ?? sbb.atk_scale ?? 1.8;
        continue;
      }
      if (sub.id.includes("power")) continue;
      attackMult += sbb.display_atk_scale ?? sbb.atk_scale ?? 0;
      if (sbb.poise || sbb.attack_poise) {
        attackPoise = sbb.poise ?? sbb.attack_poise;
      }
      if (sbb.atb) attackAtb = sbb.atb;
    }
    if (attackMult <= 0) attackMult = 3.2;

    // 2. Battle skill coefficients
    const bLv = slot.skillLevels[1];
    const bbb = getSkillBlackboard(
      op.skills.battle,
      0,
      bLv,
      opName,
      pot,
      "battle"
    );
    let battleMult =
      bbb.atk_scale_display ??
      bbb.display_atk_scale ??
      (bbb.atk_scale ?? 0) + (bbb.atk_scale2 ?? 0) + (bbb.atk_scale_1 ?? 0);
    const battleVals: [
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
    ] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    if (opName === "小刻") {
      battleVals[0] = bbb.atk_scale_display ?? 3.0;
      battleVals[1] = bbb.atk_scale_per_weapon ?? 1.0;
    } else if (opName === "莱万汀") {
      const bUlt = getSkillBlackboard(
        op.skills.battle,
        1,
        bLv,
        opName,
        pot,
        "battle"
      );
      battleVals[0] = (bbb.atk_scale ?? 1.4) + (bbb.atk_scale_2 ?? 0.14) * 10;
      battleVals[1] = bbb.atk_scale_3 ?? 7.7;
      battleVals[2] = bbb.extra_usp ?? 100;
      battleVals[3] = (bUlt.atk_scale ?? 3.3) + (bUlt.atk_scale_2 ?? 3.7);
      battleVals[4] = bUlt.atk_scale_3 ?? 9.0;
    } else if (opName === "提弗洛斯") {
      const f1 = getSkillBlackboard(op.skills.battle, 3, bLv);
      const f5 = getSkillBlackboard(op.skills.battle, 7, bLv);
      battleVals[0] =
        0.5 + (f1.atk_scale_base ?? 0.65) * 4 + (f5.atk_scale_base ?? 1.0);
      battleVals[1] = f5.atb ?? 23;
      battleVals[2] = f1.usp_recover ?? 12;
      battleVals[3] = f1.enchence_burst_damage_rate ?? 1.3;
    } else if (opName === "诀") {
      battleVals[0] = bbb.atk_scale_wisd ?? 5.0;
      battleVals[1] = bbb.atk_scale_will ?? 3.0;
    } else if (opName === "庄方宜") {
      const bUlt = getSkillBlackboard(
        op.skills.battle,
        1,
        bLv,
        opName,
        pot,
        "battle"
      );
      battleVals[0] = bbb.atk_scale ?? 0.45;
      battleVals[1] = bUlt.atk_scale ?? 0.45;
      battleVals[2] = bbb.final_rate ?? 6.0;
      battleVals[3] = bbb.atb_return ?? 0;
    } else if (opName === "伊冯") {
      battleVals[0] = (bbb.atk_scale ?? 2.5) + (bbb.atk_scale2 ?? 1.5);
      battleVals[1] = bbb.atk_scale_layer ?? 2.0;
    } else if (opName === "汤汤") {
      battleVals[0] = bbb.display_atk_scale1 ?? 1.8;
      battleVals[1] = bbb.display_atk_scale2 ?? 3.0;
      battleVals[2] = (bbb.rate_spellvulnerable ?? 0.05) + 0.05;
      battleVals[3] = (bbb.rate_spellvulnerable_02 ?? 0.1) + 0.05;
    } else if (opName === "艾尔黛拉") {
      battleVals[0] = bbb.rate_vul_base ?? 0.2;
    } else if (opName === "洁尔佩塔") {
      battleMult =
        (bbb.display_atk_scale_pull ?? 2.19) +
        (bbb.atk_scale_explosion ?? 1.3);
    } else if (opName === "安塔尔") {
      battleVals[0] = bbb.rate ?? 0.1;
    } else if (opName === "赛希") {
      battleVals[0] = bbb.atk_up ?? 0.15;
    } else if (opName === "梨诺") {
      battleVals[0] = bbb.atk_up ?? 0.1;
    } else if (opName === "祀") {
      battleVals[0] = bbb.ink_damage_rate ?? 0.13;
    } else if (opName === "别礼") {
      battleMult = bbb.atk_scale ?? 3.2;
      battleVals[0] = bbb.atb ?? 30;
      battleVals[1] = bbb.usp ?? 16;
    } else if (opName === "弧光") {
      battleVals[0] = (bbb.atk_scale ?? 1.01) + (bbb.atk_scale2 ?? 4.05);
    } else if (opName === "狼卫") {
      battleVals[0] =
        (bbb.display_atk_scale ?? 2.3) + (bbb.atk_scale_plus ?? 8.5);
    } else if (opName === "骏卫") {
      battleMult = (bbb.atk_scale ?? 1.92) + (bbb.atk_scale2 ?? 2.38);
      battleVals[0] = bbb.atb_return ?? 0;
    } else if (opName === "黎风") {
      battleMult = (bbb.atk_scale ?? 0.86) * 2 + (bbb.atk_scale2 ?? 2.68);
      battleVals[0] = bbb.phy_resist_down ?? 0.12;
    } else if (opName === "卡缪") {
      battleVals[0] = bbb.vulnerable_scale ?? 0.07;
    }

    // 3. Combo skill coefficients
    const cLv = slot.skillLevels[2];
    const cbb = getSkillBlackboard(
      op.skills.combo,
      0,
      cLv,
      opName,
      pot,
      "combo"
    );
    let comboMult =
      cbb.display_atk_scale ??
      cbb.atk_scale_display ??
      (cbb.atk_scale ?? 0) + (cbb.atk_scale2 ?? 0) + (cbb.atk_scale_boom ?? 0);
    let comboUsp = cbb.usp ?? 10;
    let comboAtb = cbb.atb ?? 0;
    const comboVals: [
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
    ] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    if (opName === "提弗洛斯") {
      comboMult = (cbb.atk_scale ?? 2.0) + (cbb.atk_scale_persistent ?? 1.0) * 3;
    } else if (opName === "诀") {
      comboVals[0] =
        (cbb.atk_scale_boom ?? 1.2) + (cbb.display_atk_scale_laser_wisd ?? 5.0);
      comboVals[1] = cbb.atk_scale_touch ?? 0.8;
      comboVals[2] = cbb.atk_scale_boom ?? 1.2;
    } else if (opName === "祀") {
      comboVals[0] = (cbb.atk_scale ?? 0.4) * 10 + (cbb.atk_scale2 ?? 3.5);
      comboVals[1] = cbb.atk_scale2_1 ?? 1.0;
      comboVals[2] = cbb.potential2_base ?? 0;
      comboVals[3] = cbb.potential2_enhance ?? 0.03;
    } else if (opName === "卡缪") {
      comboAtb = Math.round((cbb.atb ?? 20) * 10) / 10;
      const cbb2 = getSkillBlackboard(
        op.skills.combo,
        1,
        cLv,
        opName,
        pot,
        "combo"
      );
      comboVals[0] = cbb2.display_atk_scale_2 ?? 5.0;
      comboVals[1] =
        Math.round(((cbb2.atb ?? 20) + (cbb2.atb_ex ?? 20)) * 10) / 10;
    } else if (opName === "莱万汀") {
      comboMult = cbb.atk_scale ?? 5.4;
      comboUsp = cbb.usp_1_display ?? 25;
    } else if (opName === "艾尔黛拉") {
      comboMult = (cbb.atk_scale ?? 1.0) + (cbb.atk_scale_boom ?? 2.5);
    } else if (opName === "庄方宜") {
      comboMult = cbb.atk_scale ?? 3.6;
      comboVals[0] = 5.4;
    } else if (opName === "伊冯") {
      comboMult =
        (cbb.atk_scale_tick ?? 1.0) * 4 + (cbb.atk_scale_boom ?? 2.0);
      comboUsp = (cbb.usp ?? 10) + (cbb.usp_extra ?? 10);
    } else if (opName === "别礼") {
      comboVals[0] = cbb.usp_base ?? 40;
      comboVals[1] = cbb.usp ?? 15;
      comboVals[2] = (cbb.atk_scale ?? 1.6) + (cbb.atk_scale2 ?? 1.6);
      comboVals[3] = cbb.atk_scale3 ?? 2.4;
    } else if (opName === "骏卫") {
      comboMult =
        (cbb.atk_scale ?? 0.95) +
        (cbb.atk_scale2 ?? 1.22) +
        (cbb.atk_scale4 ?? 2.97);
      comboAtb = Math.round((cbb.atb4 ?? 23) * (cbb.atb_ratio ?? 1));
    } else if (opName === "黎风") {
      comboMult = (cbb.atk_scale ?? 1.05) + (cbb.atk_scale2 ?? 3.75);
    }

    // 4. Ultimate skill coefficients
    const uLv = slot.skillLevels[3];
    const ubb = getSkillBlackboard(
      op.skills.ultimate,
      0,
      uLv,
      opName,
      pot,
      "ultimate"
    );
    let ultMult =
      ubb.display_atk_scale ??
      (ubb.atk_scale ?? 0) +
        (ubb.atk_scale_1 ?? 0) +
        (ubb.atk_scale_2 ?? 0) +
        (ubb.atk_scale_3 ?? 0) +
        (ubb.atk_scale1 ?? 0) +
        (ubb.atk_scale2 ?? 0) +
        (ubb.atk_scale3 ?? 0) +
        (ubb.atk_scale4 ?? 0);
    const ultVals: [
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
    ] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    if (opName === "小刻") {
      ultMult =
        (ubb.atk_scale ?? 1.6) +
        (ubb.atk_scale_2 ?? 2.0) +
        (ubb.atk_scale_3 ?? 2.4);
    } else if (opName === "提弗洛斯") {
      ultMult =
        (ubb.atk_scale_main ?? 3.0) +
        (ubb.atk_scale_center ?? 2.0) * 5.5;
    } else if (opName === "莱万汀") {
      ultMult = 0;
    } else if (opName === "管理员") {
      ultMult = ubb.atk_scale ?? 8.0;
      ultVals[0] = ubb.originum_ult_break_scale ?? 6.0;
    } else if (opName === "诀") {
      ultMult = ubb.atk_scale ?? 1.8;
      ultVals[0] = ubb.display_atk_scale_laser ?? 3.6;
      const ubb2 = getSkillBlackboard(
        op.skills.ultimate,
        1,
        uLv,
        opName,
        pot,
        "ultimate"
      );
      ultVals[3] = ubb2.atk_scale ?? 14.4;
      ultVals[4] = ubb2.atk_scale_will ?? 3.6;
    } else if (opName === "汤汤") {
      ultVals[0] = ubb.display_atk_scale ?? 3.2;
      ultVals[1] = ubb.atk_scale_2 ?? 4.0;
      const ubb2 = getSkillBlackboard(
        op.skills.ultimate,
        1,
        uLv,
        opName,
        pot,
        "ultimate"
      );
      ultVals[2] = ubb2.atk_scale ?? 7.0;
    } else if (opName === "萤石") {
      ultMult =
        (ubb.atk_scale1 ?? 2.5) +
        (ubb.atk_scale2 ?? 2.5) +
        (ubb.atk_scale3 ?? 2.5) +
        (ubb.atk_scale4 ?? 2.5);
    } else if (opName === "梨诺") {
      ultMult = (ubb.atk_scale_2 ?? 6.4) + (ubb.display_atk_scale ?? 3.2);
    } else if (opName === "祀") {
      ultMult = (ubb.atk_scale ?? 0.4) * 8 + (ubb.atk_scale_2 ?? 1.8);
      ultVals[0] = ubb.enhance_final ?? 0.36;
    } else if (opName === "别礼") {
      ultMult = (ubb.atk_scale ?? 4.0) * 2 + (ubb.atk_scale2 ?? 8.0);
    } else if (opName === "弧光") {
      ultMult = (ubb.atk_scale1 ?? 3.5) + (ubb.atk_scale2 ?? 5.5);
    } else if (opName === "伊冯") {
      ultVals[0] = 4.0 + (ubb.atk_scale2 ?? 3.0);
      ultVals[1] = ubb.atk_scale_extra ?? 6.0;
    }

    // 5. Candidates (full 64-step candidate lattice when solving gear; single current panel when pure beam-search!)
    const curPanel = computeOperatorPanelStats(slot, activeSlots);
    const rawCands = needCandidates
      ? buildEquipCandidatesForSlot(slot, activeSlots)
      : curPanel
        ? [{ equipIds: [...slot.equipIds] as [string, string, string, string], panel: curPanel }]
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
    const baseComboCd = Math.max(
      1.5,
      getSkillCooldown(op.skills.combo, cLv) +
        (curPanel?.potentialComboCdDelta ?? 0)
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
      potential: pot,
      level: slot.level,
      battle_tags_mask: encodeBattleTagsMask(op.skills.battle.tags),
      attack_phys: op.skills.attack.desc.includes("物理伤害"),
      battle_phys: op.skills.battle.desc.includes("物理伤害"),
      combo_phys: op.skills.combo.desc.includes("物理伤害"),
      ult_phys: op.skills.ultimate.desc.includes("物理伤害"),
      attack_mult: attackMult,
      attack_poise: attackPoise,
      attack_atb: attackAtb,
      plunge_mult: plungeMult,
      battle_sp_cost: op.skills.battle.spCost || 100,
      battle_mult: battleMult,
      battle_poise: bbb.poise ?? 10,
      battle_vals: battleVals,
      combo_base_cd: baseComboCd,
      combo_mult: comboMult,
      combo_poise: cbb.poise ?? 8,
      combo_usp: comboUsp,
      combo_atb: comboAtb,
      combo_vals: comboVals,
      ult_base_cost: Math.max(60, op.skills.ultimate.ultCost || 100),
      ult_cd: op.skills.ultimate.cd || 15,
      ult_mult: ultMult,
      ult_poise: ubb.poise ?? 15,
      ult_atb: ubb.atb ?? 0,
      ult_vals: ultVals,
      current_cand_idx: curIdx,
      candidates,
      non_charge_swaps: [],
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
