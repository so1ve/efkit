import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { scanImageWithTemplates } from "#lib/domains/vision/detector";
import { readBadgeNumber } from "#lib/domains/vision/ocr-digits";
import {
  mergeInventoryHits,
  mergeRosterHits,
  scanInventoryScreenshot,
  scanRosterScreenshot,
  type RecognizedInventoryHit,
  type RecognizedRosterHit,
} from "#lib/domains/vision/scanner";
import { TPL_SIZE, type MaskedTemplate } from "#lib/domains/vision/templates";

/**
 * Minimal in-memory RGBA canvas & ImageBitmap test double for Node Vitest
 * so vision tests exercise the real production pipelines (`readBadgeNumber`,
 * `scanImageWithTemplates`, `scanInventoryScreenshot`, `scanRosterScreenshot`,
 * `mergeInventoryHits`, `mergeRosterHits`) without exporting private helpers.
 */
interface FakeBitmap {
  width: number;
  height: number;
  data: Uint8ClampedArray;
  close(): void;
}

const blobBitmaps = new WeakMap<Blob, FakeBitmap>();

function parseCssColor(color: string): [number, number, number, number] {
  const c = color.trim().toLowerCase();
  if (c === "#fff" || c === "#ffffff") return [255, 255, 255, 255];
  if (c === "#000" || c === "#000000") return [0, 0, 0, 255];
  if (c.startsWith("#") && c.length === 7) {
    return [
      Number.parseInt(c.slice(1, 3), 16),
      Number.parseInt(c.slice(3, 5), 16),
      Number.parseInt(c.slice(5, 7), 16),
      255,
    ];
  }
  return [0, 0, 0, 255];
}

class FakeOffscreenCanvas {
  private _width: number;
  private _height: number;
  data: Uint8ClampedArray;
  private ctx: FakeContext2D;

  constructor(width: number, height: number) {
    this._width = Math.max(1, Math.round(width));
    this._height = Math.max(1, Math.round(height));
    this.data = new Uint8ClampedArray(this._width * this._height * 4);
    this.ctx = new FakeContext2D(this);
  }

  get width(): number {
    return this._width;
  }

  set width(val: number) {
    this._width = Math.max(1, Math.round(val));
    this.data = new Uint8ClampedArray(this._width * this._height * 4);
  }

  get height(): number {
    return this._height;
  }

  set height(val: number) {
    this._height = Math.max(1, Math.round(val));
    this.data = new Uint8ClampedArray(this._width * this._height * 4);
  }

  getContext(): FakeContext2D {
    return this.ctx;
  }

  async convertToBlob(opts?: { type?: string }): Promise<Blob> {
    const blob = new Blob([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], {
      type: opts?.type ?? "image/png",
    });
    blobBitmaps.set(blob, {
      width: this._width,
      height: this._height,
      data: new Uint8ClampedArray(this.data),
      close() {},
    });
    return blob;
  }
}

class FakeContext2D {
  fillStyle = "#000";
  font = "";
  textBaseline = "top";

  constructor(private readonly canvas: FakeOffscreenCanvas) {}

  clearRect(x: number, y: number, w: number, h: number): void {
    const x0 = Math.max(0, Math.floor(x));
    const y0 = Math.max(0, Math.floor(y));
    const x1 = Math.min(this.canvas.width, Math.ceil(x + w));
    const y1 = Math.min(this.canvas.height, Math.ceil(y + h));
    for (let py = y0; py < y1; py++) {
      for (let px = x0; px < x1; px++) {
        const o = (py * this.canvas.width + px) * 4;
        this.canvas.data[o] = 0;
        this.canvas.data[o + 1] = 0;
        this.canvas.data[o + 2] = 0;
        this.canvas.data[o + 3] = 0;
      }
    }
  }

