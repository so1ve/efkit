import { COMBAT_CATALOG, ELEMENT_LABELS, type CombatElement } from "./catalog";
import type { OperatorCombatLoadout } from "./panel";
import { activeEffects, type SimRuntime } from "./runtime";

export interface OperatorMechanismBadge {
  operatorName: string;
  label: string;
  valueText: string;
  stacks?: number;
  maxStacks?: number;
  remainSec?: number;
  totalSec?: number;
  icon: string;
  element: CombatElement;
  isPrimaryGauge?: boolean;
}

export interface JueP2HudState {
  active: boolean;
  clusterHits: 0 | 1 | 2;
  p2Ready: boolean;
  windowRemainSec: number;
  windowTotalSec: number;
}

export interface ActiveBuffChip {
  id: string;
  label: string;
  icon: string;
  stackText?: string;
  remainSec: number;
  totalSec: number;
  accent: string;
}

export interface StepEnemySnapshot {
  inflictElement: Exclude<CombatElement, "Physical"> | null;
  inflictStacks: number;
  armorBreakStacks: number;
  isStaggered: boolean;
  isFrozen: boolean;
  isBurning: boolean;
  isConduct: boolean;
  conductLevel: number;
  isOmniConduct: boolean;
  isCorrupt: boolean;
  corruptResShred: number;
  fractureBonus: number;
  hasTangWaterField: boolean;
  hasJuePrison: boolean;
  hasJueMatrix: boolean;
  hasJsspsiInkPool: boolean;
  jsspsiInkPoolText: string;
  hasEndminCrystal: boolean;
  hasBoundaBomb: boolean;
  hasMiminoUnit: boolean;
  mingheYinleiStacks: number;
  hasRossiClaw: boolean;
  vulnLabels: string[];
}

export interface StepHudSnapshot {
  poisePct: number;
  enemy: StepEnemySnapshot;
  mechanisms: OperatorMechanismBadge[];
  activeUltDurations: Record<
    string,
    { remainSec: number; totalSec: number; label: string }
  >;
  battleSkillOverride: Record<
    string,
    { icon: string; label: string; highlight: boolean }
  >;
  jueP2?: JueP2HudState;
  hudBuffChips: ActiveBuffChip[];
}

export const EMPTY_ENEMY_SNAPSHOT: StepEnemySnapshot = {
  inflictElement: null,
  inflictStacks: 0,
  armorBreakStacks: 0,
  isStaggered: false,
  isFrozen: false,
  isBurning: false,
  isConduct: false,
  conductLevel: 0,
  isOmniConduct: false,
  isCorrupt: false,
  corruptResShred: 0,
  fractureBonus: 0,
  hasTangWaterField: false,
  hasJuePrison: false,
  hasJueMatrix: false,
  hasJsspsiInkPool: false,
  jsspsiInkPoolText: "",
  hasEndminCrystal: false,
  hasBoundaBomb: false,
  hasMiminoUnit: false,
  mingheYinleiStacks: 0,
  hasRossiClaw: false,
  vulnLabels: [],
};

export const EMPTY_HUD_SNAPSHOT: StepHudSnapshot = {
  poisePct: 0,
  enemy: EMPTY_ENEMY_SNAPSHOT,
  mechanisms: [],
  activeUltDurations: {},
  battleSkillOverride: {},
  hudBuffChips: [],
};

const HUD_ELEM_ACCENT: Record<CombatElement, string> = {
  Physical: "#cbd5e1",
  Fire: "#ff5e36",
  Pulse: "#facc15",
  Cryst: "#25d0e4",
  Natural: "#9be13b",
};

function formatCompactPool(dmg: number): string {
  if (dmg >= 10000) {
    return `${(dmg / 10000).toFixed(dmg >= 100000 ? 0 : 1)}万`;
  }
  if (dmg >= 1000) {
    return `${(dmg / 1000).toFixed(1)}k`;
  }
  return String(Math.max(0, Math.round(dmg)));
}

