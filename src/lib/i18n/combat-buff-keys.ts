import type { HudBadgeSpec } from "#lib/domains/combat/api.gen";
import { getCombatOperator } from "#lib/domains/combat/catalog";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { opName } from "./combat-core";

function formatUnknownKeyFallback(key: string): string {
  const trimmed = key.trim();
  if (!trimmed) return "";
  return trimmed.replace(/_/g, " ");
}

const FIELD_KEY_LABELS: Record<string, string> = {
  any_field: "激活领域或水阵",
  arcane_matrix: "破晦阵",
  plunge_field: "古老图形水阵",
  water_field: "水阵",
};

const ATTACHMENT_KEY_LABELS: Record<string, string> = {
  originium_crystal: "源石结晶",
};

const DAMAGE_POOL_KEY_LABELS: Record<string, string> = {
  si_ink_pool: "笔意真伤池",
  status_burning: "燃烧",
  status_conduct: "导电",
  status_corrupt: "腐蚀",
  status_fracture: "碎甲",
};

export function formatFieldKey(key: string): string {
  return FIELD_KEY_LABELS[key] ?? formatUnknownKeyFallback(key);
}

export function formatAttachmentKey(key: string): string {
  return ATTACHMENT_KEY_LABELS[key] ?? formatUnknownKeyFallback(key);
}

export function formatDamagePoolKey(key: string): string {
  return DAMAGE_POOL_KEY_LABELS[key] ?? formatUnknownKeyFallback(key);
}