  fillRect(x: number, y: number, w: number, h: number): void {
    const [r, g, b, a] = parseCssColor(this.fillStyle);
    const x0 = Math.max(0, Math.floor(x));
    const y0 = Math.max(0, Math.floor(y));
    const x1 = Math.min(this.canvas.width, Math.ceil(x + w));
    const y1 = Math.min(this.canvas.height, Math.ceil(y + h));
    for (let py = y0; py < y1; py++) {
      for (let px = x0; px < x1; px++) {
        const o = (py * this.canvas.width + px) * 4;
        this.canvas.data[o] = r;
        this.canvas.data[o + 1] = g;
        this.canvas.data[o + 2] = b;
        this.canvas.data[o + 3] = a;
      }
    }
  }

  fillText(): void {
    // Font rendering is omitted in Node; BITMAP_GLYPHS provides deterministic glyph templates.
  }

  createImageData(w: number, h: number): { width: number; height: number; data: Uint8ClampedArray } {
    return { width: w, height: h, data: new Uint8ClampedArray(w * h * 4) };
  }

  getImageData(
    sx: number,
    sy: number,
    sw: number,
    sh: number,
  ): { width: number; height: number; data: Uint8ClampedArray } {
    const out = new Uint8ClampedArray(sw * sh * 4);
    for (let y = 0; y < sh; y++) {
      const cy = sy + y;
      if (cy < 0 || cy >= this.canvas.height) continue;
      for (let x = 0; x < sw; x++) {
        const cx = sx + x;
        if (cx < 0 || cx >= this.canvas.width) continue;
        const srcO = (cy * this.canvas.width + cx) * 4;
        const dstO = (y * sw + x) * 4;
        out[dstO] = this.canvas.data[srcO];
        out[dstO + 1] = this.canvas.data[srcO + 1];
        out[dstO + 2] = this.canvas.data[srcO + 2];
        out[dstO + 3] = this.canvas.data[srcO + 3];
      }
    }
    return { width: sw, height: sh, data: out };
  }

  putImageData(img: { width: number; height: number; data: Uint8ClampedArray }, dx: number, dy: number): void {
    for (let y = 0; y < img.height; y++) {
      const cy = dy + y;
      if (cy < 0 || cy >= this.canvas.height) continue;
      for (let x = 0; x < img.width; x++) {
        const cx = dx + x;
        if (cx < 0 || cx >= this.canvas.width) continue;
        const srcO = (y * img.width + x) * 4;
        const dstO = (cy * this.canvas.width + cx) * 4;
        this.canvas.data[dstO] = img.data[srcO];
        this.canvas.data[dstO + 1] = img.data[srcO + 1];
        this.canvas.data[dstO + 2] = img.data[srcO + 2];
        this.canvas.data[dstO + 3] = img.data[srcO + 3];
      }
    }
  }

  drawImage(
    src: FakeOffscreenCanvas | FakeBitmap,
    a: number,
    b: number,
    c?: number,
    d?: number,
    e?: number,
    f?: number,
    g?: number,
    h?: number,
  ): void {
    let sx = 0,
      sy = 0,
      sw = src.width,
      sh = src.height,
      dx = a,
      dy = b,
      dw = c ?? src.width,
      dh = d ?? src.height;
    if (e !== undefined && f !== undefined && g !== undefined && h !== undefined) {
      sx = a;
      sy = b;
      sw = c!;
      sh = d!;
      dx = e;
      dy = f;
      dw = g;
      dh = h;
    }
    const x0 = Math.max(0, Math.floor(dx));
    const y0 = Math.max(0, Math.floor(dy));
    const x1 = Math.min(this.canvas.width, Math.ceil(dx + dw));
    const y1 = Math.min(this.canvas.height, Math.ceil(dy + dh));
    for (let py = y0; py < y1; py++) {
      const fy = ((py + 0.5 - dy) / Math.max(1e-6, dh)) * sh + sy - 0.5;
      const iy0 = Math.max(0, Math.min(src.height - 1, Math.floor(fy)));
      const iy1 = Math.min(src.height - 1, iy0 + 1);
      const wy = Math.max(0, Math.min(1, fy - iy0));
      for (let px = x0; px < x1; px++) {
        const fx = ((px + 0.5 - dx) / Math.max(1e-6, dw)) * sw + sx - 0.5;
        const ix0 = Math.max(0, Math.min(src.width - 1, Math.floor(fx)));
        const ix1 = Math.min(src.width - 1, ix0 + 1);
        const wx = Math.max(0, Math.min(1, fx - ix0));

        const o00 = (iy0 * src.width + ix0) * 4;
        const o10 = (iy0 * src.width + ix1) * 4;
        const o01 = (iy1 * src.width + ix0) * 4;
        const o11 = (iy1 * src.width + ix1) * 4;
        const dstO = (py * this.canvas.width + px) * 4;
        for (let ch = 0; ch < 4; ch++) {
          const top = src.data[o00 + ch] * (1 - wx) + src.data[o10 + ch] * wx;
          const bot = src.data[o01 + ch] * (1 - wx) + src.data[o11 + ch] * wx;
          this.canvas.data[dstO + ch] = Math.round(top * (1 - wy) + bot * wy);
        }
      }
    }
  }
}