export function snapshotEnemyState(rt: SimRuntime): StepEnemySnapshot {
  const now = rt.t;
  const hasJsspsiInkPool = rt.jsspsiInkUntil > now;
  const jsspsiInkPoolText = hasJsspsiInkPool
    ? `笔意真伤池 ${Math.round(rt.jsspsiInkRecordedPool / 1000)}k${
        rt.jsspsiSoulActive ? " (墨魂已拉出)" : ""
      }`
    : "";
  const isConduct = rt.conductUntil > now;
  const isCorrupt = rt.corruptUntil > now;
  const vulnLabels: string[] = [];
  for (const v of activeEffects(rt.enemyVulnDebuffs, now)) {
    vulnLabels.push(`${v.label} +${(v.value * 100).toFixed(0)}%`);
  }
  for (const r of activeEffects(rt.enemyResShreds, now)) {
    vulnLabels.push(`${r.label} -${Math.round(r.value)}抗`);
  }

  return {
    inflictElement:
      rt.inflictElem && rt.inflictElem !== "Physical" && rt.inflictStacks > 0
        ? rt.inflictElem
        : null,
    inflictStacks: rt.inflictElem && rt.inflictStacks > 0 ? rt.inflictStacks : 0,
    armorBreakStacks: rt.armorBreakStacks,
    isStaggered: rt.staggerUntil > now,
    isFrozen: rt.frozenUntil > now,
    isBurning: rt.burningUntil > now,
    isConduct,
    conductLevel: isConduct ? rt.conductLevel : 0,
    isOmniConduct: isConduct && rt.mingheOmniConductUntil > now,
    isCorrupt,
    corruptResShred: isCorrupt ? rt.corruptResShred : 0,
    fractureBonus: rt.fractureUntil > now ? rt.fractureBonus : 0,
    hasTangWaterField: rt.tangGraphicUntil > now,
    hasJuePrison: rt.juePrisonUntil > now,
    hasJueMatrix: rt.juePrisonUntil > now || rt.jueArrayUntil > now,
    hasJsspsiInkPool,
    jsspsiInkPoolText,
    hasEndminCrystal: rt.endminCrystal,
    hasBoundaBomb: rt.boundaBombUntil > now,
    hasMiminoUnit: rt.miminoUnitUntil > now,
    mingheYinleiStacks:
      rt.mingheYinleiStacks > 0 && rt.mingheYinleiUntil > now
        ? rt.mingheYinleiStacks
        : 0,
    hasRossiClaw: rt.rossiClawMarkUntil > now,
    vulnLabels,
  };
}

export function collectEnemyBadges(rt: SimRuntime): string[] {
  const e = snapshotEnemyState(rt);
  const out: string[] = [];
  if (e.isStaggered) out.push("失衡易伤 +30%");
  if (e.armorBreakStacks > 0) out.push(`破防 ${e.armorBreakStacks}层`);
  if (e.inflictElement && e.inflictStacks > 0) {
    out.push(`${ELEMENT_LABELS[e.inflictElement]}附着 ${e.inflictStacks}层`);
  }
  if (e.isCorrupt) out.push(`腐蚀 -${e.corruptResShred}全抗`);
  if (e.isBurning) out.push("燃烧");
  if (e.isConduct) {
    out.push(
      e.isOmniConduct
        ? `全伤导电 Lv.${e.conductLevel}`
        : `导电 Lv.${e.conductLevel}`
    );
  }
  if (e.isFrozen) out.push("冻结");
  if (e.fractureBonus > 0) {
    out.push(`碎甲 +${(e.fractureBonus * 100).toFixed(0)}%物易伤`);
  }
  if (e.hasJuePrison) out.push("囹圄 (可提前引爆)");
  if (e.hasTangWaterField) out.push("古老图形 (可下落爆浪)");
  if (e.hasJsspsiInkPool) out.push(e.jsspsiInkPoolText);
  if (e.hasBoundaBomb) out.push("自制炸弹黏附");
  if (e.hasMiminoUnit) out.push("守备单元黏附");
  if (e.hasEndminCrystal) out.push("源石结晶");
  if (e.mingheYinleiStacks > 0) out.push(`殷雷 ${e.mingheYinleiStacks}/12层`);
  if (e.hasRossiClaw) out.push("爪印斫痕 (流血+物/火易伤)");
  out.push(...e.vulnLabels);
  return out;
}

