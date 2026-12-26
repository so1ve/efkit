import { describe, expect, it } from "vitest";
import { overlapsBox, suppressOverlappingDetections } from "#lib/domains/vision/detector";
import {
  decodeBadgeDigits,
  extractConnectedBlobs,
  scoreGlyphPatch,
} from "#lib/domains/vision/ocr-digits";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import {
  isBetterInventoryHit,
  isBetterRosterHit,
  mergeInventoryHits,
  mergeRosterHits,
  resolveInventoryBadgeValue,
  resolveRosterLevelBadge,
  resolveTcredsBadgeValue,
  type RecognizedInventoryHit,
  type RecognizedRosterHit,
} from "#lib/domains/vision/scanner";

describe("vision pure geometry & digit OCR helpers", () => {
  it("detects overlapping boxes and keeps higher-scoring detections in NMS", () => {
    const a = { x: 10, y: 10, size: 40, score: 0.92, templateId: "a" };
    const b = { x: 14, y: 12, size: 40, score: 0.78, templateId: "b" };
    const c = { x: 120, y: 10, size: 40, score: 0.85, templateId: "c" };

    expect(overlapsBox(a.x, a.y, a.size, b.x, b.y, b.size)).toBe(true);
    expect(overlapsBox(a.x, a.y, a.size, c.x, c.y, c.size)).toBe(false);

    const kept = suppressOverlappingDetections([b, a, c], false);
    expect(kept.map((x) => x.templateId)).toEqual(["a", "c"]);
  });

  it("extracts distinct connected digit blobs, scores glyphs, and decodes badge numbers", () => {
    // 40x24 binary mask with two separated 6x12 vertical bars (x=6..11 and x=22..27, y=5..16)
    const w = 40;
    const h = 24;
    const mask = new Uint8Array(w * h);
    for (let y = 5; y <= 16; y++) {
      for (let x = 6; x <= 11; x++) mask[y * w + x] = 1;
      for (let x = 22; x <= 27; x++) mask[y * w + x] = 1;
    }
    const blobs = extractConnectedBlobs(mask, w, h);
    expect(blobs.length).toBe(2);
    expect(blobs[0].x1).toBe(6);
    expect(blobs[1].x1).toBe(22);

    const g1 = new Float32Array([1, 0, 1, 0, 1, 1, 0, 0]);
    const g2 = new Float32Array([0, 1, 0, 1, 0, 0, 1, 1]);
    const scored = scoreGlyphPatch(g1, [
      { digit: 8, bitmap: g1 },
      { digit: 1, bitmap: g2 },
    ]);
    expect(scored.digit).toBe(8);
    expect(scored.corr).toBeGreaterThan(0);

    const decoded = decodeBadgeDigits(
      [
        { x1: 6, y1: 5, x2: 11, y2: 16, w: 6, h: 12, area: 72, digit: 8, corr: 0.9 },
        { x1: 14, y1: 5, x2: 19, y2: 16, w: 6, h: 12, area: 72, digit: 0, corr: 0.88 },
      ],
      90,
    );
    expect(decoded?.value).toBe(80);
  });

  it("A-P0-2: decodes 6-digit raw T-Creds and decimal 万 badges accurately", () => {
    // 6-digit raw T-Creds: 425000
    const rawSix = decodeBadgeDigits(
      [4, 2, 5, 0, 0, 0].map((digit, i) => ({
        x1: 4 + i * 8,
        y1: 4,
        x2: 9 + i * 8,
        y2: 15,
        w: 6,
        h: 12,
        area: 72,
        digit,
        corr: 0.9,
      })),
      99_999_999,
    );
    expect(rawSix?.value).toBe(425_000);
    expect(rawSix?.unitSuffix).toBeNull();

    // Decimal with trailing "万" glyph: 42.5万
    const digits425 = [
      { x1: 4, y1: 4, x2: 9, y2: 15, w: 6, h: 12, area: 72, digit: 4, corr: 0.9 },
      { x1: 12, y1: 4, x2: 17, y2: 15, w: 6, h: 12, area: 72, digit: 2, corr: 0.9 },
      { x1: 23, y1: 4, x2: 28, y2: 15, w: 6, h: 12, area: 72, digit: 5, corr: 0.9 },
    ];
    const dotBlob = { x1: 19, y1: 13, x2: 21, y2: 15, w: 3, h: 3, area: 9 };
    const wanBlob = { x1: 31, y1: 4, x2: 41, y2: 15, w: 11, h: 12, area: 60 };
    const parsedWan = decodeBadgeDigits(digits425, 99_999_999, [...digits425, dotBlob, wanBlob]);
    expect(parsedWan?.value).toBe(42.5);
    expect(parsedWan?.unitSuffix).toBe("wan");
  });

  it("A-P0-2: converts T-Creds raw vs 万 accurately and leaves unrecognized counts/levels unselected", () => {
    // Raw 25000 T-Creds => 2.5 万 (not 25000 万!)
    expect(resolveTcredsBadgeValue({ value: 25_000, confidence: "high", unitSuffix: null })).toEqual({
      count: 2.5,
      countRecognized: true,
      countConfidence: "high",
      selected: true,
    });

    // Explicit 42.5万 => 42.5 万
    expect(resolveTcredsBadgeValue({ value: 42.5, confidence: "high", unitSuffix: "wan" })).toEqual({
      count: 42.5,
      countRecognized: true,
      countConfidence: "high",
      selected: true,
    });

    // Ambiguous small integer without 万 suffix => unselected, low confidence
    const ambiguous = resolveTcredsBadgeValue({ value: 42, confidence: "high", unitSuffix: null });
    expect(ambiguous.selected).toBe(false);
    expect(ambiguous.countRecognized).toBe(false);
    expect(ambiguous.countConfidence).toBe("low");

    // Unrecognized inventory item count => unselected, count 0 (never 1!)
    expect(
      resolveInventoryBadgeValue("item_char_skill_level_1_6", {
        value: null,
        confidence: "low",
        unitSuffix: null,
      }),
    ).toEqual({
      count: 0,
      countRecognized: false,
      countConfidence: "low",
      selected: false,
    });

    // Unrecognized operator level => unselected, neutral Lv.1 E0 (never Lv.80 E4!)
    expect(resolveRosterLevelBadge({ value: null, confidence: "low" })).toEqual({
      level: 1,
      elite: 0,
      levelRecognized: false,
      levelConfidence: "low",
      selected: false,
    });
  });

  it("P1-14: prioritizes recognized & high-confidence badges over edge-cropped matchScore and preserves recognized/edited hits across pastes", () => {
    const croppedInv: RecognizedInventoryHit = {
      itemId: "item_char_skill_level_7_12",
      name: "高阶棱柱",
      icon: "icon",
      rarity: 5,
      unit: "个",
      count: 0,
      countRecognized: false,
      countConfidence: "low",
      matchScore: 0.93,
      cropDataUrl: "data:image/png;base64,cropped",
      selected: false,
    };
    const recognizedInv: RecognizedInventoryHit = {
      ...croppedInv,
      count: 145,
      countRecognized: true,
      countConfidence: "high",
      matchScore: 0.88,
      cropDataUrl: "data:image/png;base64,full",
      selected: true,
    };

    expect(isBetterInventoryHit(recognizedInv, croppedInv)).toBe(true);
    expect(isBetterInventoryHit(croppedInv, recognizedInv)).toBe(false);

    // Consecutive paste: recognized hit first, then edge-cropped hit -> keeps recognized count=145 & selected=true
    const afterCroppedPaste = mergeInventoryHits([recognizedInv], [croppedInv]);
    expect(afterCroppedPaste[0]?.count).toBe(145);
    expect(afterCroppedPaste[0]?.countRecognized).toBe(true);
    expect(afterCroppedPaste[0]?.selected).toBe(true);

    // Consecutive paste: user manually edited an unrecognized hit -> subsequent paste never overwrites user edit
    const userEditedInv: RecognizedInventoryHit = {
      ...croppedInv,
      count: 77,
      countRecognized: true,
      countConfidence: "high",
      selected: true,
      userEdited: true,
    };
    const afterNewScanOnEdited = mergeInventoryHits(
      [userEditedInv],
      [{ ...recognizedInv, count: 145, matchScore: 0.99 }],
    );
    expect(afterNewScanOnEdited[0]?.count).toBe(77);
    expect(afterNewScanOnEdited[0]?.selected).toBe(true);

    // Same guarantees for roster multi-screenshot & paste deduplication
    const croppedOp: RecognizedRosterHit = {
      operatorId: OPERATOR_ID.laevatain,
      rarity: 6,
      level: 1,
      elite: 0,
      levelRecognized: false,
      levelConfidence: "low",
      matchScore: 0.94,
      cropDataUrl: "data:image/png;base64,cropped",
      selected: false,
    };
    const recognizedOp: RecognizedRosterHit = {
      ...croppedOp,
      level: 90,
      elite: 4,
      levelRecognized: true,
      levelConfidence: "high",
      matchScore: 0.89,
      selected: true,
    };
    expect(isBetterRosterHit(recognizedOp, croppedOp)).toBe(true);
    expect(isBetterRosterHit(croppedOp, recognizedOp)).toBe(false);
    expect(mergeRosterHits([recognizedOp], [croppedOp])[0]).toMatchObject({
      level: 90,
      elite: 4,
      selected: true,
    });
  });
});