const TEST_DIGITS: Record<string, readonly string[]> = {
  "0": ["01111110", "11100111", "11000011", "11000011", "11000011", "11000011", "11000011", "11000011", "11000011", "11000011", "11100111", "01111110"],
  "1": ["00011100", "00111100", "01111100", "00011100", "00011100", "00011100", "00011100", "00011100", "00011100", "00011100", "01111111", "01111111"],
  "2": ["01111110", "11100111", "11000011", "00000011", "00000110", "00001100", "00011000", "00110000", "01100000", "11000000", "11111111", "11111111"],
  "3": ["01111110", "11100111", "00000011", "00000011", "00011110", "00011110", "00000011", "00000011", "00000011", "11000011", "11100111", "01111110"],
  "4": ["00001110", "00011110", "00110110", "01100110", "11000110", "11000110", "11111111", "11111111", "00000110", "00000110", "00000110", "00000110"],
  "5": ["11111111", "11111111", "11000000", "11000000", "11111110", "11100111", "00000011", "00000011", "00000011", "11000011", "11100111", "01111110"],
  "6": ["00111110", "01100111", "11000000", "11000000", "11111110", "11100111", "11000011", "11000011", "11000011", "11000011", "11100111", "01111110"],
  "7": ["11111111", "11111111", "00000011", "00000110", "00001100", "00001100", "00011000", "00011000", "00110000", "00110000", "00110000", "00110000"],
  "8": ["01111110", "11100111", "11000011", "11000011", "01111110", "01111110", "11000011", "11000011", "11000011", "11000011", "11100111", "01111110"],
  "9": ["01111110", "11100111", "11000011", "11000011", "11000011", "11100111", "01111111", "00000011", "00000011", "00000011", "11100110", "01111100"],
  "万": [
    "1111111111",
    "0000110000",
    "0000110000",
    "0000111110",
    "0000110010",
    "0000110010",
    "0001100010",
    "0001100010",
    "0011000010",
    "0110000110",
    "1100011100",
    "0000000000",
  ],
};

function drawBadgeText(
  ctx: {
    fillStyle: string | CanvasGradient | CanvasPattern;
    fillRect(x: number, y: number, w: number, h: number): void;
  },
  text: string,
  startX: number,
  startY: number,
  px = 1,
): void {
  ctx.fillStyle = "#fff";
  let x = startX;
  for (const ch of text) {
    if (ch === ".") {
      ctx.fillRect(x, startY + 10 * px, 2 * px, 2 * px);
      x += 3 * px;
      continue;
    }
    const rows = TEST_DIGITS[ch];
    if (!rows) continue;
    for (let r = 0; r < rows.length; r++) {
      for (let c = 0; c < rows[r].length; c++) {
        if (rows[r][c] === "1") {
          ctx.fillRect(x + c * px, startY + r * px, px, px);
        }
      }
    }
    x += (rows[0].length + 2) * px;
  }
}

