import { describe, expect, it } from "vitest";
import { overlapsBox, suppressOverlappingDetections } from "#lib/domains/vision/detector";
import {
  decodeBadgeDigits,
  extractConnectedBlobs,
  scoreGlyphPatch,
} from "#lib/domains/vision/ocr-digits";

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
});