export function snapshotStepHudState(
  rt: SimRuntime,
  squad: readonly OperatorCombatLoadout[],
  mainControlOp?: string
): StepHudSnapshot {
  const now = rt.t;
  const enemy = snapshotEnemyState(rt);
  const mechanisms: OperatorMechanismBadge[] = [];
  const activeUltDurations: StepHudSnapshot["activeUltDurations"] = {};
  const battleSkillOverride: StepHudSnapshot["battleSkillOverride"] = {};
  const hudBuffChips: ActiveBuffChip[] = [];

  const poisePct = enemy.isStaggered
    ? 100
    : Math.max(
        0,
        Math.min(100, (rt.poiseCurrent / Math.max(1, rt.poiseMax)) * 100)
      );

  let jueP2: JueP2HudState | undefined;
  if (squad.some((s) => s.operatorName === "诀")) {
    if (rt.jueP2Ready && rt.jueP2WindowUntil > now) {
      jueP2 = {
        active: true,
        clusterHits: 2,
        p2Ready: true,
        windowRemainSec: Math.max(0, rt.jueP2WindowUntil - now),
        windowTotalSec: 15,
      };
    } else if (rt.jueArrayUntil > now) {
      const hits = Math.min(2, Math.max(0, rt.jueClusterHits)) as 0 | 1 | 2;
      jueP2 = {
        active: true,
        clusterHits: hits,
        p2Ready: hits >= 2,
        windowRemainSec: Math.max(0, rt.jueArrayUntil - now),
        windowTotalSec: 20,
      };
    }
  }

  for (const slot of squad) {
    const nm = slot.operatorName;
    const op = COMBAT_CATALOG.operators[nm];
    if (!op) continue;
    const battleIcon = op.skills.battle.icon;
    const subBattleIcon =
      op.skills.battle.subSkills.find((s) => s.icon)?.icon ?? battleIcon;
    const comboIcon = op.skills.combo.icon;
    const ultIcon = op.skills.ultimate.icon;

    switch (nm) {
      case "祀": {
        if (rt.jsspsiInkUntil > now) {
          const rem = rt.jsspsiInkUntil - now;
          mechanisms.push({
            operatorName: nm,
            label: rt.jsspsiSoulActive ? "墨魂笔意" : "笔意真伤",
            valueText: formatCompactPool(rt.jsspsiInkRecordedPool),
            remainSec: rem,
            totalSec: 20,
            icon: battleIcon,
            element: "Cryst",
            isPrimaryGauge: true,
          });
          if (rt.jsspsiStage === "qimo" || rt.jsspsiStage === "shoubi") {
            battleSkillOverride[nm] = {
              icon: subBattleIcon,
              label: rt.jsspsiStage === "shoubi" ? "收笔" : "起墨",
              highlight: true,
            };
          }
        }
        const inkAmp = activeEffects(rt.teamAmpBuffs, now).find(
          (b) => b.id === "amp:jsspsi_cryst"
        );
        if (inkAmp) {
          activeUltDurations[nm] = {
            remainSec: inkAmp.expiresAt - now,
            totalSec: 12,
            label: "墨龙增幅",
          };
        }
        break;
      }
      case "莱万汀": {
        if (rt.laevatMolten > 0 || nm === mainControlOp) {
          mechanisms.push({
            operatorName: nm,
            label: "熔火",
            valueText: `${rt.laevatMolten}/4`,
            stacks: rt.laevatMolten,
            maxStacks: 4,
            icon: battleIcon,
            element: "Fire",
            isPrimaryGauge: true,
          });
        }
        if (rt.laevatMolten >= 4 || rt.laevatUltUntil > now) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: rt.laevatMolten >= 4 ? "满熔火焚灭" : "魔剑焚灭",
            highlight: true,
          };
        }
        if (rt.laevatUltUntil > now) {
          activeUltDurations[nm] = {
            remainSec: rt.laevatUltUntil - now,
            totalSec: 15,
            label: "黄昏魔剑",
          };
        }
        if (rt.laevatIgnoreFireUntil > now) {
          hudBuffChips.push({
            id: "laevat-ignore-res",
            label: `灼心无视${Math.round(rt.laevatIgnoreFireVal || 20)}火抗`,
            icon: battleIcon,
            remainSec: rt.laevatIgnoreFireUntil - now,
            totalSec: 20,
            accent: "#ff5e36",
          });
        }
        break;
      }
      case "庄方宜": {
        if (rt.zhuangSwords > 0 || nm === mainControlOp) {
          mechanisms.push({
            operatorName: nm,
            label: "青霆剑",
            valueText: `${rt.zhuangSwords}柄`,
            stacks: rt.zhuangSwords,
            maxStacks: 9,
            icon: battleIcon,
            element: "Pulse",
            isPrimaryGauge: true,
          });
        }
        if (rt.zhuangFreeBattleReady) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "免耗3剑惊霆",
            highlight: true,
          };
        }
        if (rt.zhuangUltUntil > now) {
          activeUltDurations[nm] = {
            remainSec: rt.zhuangUltUntil - now,
            totalSec: 15,
            label: "天理合真",
          };
        }
        break;
      }
      case "提弗洛斯": {
        mechanisms.push({
          operatorName: nm,
          label: "启示",
          valueText: `${rt.typhoeaRev}/8`,
          stacks: rt.typhoeaRev,
          maxStacks: 8,
          icon: comboIcon,
          element: "Natural",
          isPrimaryGauge: true,
        });
        if (rt.typhoeaArrows > 0 || nm === mainControlOp) {
          mechanisms.push({
            operatorName: nm,
            label: "猎矢",
            valueText: `${rt.typhoeaArrows}矢`,
            stacks: rt.typhoeaArrows,
            maxStacks: 4,
            icon: battleIcon,
            element: "Natural",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "汤汤": {
        if (rt.tangVortex > 0) {
          mechanisms.push({
            operatorName: nm,
            label: "涡流",
            valueText: `${rt.tangVortex}/2`,
            stacks: rt.tangVortex,
            maxStacks: 2,
            icon: comboIcon,
            element: "Cryst",
            isPrimaryGauge: nm === mainControlOp,
          });
        }
        if (rt.tangGraphicUntil > now) {
          activeUltDurations[nm] = {
            remainSec: rt.tangGraphicUntil - now,
            totalSec: 4,
            label: "古老图形",
          };
        }
        break;
      }
      case "别礼": {
        if (rt.lastriteInfusionUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "低温灌注",
            valueText: "灌注",
            remainSec: rt.lastriteInfusionUntil - now,
            totalSec: 15,
            icon: battleIcon,
            element: "Cryst",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "小刻": {
        if (rt.sweetpieHotNature > 0 || nm === mainControlOp) {
          mechanisms.push({
            operatorName: nm,
            label: "热切天性",
            valueText: `${rt.sweetpieHotNature}/3`,
            stacks: rt.sweetpieHotNature,
            maxStacks: 3,
            icon: battleIcon,
            element: "Natural",
            isPrimaryGauge: true,
          });
        }
        mechanisms.push({
          operatorName: nm,
          label: "武器库",
          valueText: `${rt.sweetpieWeaponsHeld}/3`,
          stacks: rt.sweetpieWeaponsHeld,
          maxStacks: 3,
          icon: comboIcon,
          element: "Natural",
          isPrimaryGauge: nm === mainControlOp,
        });
        break;
      }
      case "骏卫": {
        if (rt.pograniOaths > 0) {
          mechanisms.push({
            operatorName: nm,
            label: "铁誓",
            valueText: `${rt.pograniOaths}/5`,
            stacks: rt.pograniOaths,
            maxStacks: 5,
            icon: ultIcon,
            element: "Physical",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "艾维文娜": {
        if (rt.avywenLances > 0 || rt.avywenStrongLance) {
          mechanisms.push({
            operatorName: nm,
            label: rt.avywenStrongLance ? "强雷枪" : "雷枪",
            valueText: rt.avywenStrongLance
              ? `${rt.avywenLances}+强`
              : `${rt.avywenLances}支`,
            stacks: rt.avywenLances,
            maxStacks: 6,
            icon: comboIcon,
            element: "Pulse",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "卡缪": {
        if (rt.camilleBloodStacks > 0) {
          mechanisms.push({
            operatorName: nm,
            label: "血涌",
            valueText: `${rt.camilleBloodStacks}/5`,
            stacks: rt.camilleBloodStacks,
            maxStacks: 5,
            icon: comboIcon,
            element: "Fire",
            isPrimaryGauge: true,
          });
        }
        if (rt.camilleHuntReadyUntil > now) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "追猎",
            highlight: true,
          };
          activeUltDurations[nm] = {
            remainSec: rt.camilleHuntReadyUntil - now,
            totalSec: 12,
            label: "追猎窗口",
          };
        }
        break;
      }
      case "弭弗": {
        const curStage =
          rt.mifuStage > 1 && rt.mifuStageUntil > now ? rt.mifuStage : 1;
        if (curStage > 1 || nm === mainControlOp) {
          const stName =
            curStage === 3 ? "开天" : curStage === 2 ? "追形" : "断云";
          const stIcon =
            curStage === 3
              ? (op.skills.battle.subSkills[2]?.icon ??
                "/images/skills/icon_skill_mifu_03.png")
              : curStage === 2
                ? (op.skills.battle.subSkills[1]?.icon ??
                  "/images/skills/icon_skill_mifu_02.png")
                : battleIcon;
          mechanisms.push({
            operatorName: nm,
            label: "清波三艺",
            valueText: stName,
            stacks: curStage,
            maxStacks: 3,
            ...(curStage > 1
              ? { remainSec: rt.mifuStageUntil - now, totalSec: 12 }
              : {}),
            icon: stIcon,
            element: "Physical",
            isPrimaryGauge: true,
          });
          if (curStage > 1) {
            battleSkillOverride[nm] = {
              icon: stIcon,
              label: stName,
              highlight: true,
            };
          }
        }
        break;
      }
      case "明河": {
        if (rt.mingheYinleiStacks > 0 && rt.mingheYinleiUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "殷雷",
            valueText: `${rt.mingheYinleiStacks}/12`,
            stacks: rt.mingheYinleiStacks,
            maxStacks: 12,
            icon: ultIcon,
            element: "Pulse",
            isPrimaryGauge: true,
          });
        }
        if (rt.mingheEnhancedUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "奔霆就绪",
            valueText: "奔霆",
            remainSec: rt.mingheEnhancedUntil - now,
            totalSec: 15,
            icon: subBattleIcon,
            element: "Pulse",
            isPrimaryGauge: true,
          });
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "奔霆",
            highlight: true,
          };
        }
        break;
      }
      case "洛茜": {
        if (rt.rossiCombo2Until > now) {
          mechanisms.push({
            operatorName: nm,
            label: "燎影二段",
            valueText: "二段",
            remainSec: rt.rossiCombo2Until - now,
            totalSec: 4.5,
            icon: comboIcon,
            element: "Physical",
            isPrimaryGauge: true,
          });
        }
        if (rt.rossiClawMarkUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "爪印斫痕",
            valueText: "斫痕",
            remainSec: rt.rossiClawMarkUntil - now,
            totalSec: 25,
            icon: battleIcon,
            element: "Fire",
            isPrimaryGauge: nm === mainControlOp,
          });
        }
        break;
      }
      case "噗切娜": {
        if (rt.purrcheCounterUntil > now) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "头槌反击",
            highlight: true,
          };
        }
        break;
      }
      case "梨诺": {
        if (rt.liinoHighSongUntil > now) {
          activeUltDurations[nm] = {
            remainSec: rt.liinoHighSongUntil - now,
            totalSec: 15,
            label: "高歌姿态",
          };
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "姿态中止",
            highlight: true,
          };
        } else if (rt.liinoSingingUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "演唱姿态",
            valueText: "演唱",
            remainSec: Math.min(30, rt.liinoSingingUntil - now),
            totalSec: 30,
            icon: battleIcon,
            element: "Pulse",
            isPrimaryGauge: nm === mainControlOp,
          });
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "姿态中止",
            highlight: false,
          };
        }
        break;
      }
      case "伊冯": {
        if (rt.yvonneUltUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "小嘀嗒叠暴",
            valueText: `${rt.yvonneUltStacks}/10`,
            stacks: rt.yvonneUltStacks,
            maxStacks: 10,
            remainSec: rt.yvonneUltUntil - now,
            totalSec: 7,
            icon: ultIcon,
            element: "Cryst",
            isPrimaryGauge: true,
          });
          activeUltDurations[nm] = {
            remainSec: rt.yvonneUltUntil - now,
            totalSec: 7,
            label: "冷冻射手",
          };
        } else if (rt.yvonneInstantHeavy) {
          mechanisms.push({
            operatorName: nm,
            label: "科技连击",
            valueText: "瞬重",
            stacks: 1,
            maxStacks: 1,
            icon: op.skills.attack.icon,
            element: "Cryst",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "赛希": {
        if (rt.xaihiCrystalCharges > 0) {
          mechanisms.push({
            operatorName: nm,
            label: "支援晶体",
            valueText: `${rt.xaihiCrystalCharges}/2`,
            stacks: rt.xaihiCrystalCharges,
            maxStacks: 2,
            icon: battleIcon,
            element: "Cryst",
          });
        }
        const seraphAmp = activeEffects(rt.teamAmpBuffs, now).find(
          (b) => b.id === "amp:seraph_ult"
        );
        if (seraphAmp) {
          activeUltDurations[nm] = {
            remainSec: seraphAmp.expiresAt - now,
            totalSec: 12,
            label: "栈溢出",
          };
        }
        break;
      }
      case "安塔尔": {
        const antalAmp = activeEffects(rt.teamAmpBuffs, now).find(
          (b) => b.id === "amp:antal_ult"
        );
        if (antalAmp) {
          activeUltDurations[nm] = {
            remainSec: antalAmp.expiresAt - now,
            totalSec: 12,
            label: "超频时刻",
          };
        }
        break;
      }
      case "洁尔佩塔": {
        const agVul = activeEffects(rt.enemyVulnDebuffs, now).find(
          (b) => b.id === "vuln:aglina_ult"
        );
        if (agVul) {
          activeUltDurations[nm] = {
            remainSec: agVul.expiresAt - now,
            totalSec: 8,
            label: "重力场",
          };
        }
        break;
      }
      case "米米诺": {
        if (rt.miminoUnitUntil > now) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "区域肃清",
            highlight: true,
          };
        }
        const miminoAmp = activeEffects(rt.teamAmpBuffs, now).find(
          (b) => b.id === "amp:mimino_phy"
        );
        if (miminoAmp) {
          activeUltDurations[nm] = {
            remainSec: miminoAmp.expiresAt - now,
            totalSec: 15,
            label: "守备增幅",
          };
        }
        break;
      }
      case "管理员": {
        if (rt.endminCrystal) {
          mechanisms.push({
            operatorName: nm,
            label: "源石结晶",
            valueText: "结晶",
            stacks: 1,
            maxStacks: 1,
            icon: comboIcon,
            element: "Physical",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "诀": {
        if (jueP2?.active) {
          mechanisms.push({
            operatorName: nm,
            label: jueP2.p2Ready ? "破晦诀明" : "破晦集束",
            valueText: jueP2.p2Ready ? "二段" : `${jueP2.clusterHits}/2`,
            stacks: jueP2.clusterHits,
            maxStacks: 2,
            remainSec: jueP2.windowRemainSec,
            totalSec: jueP2.windowTotalSec,
            icon:
              op.skills.ultimate.subSkills.find((s) => s.icon)?.icon ?? ultIcon,
            element: "Natural",
            isPrimaryGauge: nm === mainControlOp,
          });
        }
        break;
      }
    }
  }

  if (rt.lifengComboBuff) {
    hudBuffChips.push({
      id: "combo-enhance",
      label: "连击（下次战技+30% / 终结+20%）",
      icon: "/images/status/icon_term_ba_combo.png",
      remainSec: 15,
      totalSec: 15,
      accent: "#ebe028",
    });
  }

  const mainOp = mainControlOp ?? squad[0]?.operatorName ?? "";
  for (const slot of squad) {
    const nm = slot.operatorName;
    const op = COMBAT_CATALOG.operators[nm];
    if (!op) continue;
    const yinglong = rt.nextComboStacks[nm] ?? 0;
    if (yinglong > 0 && (nm === mainOp || hudBuffChips.length < 5)) {
      hudBuffChips.push({
        id: `yinglong-${nm}`,
        label: `${nm} 应龙之锐 (${yinglong}层)`,
        icon: op.skills.combo.icon,
        stackText: String(yinglong),
        remainSec: 15,
        totalSec: 15,
        accent: HUD_ELEM_ACCENT[op.element],
      });
    }
    const bonecrush = rt.nextBattleStacks[nm] ?? 0;
    if (bonecrush > 0) {
      hudBuffChips.push({
        id: `bonecrush-${nm}`,
        label: `${nm} 碾骨重压 (${bonecrush}层)`,
        icon: op.skills.battle.icon,
        stackText: String(bonecrush),
        remainSec: 15,
        totalSec: 15,
        accent: "#e3c19a",
      });
    }
  }

  for (const amp of activeEffects(rt.teamAmpBuffs, now)) {
    const ownerOp = amp.owner ? COMBAT_CATALOG.operators[amp.owner] : undefined;
    hudBuffChips.push({
      id: amp.id,
      label: `${amp.label} +${Math.round(amp.value * 100)}%`,
      icon:
        ownerOp?.skills.ultimate.icon ?? "/images/status/icon_term_ba_combo.png",
      remainSec: amp.expiresAt - now,
      totalSec: 12,
      accent:
        amp.element && amp.element !== "All" && amp.element !== "Spell"
          ? HUD_ELEM_ACCENT[amp.element]
          : "#38bdf8",
    });
  }

  for (const td of activeEffects(rt.teamDmgBuffs, now)) {
    if (hudBuffChips.length >= 7) break;
    const stackMatch = /\((\d+)层\)/.exec(td.label);
    hudBuffChips.push({
      id: td.id,
      label: `${td.label} +${Math.round(td.value * 100)}%`,
      icon: "/images/status/icon_term_ba_combo.png",
      stackText: stackMatch ? stackMatch[1] : undefined,
      remainSec: td.expiresAt - now,
      totalSec: 15,
      accent: "#ebe028",
    });
  }

  for (const sb of [
    ...activeEffects(rt.selfAtkBuffs, now),
    ...activeEffects(rt.selfDmgBuffs, now),
  ]) {
    if (hudBuffChips.length >= 8) break;
    if (sb.owner !== mainOp) continue;
    const ownerOp = COMBAT_CATALOG.operators[mainOp];
    const stackMatch = /\((\d+)层\)/.exec(sb.label);
    hudBuffChips.push({
      id: sb.id,
      label: `${sb.label} +${Math.round(sb.value * 100)}%`,
      icon: ownerOp?.skills.battle.icon ?? "/images/status/icon_term_ba_combo.png",
      stackText: stackMatch ? stackMatch[1] : undefined,
      remainSec: sb.expiresAt - now,
      totalSec: 15,
      accent: ownerOp ? HUD_ELEM_ACCENT[ownerOp.element] : "#cbd5e1",
    });
  }

  return {
    poisePct,
    enemy,
    mechanisms,
    activeUltDurations,
    battleSkillOverride,
    ...(jueP2 ? { jueP2 } : {}),
    hudBuffChips: hudBuffChips.slice(0, 7),
  };
}