function hashSeed(input: string): number {
  let h = 2166136261;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

/**
 * Generates a high-contrast 2D RGB texture uniquely keyed by `seedText` so
 * template matching distinguishes every catalog item/operator deterministically.
 * When `leaveBadgeBand` is true (item icons), leaves the bottom footer band
 * transparent (matching game inventory tiles where the count badge sits).
 */
function makePatternBitmap(
  seedText: string,
  size = 40,
  leaveBadgeBand = false,
): FakeBitmap {
  const data = new Uint8ClampedArray(size * size * 4);
  let state = hashSeed(seedText) || 1;
  const nextByte = () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return (state >>> 24) & 0xff;
  };
  const cell = 4;
  const grid = Math.ceil(size / cell);
  const colors = new Uint8Array(grid * grid * 3);
  for (let i = 0; i < colors.length; i++) {
    colors[i] = nextByte();
  }
  const activeHeight = leaveBadgeBand ? Math.floor(size * 0.65) : size;
  for (let y = 0; y < activeHeight; y++) {
    for (let x = 0; x < size; x++) {
      const ci = (Math.floor(y / cell) * grid + Math.floor(x / cell)) * 3;
      const o = (y * size + x) * 4;
      data[o] = colors[ci];
      data[o + 1] = colors[ci + 1];
      data[o + 2] = colors[ci + 2];
      data[o + 3] = 255;
    }
  }
  return { width: size, height: size, data, close() {} };
}

function makeMaskedTemplateFromBitmap(id: string, bmp: FakeBitmap): MaskedTemplate {
  const c = new FakeOffscreenCanvas(TPL_SIZE, TPL_SIZE);
  c.getContext().drawImage(bmp, 0, 0, TPL_SIZE, TPL_SIZE);
  const maskIdx = new Int32Array(TPL_SIZE * TPL_SIZE);
  const rawRgb = new Float32Array(maskIdx.length * 3);
  let sum = 0;
  for (let i = 0; i < maskIdx.length; i++) {
    maskIdx[i] = i;
    const r = c.data[i * 4] / 255;
    const g = c.data[i * 4 + 1] / 255;
    const b = c.data[i * 4 + 2] / 255;
    rawRgb[i * 3] = r;
    rawRgb[i * 3 + 1] = g;
    rawRgb[i * 3 + 2] = b;
    sum += r + g + b;
  }
  const mean = sum / rawRgb.length;
  const normRgb = new Float32Array(rawRgb.length);
  let sq = 0;
  for (let i = 0; i < rawRgb.length; i++) {
    const d = rawRgb[i] - mean;
    normRgb[i] = d;
    sq += d * d;
  }
  const inv = 1 / Math.max(1e-6, Math.sqrt(sq));
  for (let i = 0; i < normRgb.length; i++) normRgb[i] *= inv;
  return { id, name: id, iconUrl: id, maskIdx, normRgb, rawRgb };
}

function makeFakeImageBlob(bitmap: FakeBitmap): Blob {
  const blob = new Blob([new Uint8Array([1])], { type: "image/png" });
  blobBitmaps.set(blob, bitmap);
  return blob;
}