const BUFF_KEY_LABELS: Record<string, string> = {
  akekuri_recovery_atk: "正向反馈攻刃",
  akekuri_ult_team_atk: `${opName(OPERATOR_ID.akekuri)}潜能全队攻刃`,
  alesh_rare_fish: "愿者上钩全队攻刃",
  antal_fire_vuln: "焦点灼热脆弱",
  antal_pulse_vuln: "焦点电磁脆弱",
  antal_ult_fire_amp: "超频灼热增幅",
  antal_ult_pulse_amp: "超频电磁增幅",
  arcane_prison_cryst_vuln: "囹圄寒冷脆弱",
  arcane_prison_nat_vuln: "囹圄自然脆弱",
  arcane_ult_cryst_vuln: "破晦寒冷脆弱",
  arcane_ult_nat_vuln: "破晦自然脆弱",
  arcane_wisd_ult_amp: "破晦法术增幅",
  arclight_wild_pulse_dmg: "荒野游人全队电伤",
  ardelia_all_vuln: `${opName(OPERATOR_ID.ardelia)}全类脆弱`,
  argent_flow_conduct_omni: "奔霆全类导电",
  argent_flow_p3_pulse: `${opName(OPERATOR_ID.argent_flow)}潜能电磁增伤`,
  argent_flow_sunderization_crush: "殷雷猛击倍率",
  argent_flow_team_arts: "霆曦技艺加成",
  avywenna_pulse_shred: "天雷电磁减抗",
  avywenna_pulse_vuln: "委婉手段电磁脆弱",
  camille_fire_vuln: "绯蝠灼热脆弱",
  camille_self_fire: "血涌自身火伤",
  camille_team_fire: "血涌全队火伤",
  catcher_shelter: "刚性阻击庇护",
  chen_qianyu_slashing_edge_atk: "斩锋攻刃",
  da_pan_crush_phys: "勾芡物理增伤",
  da_pan_kill: "精烹细作物理增伤",
  ember_hit_atk: "以铁还铁攻刃",
  ember_p5_shield_atk: "铁誓护盾攻刃",
  ember_shelter: "陷阵之志庇护",
  endministrator_crystal_atk: "本质瓦解攻刃",
  endministrator_p2_others_atk: "权能映射队友攻刃",
  estella_phys_vuln: `${opName(OPERATOR_ID.estella)}物理脆弱`,
  fluorite_evade: "捉摸不定攻刃",
  gilberta_gravity_vuln: "重力场法术脆弱",
  kay_team_natural_dmg: "无底武器库自然增伤",
  kay_team_spell_dmg: "无底武器库法伤",
  laevatain_ignore: "灼心无视火抗",
  laevatain_shelter: "黄昏庇护",
  last_rite_cryst_vuln: "噬冬寒冷脆弱",
  last_rite_guard: "严霜护体减伤",
  last_rite_infusion: "低温灌注重击加成",
  lifeng_phys_vuln: `${opName(OPERATOR_ID.lifeng)}物理脆弱`,
  liino_shelter: "偶像领域庇护",
  liino_team_atk: "演唱全队攻刃",
  liino_ult_nat_amp: "高歌自然增幅",
  liino_ult_pulse_amp: "高歌电磁增幅",
  mifu_p3_atk: `${opName(OPERATOR_ID.mifu)}潜能攻刃`,
  mifu_phys_vuln: `${opName(OPERATOR_ID.mifu)}物理脆弱`,
  mimino_phys_amp: "守备区物理增幅",
  mimino_shelter: "守备区庇护",
  mimino_ult_phys_vuln: "直接瞄准物理脆弱",
  link: "连击",
  originium_crystal: "源石结晶易伤",
  perlica_p3_atk: "监督重任攻刃",
  pogranichnik_ally_arts: "士气激昂友方技艺",
  pogranichnik_ally_atk: "士气激昂友方攻刃",
  pogranichnik_banner_arts: "活着的旗帜技艺",
  pogranichnik_banner_atk: "活着的旗帜攻刃",
  pogranichnik_oath_team_atk: "战术教导攻刃",
  purrchena_guard: "立盾庇护",
  purrchena_special: "特别礼物法术脆弱",
  rossi_claw_fire_vuln: "斫痕灼热脆弱",
  rossi_claw_phys_vuln: "斫痕物理脆弱",
  rossi_combo2_crit: "红狼暴击提升",
  rossi_combo2_crit_dmg: "红狼暴伤提升",
  si_p2_atk: `${opName(OPERATOR_ID.si)}潜能攻刃`,
  si_ult_cryst_amp: "流华寒冷增幅",
  si_ult_fire_amp: "流华灼热增幅",
  suit_bonekrusha_cross_skill: "碾骨技能增伤",
  suit_eternal_xiranite_others_dmg: "长息队友增伤",
  suit_frontiers_team_dmg: "拓荒全队增伤",
  suit_lynx_dmg_red: "生物辅助减伤",
  suit_grizzled_edge_phys: "旧锋物理增伤",
  suit_hot_work_fire: "动火用灼热增伤",
  suit_hot_work_nat: "动火用自然增伤",
  suit_pulser_labs_cryst: "脉冲式寒冷增伤",
  suit_pulser_labs_pulse: "脉冲式电磁增伤",
  suit_tide_surge_spell: "潮涌法术增伤",
  suit_type50_yinglung_next_combo: "应龙连携增伤",
  tangtang_spell_vuln: "涡流法术脆弱",
  typhoeus_field: "荆棘箭阵自然爆发易伤",
  typhoeus_float_atk: "浮空攻刃",
  typhoeus_guard: "猎手专注护罩",
  wpn_amaranthine_arts: "赤缨技艺强度",
  wpn_amaranthine_tassel_phys: "赤缨物理增伤",
  wpn_ancient_canal: "古渠物理增伤",
  wpn_artzy_tyrannical: "艺术暴君寒冷增伤",
  wpn_aspirant: "仰止终结技物理增伤",
  wpn_battle_hit_atk: "武器战技命中攻击",
  wpn_beacon_self: "灯火使命自身增伤",
  wpn_beacon_team: "灯火使命全队增伤",
  wpn_blessing_of_lustrous_carmine_atk: "镀红祝福全队攻击",
  wpn_blessing_of_lustrous_carmine_fire: "镀红祝福全队灼热增伤",
  wpn_brigands_calling_cryst: "落草寒冷增伤",
  wpn_brigands_calling_vuln: "落草法术易伤",
  wpn_chimeric_justice: "嵌合正义攻击",
  wpn_chivalric_virtues_team_atk: "骑士精神全队攻击",
  wpn_clannibal_vuln: "同类相食属性易伤",
  wpn_cohesive_traction: "向心之引战技电磁增伤",
  wpn_combo_cast_atk: "武器连携施放攻击",
  wpn_delivery_guaranteed_team: "使命必达全队法术增伤",
  wpn_dessert_arts: "点心时刻技艺强度",
  wpn_dessert_spell: "点心时刻法术增伤",
  wpn_detonation_unit: "爆破单元法术易伤",
  wpn_edge_of_lightness: "O.B.J.轻芒灼热与电磁增伤",
  wpn_eminent_repute_atk: "显赫声名攻击",
  wpn_etch_figure: "作品：蚀迹队友法术增伤",
  wpn_exemplar: "典范物理增伤",
  wpn_farsight_arts: "遥望全队技艺强度",
  wpn_farsight_defense: "遥望全队防御",
  wpn_farsight_team_dmg: "遥望全队增伤",
  wpn_final_strike_atk: "武器重击命中攻击",
  wpn_finchaser_30_vuln: "逐鳞3.0寒冷易伤",
  wpn_flickers: "雾中微光电磁增伤",
  wpn_forgeborn_scathe_norm: "熔铸火焰普攻增伤",
  wpn_glorious_memory: "光荣记忆终结技增伤",
  wpn_golden_age_heal: "黄金时代治疗效率",
  wpn_golden_age_team: "黄金时代全队法术增伤",
  wpn_grand_vision: "宏愿物理增伤",
  wpn_heavy_burden: "O.B.J.重荷防御",
  wpn_home_longing: "望乡战技增伤",
  wpn_industry_arts: "聚合工业技艺强度",
  wpn_industry_pulse: "聚合工业电磁增伤",
  wpn_jade_vessel_combo: "玉中身连携技增伤",
  wpn_jade_vessel_vuln: "玉中身易伤",
  wpn_jet_b: "J.E.T.战技触发法术增伤",
  wpn_jet_c: "J.E.T.连携触发法术增伤",
  wpn_khravengger_combo: "赫拉芬格连携触发寒冷增伤",
  wpn_khravengger_cryst: "赫拉芬格战技触发寒冷增伤",
  wpn_lone_barge: "孤舟消耗异常增伤",
  wpn_lone_barge_ultimate: "孤舟终结技触发增伤",
  wpn_long_heritage_frost: "悠久传承寒冷增伤",
  wpn_long_heritage_team: "悠久传承全队法术增伤",
  wpn_lunar_calling_atk: "唤月全队攻击",
  wpn_lunar_calling_pulse: "唤月电磁增伤",
  wpn_mountain_bearer_break: "负山破防增伤",
  wpn_mountain_bearer_break_attr: "负山破防全能力",
  wpn_mountain_bearer_vuln_attr: "负山脆弱全能力",
  wpn_navigator: "领航者寒冷与自然增伤",
  wpn_navigator_crit: "领航者暴击率",
  wpn_never_rest_others: "不知归队友物理增伤",
  wpn_never_rest_self: "不知归自身物理增伤",
  wpn_obj_arts_identifier_team: "O.B.J.术识全队增伤",
  wpn_oblivion_c: "遗忘连携触发法术增伤",
  wpn_oblivion_u: "遗忘终结技触发法术增伤",
  wpn_phantom_pain: "幻想苦痛物理增伤",
  wpn_raid_comet_nat: "突击流星自然增伤",
  wpn_raid_comet_spell: "突击流星全队法术增伤",
  wpn_rapid_ascent: "扶摇物理增伤",
  wpn_rational_farewell: "理性告别攻击",
  wpn_razorhorn: "O.B.J.尖峰增伤",
  wpn_razorhorn_atk: "O.B.J.尖峰攻击",
  wpn_stanza: "悼亡诗异属性队友攻击",
  wpn_star_of_tomorrow_team: "明日之星全队增伤",
  wpn_starry_beach: "沧溟星梦法术易伤",
  wpn_sufferings_end_nat: "苦难的尽头自然增伤",
  wpn_sundered_prince: "破碎君王攻击",
  wpn_sweet_deal_spell: "甜美交易全队法术增伤",
  wpn_type42_burst: "四二式肃阵爆发易伤",
  wpn_type42_self_atk: "四二式肃阵自身攻击",
  wpn_type42_solemn_phalanx_self_spell: "四二式肃阵自身法术增伤",
  wpn_type42_vulnerability: "四二式肃阵脆弱易伤",
  wpn_umbra_of_frigid_eventide_arts: "寒夜幽影技艺强度",
  wpn_umbra_of_frigid_eventide_spell: "寒夜幽影法术增伤",
  wpn_umbral_torch: "黯色火炬灼热与自然增伤",
  wpn_velocitous: "O.B.J.迅极自然增伤",
  wpn_wedge_anomaly: "楔子异常触发法术增伤",
  wpn_wedge_battle: "楔子战技触发法术增伤",
  wpn_white_night_nova_arts: "白夜新星技艺强度",
  wpn_white_night_nova_spell: "白夜新星法术增伤",
  wpn_wild_wanderer: "迷失荒野物理与电磁增伤",
  wulfgard_self_fire: "灼热獠牙火伤",
  wulfgard_team_fire: "狩猎时刻队友火伤",
  xaihi_cryst_vuln: "启动进程寒冷脆弱",
  xaihi_spell_amp: "晶球法术增幅",
  xaihi_ult_cryst_amp: "圣域寒冷增幅",
  xaihi_ult_nat_amp: "圣域自然增幅",
  yvonne_max_crit: "满层连射额外暴伤",
  yvonne_shooter_atk: "冷冻射手攻刃",
  yvonne_shooter_crit: "冷冻射手暴伤",
  yvonne_shooter_rate: "冷冻射手暴击",
  zhuang_fangyi_ignore: "万钧风雷无视电抗",
  zhuang_fangyi_self_pulse_amp: "天地造化电磁增幅",
  arcane_matrix: "破晦阵",
  water_field: "古老图形 水阵",
  si_ink_pool: "笔意真伤池",
};