describe("vision production pipelines (detector, badge OCR, inventory & roster scanners)", () => {
  beforeAll(() => {
    vi.stubGlobal("OffscreenCanvas", FakeOffscreenCanvas);
    vi.stubGlobal("createImageBitmap", async (blob: Blob) => {
      const bmp = blobBitmaps.get(blob);
      if (!bmp) throw new Error("Unknown synthetic test blob");
      return bmp;
    });
    vi.stubGlobal("fetch", async (url: string) => {
      const u = String(url);
      const isItem = u.includes("/items/");
      return {
        ok: true,
        blob: async () => makeFakeImageBlob(makePatternBitmap(u, 40, isItem)),
      };
    });
  });

  afterAll(() => {
    vi.unstubAllGlobals();
  });

  it("detects distinct textured templates and suppresses overlapping lower-scoring duplicates", async () => {
    const bmpA = makePatternBitmap("tpl-alpha", 46);
    const bmpB = makePatternBitmap("tpl-beta", 46);
    const tplA = makeMaskedTemplateFromBitmap("alpha", bmpA);
    const tplB = makeMaskedTemplateFromBitmap("beta", bmpB);
    // Create a slightly degraded copy of alpha that should lose spatial NMS to exact alpha
    const noisyA = new Uint8ClampedArray(bmpA.data);
    for (let i = 0; i < noisyA.length; i += 4) {
      noisyA[i] = Math.min(255, Math.round(noisyA[i] * 0.78 + 30));
    }
    const tplNoisyA = makeMaskedTemplateFromBitmap("alpha_noisy", {
      width: bmpA.width,
      height: bmpA.height,
      data: noisyA,
      close() {},
    });

    const shot = new FakeOffscreenCanvas(200, 100);
    const ctx = shot.getContext();
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, 200, 100);
    ctx.drawImage(bmpA, 16, 20, 46, 46);
    ctx.drawImage(bmpB, 128, 20, 46, 46);

    const { detections } = await scanImageWithTemplates(
      await shot.convertToBlob(),
      [tplNoisyA, tplA, tplB],
      false,
    );
    expect(detections.map((d) => d.templateId).sort()).toEqual(["alpha", "beta"]);
    expect(detections.every((d) => d.score >= 0.9)).toBe(true);
  });

  it("decodes integer badges, 6-digit raw T-Creds, and decimal 万 badges through readBadgeNumber", () => {
    const renderAndRead = (text: string, maxAllowed: number, detectUnit = false) => {
      const canvas = new OffscreenCanvas(240, 48);
      const ctx = canvas.getContext("2d")!;
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, 240, 48);
      drawBadgeText(ctx, text, 14, 12, 2);
      return readBadgeNumber(canvas, 0, 0, 240, 48, maxAllowed, { detectUnit });
    };

    const lv80 = renderAndRead("80", 90);
    expect(lv80.value).toBe(80);
    expect(lv80.confidence).toBe("high");
    expect(lv80.unitSuffix).toBeNull();

    const rawSix = renderAndRead("425000", 99_999_999, true);
    expect(rawSix.value).toBe(425_000);
    expect(rawSix.unitSuffix).toBeNull();

    const wanDecimal = renderAndRead("42.5万", 99_999_999, true);
    expect(wanDecimal.value).toBe(42.5);
    expect(wanDecimal.unitSuffix).toBe("wan");
  });

  it("scans inventory screenshots end-to-end: converts raw vs 万 T-Creds, handles ambiguous/unrecognized counts, and prefers recognized multi-shot hits", async () => {
    const { getPlannerCatalog } = await import("#lib/domains/planner/catalog");
    const { getItemImageUrl } = await import("#lib/utils/assets/urls");
    const catalog = getPlannerCatalog();

    const goldUrl = getItemImageUrl(catalog.items.item_gold.icon);
    const prismUrl = getItemImageUrl(catalog.items.item_char_skill_level_7_12.icon);
    const goldBmp = makePatternBitmap(goldUrl, 40, true);
    const prismBmp = makePatternBitmap(prismUrl, 40, true);

    const makeInventoryShot = async (goldBadge: string | null, prismBadge: string | null) => {
      const shot = new FakeOffscreenCanvas(280, 140);
      const ctx = shot.getContext();
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, 280, 140);
      ctx.drawImage(goldBmp, 24, 16, 58, 58);
      if (goldBadge) drawBadgeText(ctx, goldBadge, 24, 78, 1);
      ctx.drawImage(prismBmp, 160, 16, 58, 58);
      if (prismBadge) drawBadgeText(ctx, prismBadge, 168, 78, 1);
      return shot.convertToBlob();
    };

    // 1) Raw 25000 T-Creds -> 2.5 万; unrecognized prism badge -> count 0, unselected (never 1!)
    const hitsRaw = await scanInventoryScreenshot(await makeInventoryShot("25000", null));
    const goldRaw = hitsRaw.find((h) => h.itemId === "item_gold");
    const prismUnrec = hitsRaw.find((h) => h.itemId === "item_char_skill_level_7_12");
    expect(goldRaw).toMatchObject({
      count: 2.5,
      unit: "万",
      countRecognized: true,
      selected: true,
    });
    expect(prismUnrec).toMatchObject({
      count: 0,
      countRecognized: false,
      countConfidence: "low",
      selected: false,
    });

    // 2) Explicit 42.5万 T-Creds -> 42.5 万
    const hitsWan = await scanInventoryScreenshot(await makeInventoryShot("42.5万", "145"));
    expect(hitsWan.find((h) => h.itemId === "item_gold")).toMatchObject({
      count: 42.5,
      countRecognized: true,
      selected: true,
    });
    expect(hitsWan.find((h) => h.itemId === "item_char_skill_level_7_12")).toMatchObject({
      count: 145,
      countRecognized: true,
      selected: true,
    });

    // 3) Ambiguous small integer without 万 suffix -> unselected, low confidence
    const hitsAmbiguous = await scanInventoryScreenshot(await makeInventoryShot("42", null));
    expect(hitsAmbiguous.find((h) => h.itemId === "item_gold")).toMatchObject({
      countRecognized: false,
      countConfidence: "low",
      selected: false,
    });

    // 4) Batch scan across unrecognized + recognized screenshots preserves the recognized count
    const batchHits = await scanInventoryScreenshot([
      await makeInventoryShot(null, null),
      await makeInventoryShot("25000", "145"),
    ]);
    expect(batchHits.find((h) => h.itemId === "item_char_skill_level_7_12")).toMatchObject({
      count: 145,
      countRecognized: true,
      selected: true,
    });
  });

  it("scans roster screenshots end-to-end and keeps unrecognized levels unselected at Lv.1 E0", async () => {
    const { getPlannerOperator } = await import("#lib/domains/planner/catalog");
    const { resolveOperatorPortrait } = await import("#lib/domains/operators/operators.gen");
    const { getOperatorImageUrl } = await import("#lib/utils/assets/urls");

    const op = getPlannerOperator(OPERATOR_ID.laevatain)!;
    const opUrl = getOperatorImageUrl(op.portrait || resolveOperatorPortrait(op.id));
    const fullPortrait = makePatternBitmap(opUrl, 40);

    const makeRosterShot = async (levelBadge: string | null) => {
      const shot = new FakeOffscreenCanvas(180, 180);
      const ctx = shot.getContext();
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, 180, 180);
      // Draw the same central face crop region (10%..90% x, 6%..80% y) that templates use
      ctx.drawImage(fullPortrait, 4, 2.4, 32, 29.6, 56, 18, 58, 58);
      if (levelBadge) drawBadgeText(ctx, levelBadge, 68, 92, 2);
      return shot.convertToBlob();
    };

    const recognized = await scanRosterScreenshot(await makeRosterShot("90"));
    expect(recognized.find((h) => h.operatorId === OPERATOR_ID.laevatain)).toMatchObject({
      level: 90,
      elite: 4,
      levelRecognized: true,
      selected: true,
    });

    const unrecognized = await scanRosterScreenshot(await makeRosterShot(null));
    expect(unrecognized.find((h) => h.operatorId === OPERATOR_ID.laevatain)).toMatchObject({
      level: 1,
      elite: 0,
      levelRecognized: false,
      levelConfidence: "low",
      selected: false,
    });
  });

  it("preserves recognized and user-edited hits across consecutive screenshot merges", () => {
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

    // Recognized hit first, then higher-matchScore edge-cropped hit -> keeps recognized count=145 & selected=true
    const afterCroppedPaste = mergeInventoryHits([recognizedInv], [croppedInv]);
    expect(afterCroppedPaste[0]).toMatchObject({
      count: 145,
      countRecognized: true,
      selected: true,
    });

    // Edge-cropped hit first, then recognized hit -> upgrades to recognized count=145
    const afterRecognizedPaste = mergeInventoryHits([croppedInv], [recognizedInv]);
    expect(afterRecognizedPaste[0]).toMatchObject({
      count: 145,
      countRecognized: true,
      selected: true,
    });

    // User manually edited hit -> subsequent scan never overwrites user edit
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
    expect(afterNewScanOnEdited[0]).toMatchObject({ count: 77, selected: true });

    // Same guarantees for roster merge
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
    expect(mergeRosterHits([recognizedOp], [croppedOp])[0]).toMatchObject({
      level: 90,
      elite: 4,
      selected: true,
    });
    expect(mergeRosterHits([croppedOp], [recognizedOp])[0]).toMatchObject({
      level: 90,
      elite: 4,
      selected: true,
    });
  });
});