const MODIFIER_SOURCE_LABELS: Record<string, string> = {
  ...BUFF_KEY_LABELS,
  elem_vuln_amp: "脆弱倍率放大",
  ignore_res: "无视抗性",
  move_extra_dmg: "招式独立增伤",
  panel_all_dmg: "面板全伤",
  panel_attack_dmg: "普攻增伤",
  panel_battle_dmg: "战技增伤",
  panel_broken_dmg: "对失衡增伤",
  panel_combo_dmg: "连携增伤",
  panel_elem_dmg: "面板属性增伤",
  panel_spell_dmg: "面板法术增伤",
  panel_ult_dmg: "终结技增伤",
  status_conduct: "导电易伤",
  status_corrupt: "腐蚀减抗",
  status_fracture: "碎甲易伤",
  suit_aethertech: "轻超域",
  suit_qingbo_stacks: "清波叠层",
  suit_xiranflow_stacks: "壤流叠层",
};

export function formatBuffKey(buffKey: string): string {
  return (
    BUFF_KEY_LABELS[buffKey] ??
    FIELD_KEY_LABELS[buffKey] ??
    DAMAGE_POOL_KEY_LABELS[buffKey] ??
    MODIFIER_SOURCE_LABELS[buffKey] ??
    formatUnknownKeyFallback(buffKey)
  );
}

export function formatModifierSourceLabel(key: string): string {
  return MODIFIER_SOURCE_LABELS[key] ?? formatBuffKey(key);
}

const BADGE_KEY_LABELS: Record<string, string> = {
  active_controller: "驻场主控",
  active_stance: "强化姿态",
  arcane_array: "破晦阵",
  arcane_detonate: "囹圄引爆",
  arcane_matrix: "破晦阵",
  arcane_prison: "囹圄",
  arcane_ult_p2: "诀明",
  arcane_wisd_stance: "阵诀 智",
  ardelia_pickup: "多利影子",
  ardelia_shadow: "多利影子",
  argent_flow_benting: "奔霆",
  argent_flow_yinlei: "殷雷",
  avywenna_spears: "雷枪",
  battle: "持续引导",
  camille_hunt: "追猎",
  camille_ult_hunt: "追猎",
  chen_qianyu_edge: "斩锋",
  combo: "连携技",
  da_pan_prep: "备菜",
  fluorite_bomb: "黏弹",
  forced_controller_lock: "强制驻场",
  hold: "暂缓按技",
  kay_ground_pickup: "地面掉落物",
  kay_held_weapon: "持有武器",
  kay_pickup: "武器或点心",
  kay_weapons: "武器",
  laevatain_molten: "熔火",
  laevatain_twilight: "黄昏",
  last_rite_infusion: "灌注",
  lifeng_link: "连击",
  liino_cancel: "姿态切换",
  liino_high_song: "高歌",
  liino_sing: "演唱",
  mifu_chain_window: "多段派生",
  mifu_s2: "追形",
  mifu_s2_window: "追形二段",
  mifu_s3: "开天",
  mifu_s3_window: "开天三段",
  mimino_cancel: "区域肃清",
  mimino_unit: "守备",
  mimino_unit_active: "守备单元",
  originium_crystal: "结晶",
  pickup: "场地掉落物",
  plunge: "领域下落",
  pogranichnik_oath: "铁誓",
  purrchena_guard: "立盾庇护",
  purrchena_headbutt: "头槌反击",
  rossi_combo_p1: "一段连携",
  rossi_combo_p2: "二段窗",
  si_ink_close: "收笔结算",
  si_ink_open: "起墨",
  si_ink_pool: "笔意",
  si_ink_soul: "墨魂",
  stance: "姿态切换",
  switch_controller: "切换主控",
  tangtang_vortex: "涡流",
  typhoeus_aerial: "浮空连射",
  typhoeus_arrows: "猎矢",
  typhoeus_revelation_8: "满8点启示",
  ult: "终结技",
  ult_p2: "二段终结技",
  ultimate: "持续引导",
  water_field: "水阵",
  xaihi_crystal: "晶球",
  yvonne_instant_heavy: "瞬重击",
  yvonne_rapid: "速射",
  yvonne_ult: "冷冻射手",
  zhuang_fangyi_swords: "青霆剑",
  zhuang_fangyi_ult: "天理合真",
};

const FOLLOWUP_WINDOW_LABELS: Record<string, string> = {
  arcane_detonate: "囹圄引爆",
  arcane_ult_p2: "破晦诀明",
  battle_consume: "追加射击",
  battle_free: "免费战技",
  ardelia_pickup: "多利影子",
  argent_flow_benting: "殷雷奔霆",
  argent_flow_yinlei: "殷雷",
  camille_hunt: "追猎",
  kay_pickup: "地面武器或点心",
  liino_cancel: "演唱姿态中止",
  mifu_s2: "追形二段",
  mifu_s3: "开天三段",
  mimino_cancel: "守备单元肃清",
  pickup: "场地掉落物",
  plunge: "特殊领域下落",
  purrchena_guard: "立盾庇护",
  purrchena_headbutt: "立盾头槌",
  rossi_combo_p2: "燎影二段",
  si_ink_close: "笔意收笔",
  si_ink_open: "笔意起墨",
  ult_p2: "二段终结技",
  zhuang_fangyi_ult: "天理合真",
};

export function hasBadgeLabel(badgeKey: string): boolean {
  return Object.hasOwn(BADGE_KEY_LABELS, badgeKey);
}

export function formatBadgeLabel(badgeKey: string): string {
  return BADGE_KEY_LABELS[badgeKey] ?? formatUnknownKeyFallback(badgeKey);
}

export function formatFollowUpWindowLabel(
  windowKey: string,
  operatorId?: string,
  variantKey?: string,
): string {
  if (variantKey && FOLLOWUP_WINDOW_LABELS[variantKey]) {
    return FOLLOWUP_WINDOW_LABELS[variantKey];
  }
  const op = operatorId ? getCombatOperator(operatorId) : undefined;
  if (windowKey === "battle") {
    return op?.skills.battle.name ?? "战技派生";
  }
  if (windowKey === "combo") {
    return op?.skills.combo.name ?? "连携派生";
  }
  if (windowKey === "ult" || windowKey === "ultimate") {
    return op?.skills.ultimate.name ?? "终结派生";
  }
  return (
    FOLLOWUP_WINDOW_LABELS[windowKey] ??
    BADGE_KEY_LABELS[windowKey] ??
    formatUnknownKeyFallback(windowKey)
  );
}

export function formatBadgeValue(badge: HudBadgeSpec): string {
  switch (badge.badgeKey) {
    case "arcane_ult_p2":
      return "可放";
    case "camille_hunt":
      return "0耗可放";
    case "last_rite_infusion":
      return "待发";
    case "lifeng_link":
      return "强化";
    case "liino_sing":
      return "驻唱";
    case "yvonne_instant_heavy":
      return "就绪";
    case "originium_crystal":
      return badge.value != null
        ? `+${Math.round(badge.value * 100)}%易伤`
        : "+20%易伤";
    case "avywenna_spears":
      return `${badge.stacks ?? 0}支`;
    case "da_pan_prep":
      return `${badge.stacks ?? 0}次`;
    case "kay_weapons":
      return `持${badge.stacks ?? 0}/热${badge.secondaryStacks ?? 0}`;
    case "typhoeus_arrows":
      return `${badge.stacks ?? 0}矢/${badge.secondaryStacks ?? 0}启`;
    case "laevatain_twilight":
    case "liino_high_song":
    case "fluorite_bomb":
    case "mifu_s2":
    case "mifu_s3":
    case "mimino_unit":
    case "rossi_combo_p2":
    case "si_ink_pool":
    case "si_ink_soul":
    case "water_field":
    case "yvonne_rapid":
    case "zhuang_fangyi_ult":
      return badge.remainSec != null ? `${badge.remainSec.toFixed(1)}s` : "";
    default:
      if (badge.stacks != null && badge.maxStacks != null) {
        return `${badge.stacks}/${badge.maxStacks}`;
      }
      if (badge.stacks != null) {
        return `${badge.stacks}层`;
      }
      if (badge.remainSec != null) {
        return `${badge.remainSec.toFixed(1)}s`;
      }
      return "";
  }
}
