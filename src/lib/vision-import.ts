import { CATALOG_BY_NAME } from "./game-data";
import { minBreakForLevel, PLANNER_CATALOG, PLANNER_OPERATORS } from "./planner-data";

const EXTRA_PORTRAITS: Record<string, string> = {
  管理员: "/images/operators/portrait_chr_0002_endminm.png",
};

const TPL_SIZE = 20;

interface MaskedTemplate {
  id: string;
  name: string;
  iconUrl: string;
  /** Strictly opaque foreground pixel indices (0..399) */
  maskIdx: Int32Array;
  /** Zero-mean unit-norm RGB vector over maskIdx (length = maskIdx.length * 3) */
  normRgb: Float32Array;
  /** Raw 0..1 RGB over maskIdx for absolute color similarity */
  rawRgb: Float32Array;
}

export interface RecognizedInventoryHit {
  itemId: string;
  name: string;
  icon: string;
  rarity: number;
  unit: string;
  count: number;
  countConfidence: "high" | "low";
  matchScore: number;
  cropDataUrl: string;
  selected: boolean;
}

export interface RecognizedRosterHit {
  operatorName: string;
  rarity: number;
  level: number;
  elite: number;
  levelConfidence: "high" | "low";
  matchScore: number;
  cropDataUrl: string;
  selected: boolean;
}

let cachedItemTemplatesPromise: Promise<MaskedTemplate[]> | null = null;
let cachedOperatorTemplatesPromise: Promise<MaskedTemplate[]> | null = null;
let cachedDigitGlyphs: { digit: number; bitmap: Float32Array }[] | null = null;

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error(`无法加载图片资源: ${src}`));
    img.src = src;
  });
}

function buildTemplateFromImage(
  id: string,
  name: string,
  iconUrl: string,
  img: HTMLImageElement,
  isPortrait: boolean
): MaskedTemplate {
  const canvas = document.createElement("canvas");
  canvas.width = TPL_SIZE;
  canvas.height = TPL_SIZE;
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  ctx.clearRect(0, 0, TPL_SIZE, TPL_SIZE);

  if (isPortrait) {
    // Central face/hair crop (skip outer border & bottom UI text overlay)
    const sx = img.naturalWidth * 0.1;
    const sy = img.naturalHeight * 0.06;
    const sw = img.naturalWidth * 0.8;
    const sh = img.naturalHeight * 0.74;
    ctx.drawImage(img, sx, sy, sw, sh, 0, 0, TPL_SIZE, TPL_SIZE);
  } else {
    ctx.drawImage(img, 0, 0, TPL_SIZE, TPL_SIZE);
  }

  const data = ctx.getImageData(0, 0, TPL_SIZE, TPL_SIZE).data;
  const maskList: number[] = [];
  const maxY = isPortrait ? TPL_SIZE : Math.floor(TPL_SIZE * 0.86);
  const alphaGate = isPortrait ? 100 : 145;

  for (let y = 0; y < maxY; y++) {
    for (let x = 0; x < TPL_SIZE; x++) {
      const idx = y * TPL_SIZE + x;
      const a = data[idx * 4 + 3];
      if (a >= alphaGate) {
        maskList.push(idx);
      }
    }
  }

  if (maskList.length < 36) {
    maskList.length = 0;
    for (let y = 0; y < maxY; y++) {
      for (let x = 0; x < TPL_SIZE; x++) {
        const idx = y * TPL_SIZE + x;
        if (isPortrait || data[idx * 4 + 3] >= 48) {
          maskList.push(idx);
        }
      }
    }
  }

  const maskIdx = new Int32Array(maskList);
  const rawRgb = new Float32Array(maskIdx.length * 3);
  let sum = 0;
  for (let m = 0; m < maskIdx.length; m++) {
    const p = maskIdx[m] * 4;
    const r = data[p] / 255;
    const g = data[p + 1] / 255;
    const b = data[p + 2] / 255;
    rawRgb[m * 3] = r;
    rawRgb[m * 3 + 1] = g;
    rawRgb[m * 3 + 2] = b;
    sum += r + g + b;
  }

  const n = rawRgb.length;
  const mean = sum / n;
  const normRgb = new Float32Array(n);
  let sq = 0;
  for (let i = 0; i < n; i++) {
    const d = rawRgb[i] - mean;
    normRgb[i] = d;
    sq += d * d;
  }
  const invNorm = 1 / Math.max(1e-6, Math.sqrt(sq));
  for (let i = 0; i < n; i++) normRgb[i] *= invNorm;

  return { id, name, iconUrl, maskIdx, normRgb, rawRgb };
}

async function getItemTemplates(): Promise<MaskedTemplate[]> {
  if (!cachedItemTemplatesPromise) {
    cachedItemTemplatesPromise = Promise.all(
      Object.values(PLANNER_CATALOG.items).map(async (item) => {
        const img = await loadImage(item.icon);
        return buildTemplateFromImage(item.id, item.name, item.icon, img, false);
      })
    );
  }
  return cachedItemTemplatesPromise;
}

async function getOperatorTemplates(): Promise<MaskedTemplate[]> {
  if (!cachedOperatorTemplatesPromise) {
    cachedOperatorTemplatesPromise = Promise.all(
      PLANNER_OPERATORS.map(async (op) => {
        const url =
          CATALOG_BY_NAME.get(op.name)?.portrait ??
          EXTRA_PORTRAITS[op.name] ??
          `/images/operators/portrait_${op.id}.png`;
        const img = await loadImage(url);
        return buildTemplateFromImage(op.name, op.name, url, img, true);
      })
    );
  }
  return cachedOperatorTemplatesPromise;
}

const DIGIT_BOX_W = 14;
const DIGIT_BOX_H = 18;
const DIGIT_PAD = 2;

const BITMAP_GLYPHS: Record<number, readonly string[]> = {
  0: ["01111110", "11100111", "11000011", "11000011", "11000011", "11000011", "11000011", "11000011", "11000011", "11000011", "11100111", "01111110"],
  1: ["00011100", "00111100", "01111100", "00011100", "00011100", "00011100", "00011100", "00011100", "00011100", "00011100", "01111111", "01111111"],
  2: ["01111110", "11100111", "11000011", "00000011", "00000110", "00001100", "00011000", "00110000", "01100000", "11000000", "11111111", "11111111"],
  3: ["01111110", "11100111", "00000011", "00000011", "00011110", "00011110", "00000011", "00000011", "00000011", "11000011", "11100111", "01111110"],
  4: ["00001110", "00011110", "00110110", "01100110", "11000110", "11000110", "11111111", "11111111", "00000110", "00000110", "00000110", "00000110"],
  5: ["11111111", "11111111", "11000000", "11000000", "11111110", "11100111", "00000011", "00000011", "00000011", "11000011", "11100111", "01111110"],
  6: ["00111110", "01100111", "11000000", "11000000", "11111110", "11100111", "11000011", "11000011", "11000011", "11000011", "11100111", "01111110"],
  7: ["11111111", "11111111", "00000011", "00000110", "00001100", "00001100", "00011000", "00011000", "00110000", "00110000", "00110000", "00110000"],
  8: ["01111110", "11100111", "11000011", "11000011", "01111110", "01111110", "11000011", "11000011", "11000011", "11000011", "11100111", "01111110"],
  9: ["01111110", "11100111", "11000011", "11000011", "11000011", "11100111", "01111111", "00000011", "00000011", "00000011", "11100110", "01111100"],
};

/**
 * Renders an arbitrary cropped glyph canvas into a padded, aspect-preserving
 * DIGIT_BOX_W × DIGIT_BOX_H zero-mean unit-norm descriptor.
 * Padding prevents narrow glyphs like "1" from filling 100% of the box (zero variance).
 */
function normalizeGlyphCanvas(
  srcCanvas: HTMLCanvasElement,
  sx: number,
  sy: number,
  sw: number,
  sh: number,
  boxCtx: CanvasRenderingContext2D
): Float32Array {
  boxCtx.fillStyle = "#000";
  boxCtx.fillRect(0, 0, DIGIT_BOX_W, DIGIT_BOX_H);

  const innerW = DIGIT_BOX_W - DIGIT_PAD * 2;
  const innerH = DIGIT_BOX_H - DIGIT_PAD * 2;
  const scale = Math.min(innerW / Math.max(1, sw), innerH / Math.max(1, sh));
  const dw = Math.max(1.5, sw * scale);
  const dh = Math.max(2, sh * scale);
  const dx = (DIGIT_BOX_W - dw) * 0.5;
  const dy = (DIGIT_BOX_H - dh) * 0.5;

  boxCtx.drawImage(srcCanvas, sx, sy, sw, sh, dx, dy, dw, dh);
  const dd = boxCtx.getImageData(0, 0, DIGIT_BOX_W, DIGIT_BOX_H).data;
  const vec = new Float32Array(DIGIT_BOX_W * DIGIT_BOX_H);
  let mean = 0;
  for (let i = 0; i < vec.length; i++) {
    vec[i] = dd[i * 4] / 255;
    mean += vec[i];
  }
  mean /= vec.length;
  let sq = 0;
  for (let i = 0; i < vec.length; i++) {
    vec[i] -= mean;
    sq += vec[i] * vec[i];
  }
  const inv = 1 / Math.max(1e-5, Math.sqrt(sq));
  for (let i = 0; i < vec.length; i++) vec[i] *= inv;
  return vec;
}

function getDigitGlyphs(): { digit: number; bitmap: Float32Array }[] {
  if (cachedDigitGlyphs) return cachedDigitGlyphs;
  const out: { digit: number; bitmap: Float32Array }[] = [];
  const fonts = [
    '700 22px "Barlow Condensed", sans-serif',
    "700 20px Inter, system-ui, sans-serif",
    "600 20px sans-serif",
    "700 20px monospace",
  ];

  const c = document.createElement("canvas");
  c.width = 36;
  c.height = 36;
  const ctx = c.getContext("2d", { willReadFrequently: true })!;

  const boxCanvas = document.createElement("canvas");
  boxCanvas.width = DIGIT_BOX_W;
  boxCanvas.height = DIGIT_BOX_H;
  const boxCtx = boxCanvas.getContext("2d", { willReadFrequently: true })!;

  for (const font of fonts) {
    for (let d = 0; d <= 9; d++) {
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, 36, 36);
      ctx.fillStyle = "#fff";
      ctx.font = font;
      ctx.textBaseline = "top";
      ctx.fillText(String(d), 4, 4);
      const img = ctx.getImageData(0, 0, 36, 36).data;
      let minX = 36,
        minY = 36,
        maxX = 0,
        maxY = 0;
      for (let y = 0; y < 36; y++) {
        for (let x = 0; x < 36; x++) {
          if (img[(y * 36 + x) * 4] > 96) {
            if (x < minX) minX = x;
            if (x > maxX) maxX = x;
            if (y < minY) minY = y;
            if (y > maxY) maxY = y;
          }
        }
      }
      if (maxX < minX || maxY < minY) continue;
      const vec = normalizeGlyphCanvas(
        c,
        minX,
        minY,
        maxX - minX + 1,
        maxY - minY + 1,
        boxCtx
      );
      out.push({ digit: d, bitmap: vec });
    }
  }

  // Also include crisp geometric bitmap glyphs (for sharp UI / synthetic renders)
  for (let d = 0; d <= 9; d++) {
    const rows = BITMAP_GLYPHS[d];
    const gh = rows.length;
    const gw = rows[0].length;
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, 36, 36);
    ctx.fillStyle = "#fff";
    let minX = gw,
      maxX = 0;
    for (let y = 0; y < gh; y++) {
      for (let x = 0; x < gw; x++) {
        if (rows[y][x] === "1") {
          ctx.fillRect(x * 2, y * 2, 2, 2);
          if (x < minX) minX = x;
          if (x > maxX) maxX = x;
        }
      }
    }
    const vec = normalizeGlyphCanvas(
      c,
      minX * 2,
      0,
      (maxX - minX + 1) * 2,
      gh * 2,
      boxCtx
    );
    out.push({ digit: d, bitmap: vec });
  }

  cachedDigitGlyphs = out;
  return out;
}

interface ConnectedBlob {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  w: number;
  h: number;
  area: number;
}

/**
 * Reads an integer badge (item quantity or operator level) from an image region
 * using 2D 8-connected components so nearby icons, borders, and rarity bars never merge with digits.
 */
function readBadgeNumber(
  sourceCanvas: HTMLCanvasElement,
  rx: number,
  ry: number,
  rw: number,
  rh: number,
  maxAllowed: number
): { value: number | null; confidence: "high" | "low" } {
  const x0 = Math.max(0, Math.round(rx));
  const y0 = Math.max(0, Math.round(ry));
  const w = Math.min(sourceCanvas.width - x0, Math.round(rw));
  const h = Math.min(sourceCanvas.height - y0, Math.round(rh));
  if (w < 12 || h < 8) return { value: null, confidence: "low" };

  // Scale region so typical 14–24px badge digits become ~22–34px tall
  const scale = Math.min(2.4, Math.max(1.25, 84 / h));
  const targetW = Math.max(20, Math.round(w * scale));
  const targetH = Math.max(16, Math.round(h * scale));

  const strip = document.createElement("canvas");
  strip.width = targetW;
  strip.height = targetH;
  const sctx = strip.getContext("2d", { willReadFrequently: true })!;
  sctx.drawImage(sourceCanvas, x0, y0, w, h, 0, 0, targetW, targetH);
  const rgba = sctx.getImageData(0, 0, targetW, targetH).data;

  const lum = new Float32Array(targetW * targetH);
  let minL = 1;
  let maxL = 0;
  for (let i = 0; i < lum.length; i++) {
    const l =
      (0.299 * rgba[i * 4] + 0.587 * rgba[i * 4 + 1] + 0.114 * rgba[i * 4 + 2]) /
      255;
    lum[i] = l;
    if (l < minL) minL = l;
    if (l > maxL) maxL = l;
  }
  if (maxL - minL < 0.24) return { value: null, confidence: "low" };

  const glyphs = getDigitGlyphs();
  const boxCanvas = document.createElement("canvas");
  boxCanvas.width = DIGIT_BOX_W;
  boxCanvas.height = DIGIT_BOX_H;
  const boxCtx = boxCanvas.getContext("2d", { willReadFrequently: true })!;

  const bin = new Uint8Array(targetW * targetH);
  const visited = new Uint8Array(targetW * targetH);
  const queue = new Int32Array(targetW * targetH);

  let bestParsed: { value: number; score: number } | null = null;

  // Test bright text on dark badge (multiple thresholds) AND dark text on light badge
  const candidates: { bright: boolean; ratio: number }[] = [
    { bright: true, ratio: 0.64 },
    { bright: true, ratio: 0.52 },
    { bright: false, ratio: 0.34 },
  ];

  for (const cand of candidates) {
    const thresh = minL + (maxL - minL) * cand.ratio;
    for (let i = 0; i < lum.length; i++) {
      bin[i] = (cand.bright ? lum[i] >= thresh : lum[i] <= thresh) ? 1 : 0;
      visited[i] = 0;
    }

    // Extract 2D 8-connected components
    const blobs: ConnectedBlob[] = [];
    const maxDigitH = Math.min(targetH - 2, Math.round(targetH * 0.72));
    const minDigitH = Math.max(9, Math.round(targetH * 0.14));

    for (let y = 1; y < targetH - 1; y++) {
      for (let x = 1; x < targetW - 1; x++) {
        const start = y * targetW + x;
        if (!bin[start] || visited[start]) continue;

        let head = 0;
        let tail = 0;
        queue[tail++] = start;
        visited[start] = 1;

        let bx1 = x,
          bx2 = x,
          by1 = y,
          by2 = y;

        while (head < tail) {
          const cur = queue[head++];
          const cy = Math.floor(cur / targetW);
          const cx = cur - cy * targetW;
          if (cx < bx1) bx1 = cx;
          if (cx > bx2) bx2 = cx;
          if (cy < by1) by1 = cy;
          if (cy > by2) by2 = cy;

          for (let dy = -1; dy <= 1; dy++) {
            const ny = cy + dy;
            if (ny < 0 || ny >= targetH) continue;
            for (let dx = -1; dx <= 1; dx++) {
              if (dx === 0 && dy === 0) continue;
              const nx = cx + dx;
              if (nx < 0 || nx >= targetW) continue;
              const ni = ny * targetW + nx;
              if (bin[ni] && !visited[ni]) {
                visited[ni] = 1;
                queue[tail++] = ni;
              }
            }
          }
        }

        const bw = bx2 - bx1 + 1;
        const bh = by2 - by1 + 1;
        const area = tail;
        const aspect = bw / bh;
        // Filter strictly to isolated character-like blobs
        if (
          bh >= minDigitH &&
          bh <= maxDigitH &&
          bw >= 2 &&
          bw <= Math.round(bh * 1.08) &&
          aspect >= 0.15 &&
          aspect <= 1.08 &&
          area >= 10 &&
          bx1 > 0 &&
          bx2 < targetW - 1
        ) {
          blobs.push({ x1: bx1, y1: by1, x2: bx2, y2: by2, w: bw, h: bh, area });
        }
      }
    }

    if (blobs.length === 0) continue;

    // Classify each candidate blob against 0–9 digit templates
    const classified: (ConnectedBlob & { digit: number; corr: number })[] = [];
    for (const b of blobs) {
      const patchCanvas = document.createElement("canvas");
      patchCanvas.width = b.w;
      patchCanvas.height = b.h;
      const pctx = patchCanvas.getContext("2d")!;
      const pImg = pctx.createImageData(b.w, b.h);
      for (let yy = 0; yy < b.h; yy++) {
        for (let xx = 0; xx < b.w; xx++) {
          const v = bin[(b.y1 + yy) * targetW + (b.x1 + xx)] ? 255 : 0;
          const o = (yy * b.w + xx) * 4;
          pImg.data[o] = v;
          pImg.data[o + 1] = v;
          pImg.data[o + 2] = v;
          pImg.data[o + 3] = 255;
        }
      }
      pctx.putImageData(pImg, 0, 0);

      const vec = normalizeGlyphCanvas(patchCanvas, 0, 0, b.w, b.h, boxCtx);
      let bestD = -1;
      let bestCorr = -1;
      for (const g of glyphs) {
        let dot = 0;
        for (let i = 0; i < vec.length; i++) dot += vec[i] * g.bitmap[i];
        if (dot > bestCorr) {
          bestCorr = dot;
          bestD = g.digit;
        }
      }

      if (bestD >= 0 && bestCorr >= 0.56) {
        classified.push({ ...b, digit: bestD, corr: bestCorr });
      }
    }

    if (classified.length === 0) continue;

    // Group blobs into horizontal text lines by baseline & height similarity
    for (const anchor of classified) {
      const acy = (anchor.y1 + anchor.y2) * 0.5;
      const line = classified
        .filter((o) => {
          const ocy = (o.y1 + o.y2) * 0.5;
          const hRatio = o.h / anchor.h;
          return (
            Math.abs(ocy - acy) <= anchor.h * 0.35 &&
            hRatio >= 0.68 &&
            hRatio <= 1.48
          );
        })
        .sort((a, b) => a.x1 - b.x1);

      // Deduplicate horizontally overlapping blobs on the same line
      const dedupLine: typeof line = [];
      for (const item of line) {
        const prev = dedupLine[dedupLine.length - 1];
        if (prev && Math.min(prev.x2, item.x2) - Math.max(prev.x1, item.x1) > 2) {
          if (item.corr > prev.corr) dedupLine[dedupLine.length - 1] = item;
        } else {
          dedupLine.push(item);
        }
      }

      // Split line into adjacent character clusters (separating "Lv." prefix from trailing digits)
      const clusters: (typeof dedupLine)[] = [[dedupLine[0]]];
      for (let i = 1; i < dedupLine.length; i++) {
        const prev = dedupLine[i - 1];
        const cur = dedupLine[i];
        const gap = cur.x1 - prev.x2;
        if (gap > Math.max(prev.h, cur.h) * 0.62) {
          clusters.push([cur]);
        } else {
          clusters[clusters.length - 1].push(cur);
        }
      }

      // Evaluate rightmost cluster first (where numbers live after "Lv." or "×")
      for (let ci = clusters.length - 1; ci >= 0; ci--) {
        const cl = clusters[ci];
        if (cl.length > 5) continue;
        const subLists = [cl];
        if (maxAllowed <= 90 && cl.length > 2) {
          subLists.push(cl.slice(-2));
        }
        for (const list of subLists) {
          const val = Number(list.map((d) => String(d.digit)).join(""));
          const avgCorr = list.reduce((s, d) => s + d.corr, 0) / list.length;
          // Slightly favor multi-digit numbers when correlation is comparable so "48" beats a stray "8"
          const lineRank = avgCorr + Math.min(2, list.length - 1) * 0.035;
          if (val > 0 && val <= maxAllowed) {
            if (!bestParsed || lineRank > bestParsed.score) {
              bestParsed = { value: val, score: lineRank };
            }
          }
        }
      }
    }
  }

  if (bestParsed && bestParsed.score >= 0.7) {
    return { value: bestParsed.value, confidence: "high" };
  }
  if (bestParsed) {
    return { value: bestParsed.value, confidence: "low" };
  }
  return { value: null, confidence: "low" };
}

interface CoarseSite {
  x: number;
  y: number;
  size: number;
  bestScore: number;
  topTemplateIndices: number[];
}

function scorePatchAgainstTemplate(
  patchRgb: Float32Array,
  tpl: MaskedTemplate
): number {
  const mask = tpl.maskIdx;
  const mLen = mask.length;
  const n = mLen * 3;

  let sum = 0;
  let colorDiffSum = 0;
  for (let m = 0; m < mLen; m++) {
    const p = mask[m] * 3;
    const r = patchRgb[p];
    const g = patchRgb[p + 1];
    const b = patchRgb[p + 2];
    sum += r + g + b;
    colorDiffSum +=
      Math.abs(r - tpl.rawRgb[m * 3]) +
      Math.abs(g - tpl.rawRgb[m * 3 + 1]) +
      Math.abs(b - tpl.rawRgb[m * 3 + 2]);
  }

  const mean = sum / n;
  let sq = 0;
  let dot = 0;
  for (let m = 0; m < mLen; m++) {
    const p = mask[m] * 3;
    const dr = patchRgb[p] - mean;
    const dg = patchRgb[p + 1] - mean;
    const db = patchRgb[p + 2] - mean;
    sq += dr * dr + dg * dg + db * db;
    dot +=
      dr * tpl.normRgb[m * 3] +
      dg * tpl.normRgb[m * 3 + 1] +
      db * tpl.normRgb[m * 3 + 2];
  }

  const std = Math.sqrt(sq);
  if (std < 0.45) return -1;

  const zncc = dot / std;
  const colorSim = 1 - colorDiffSum / n;
  return 0.64 * zncc + 0.36 * colorSim;
}

interface RawDetection {
  templateId: string;
  x: number;
  y: number;
  size: number;
  score: number;
}

/**
 * Suppresses overlapping, nested (small sub-patch inside larger card), or closely centered boxes.
 */
function overlapsBox(
  ax: number,
  ay: number,
  asize: number,
  bx: number,
  by: number,
  bsize: number
): boolean {
  const acx = ax + asize * 0.5;
  const acy = ay + asize * 0.5;
  const bcx = bx + bsize * 0.5;
  const bcy = by + bsize * 0.5;
  if (Math.hypot(acx - bcx, acy - bcy) < 0.72 * Math.max(asize, bsize)) {
    return true;
  }

  const ix = Math.max(0, Math.min(ax + asize, bx + bsize) - Math.max(ax, bx));
  const iy = Math.max(0, Math.min(ay + asize, by + bsize) - Math.max(ay, by));
  const inter = ix * iy;
  if (inter <= 0) return false;

  const areaA = asize * asize;
  const areaB = bsize * bsize;
  const containment = inter / Math.min(areaA, areaB);
  const iou = inter / (areaA + areaB - inter);
  return containment > 0.24 || iou > 0.22;
}

function overlapsDetection(a: RawDetection, b: RawDetection): boolean {
  return overlapsBox(a.x, a.y, a.size, b.x, b.y, b.size);
}

async function scanImageWithTemplates(
  file: File,
  templates: MaskedTemplate[],
  isPortrait: boolean
): Promise<{
  workCanvas: HTMLCanvasElement;
  detections: RawDetection[];
}> {
  const url = URL.createObjectURL(file);
  try {
    const img = await loadImage(url);
    const maxDim = 960;
    const ratio = Math.min(1, maxDim / Math.max(img.naturalWidth, img.naturalHeight));
    const w = Math.max(32, Math.round(img.naturalWidth * ratio));
    const h = Math.max(32, Math.round(img.naturalHeight * ratio));

    const workCanvas = document.createElement("canvas");
    workCanvas.width = w;
    workCanvas.height = h;
    const wctx = workCanvas.getContext("2d", { willReadFrequently: true })!;
    wctx.drawImage(img, 0, 0, w, h);

    const imgData = wctx.getImageData(0, 0, w, h).data;
    const strideW = w + 1;
    const intLen = strideW * (h + 1);
    const sumR = new Float64Array(intLen);
    const sumG = new Float64Array(intLen);
    const sumB = new Float64Array(intLen);

    for (let y = 0; y < h; y++) {
      let rowR = 0;
      let rowG = 0;
      let rowB = 0;
      const prevRow = y * strideW;
      const curRow = (y + 1) * strideW;
      const pixRow = y * w;
      for (let x = 0; x < w; x++) {
        const p = (pixRow + x) * 4;
        rowR += imgData[p] / 255;
        rowG += imgData[p + 1] / 255;
        rowB += imgData[p + 2] / 255;
        sumR[curRow + x + 1] = sumR[prevRow + x + 1] + rowR;
        sumG[curRow + x + 1] = sumG[prevRow + x + 1] + rowG;
        sumB[curRow + x + 1] = sumB[prevRow + x + 1] + rowB;
      }
    }

    const patchRgb = new Float32Array(TPL_SIZE * TPL_SIZE * 3);
    const xBounds = new Int32Array(TPL_SIZE + 1);
    const yBounds = new Int32Array(TPL_SIZE + 1);

    const fillPatchFromIntegral = (
      wx: number,
      wy: number,
      sz: number,
      check2DTexture: boolean
    ): boolean => {
      for (let i = 0; i <= TPL_SIZE; i++) {
        xBounds[i] = wx + Math.round((i * sz) / TPL_SIZE);
        yBounds[i] = wy + Math.round((i * sz) / TPL_SIZE);
      }
      let mean = 0;
      for (let gy = 0; gy < TPL_SIZE; gy++) {
        const y0 = yBounds[gy];
        const y1 = Math.max(y0 + 1, Math.min(h, yBounds[gy + 1]));
        const r0 = y0 * strideW;
        const r1 = y1 * strideW;
        const dy = y1 - y0;
        for (let gx = 0; gx < TPL_SIZE; gx++) {
          const x0 = xBounds[gx];
          const x1 = Math.max(x0 + 1, Math.min(w, xBounds[gx + 1]));
          const invArea = 1 / (dy * (x1 - x0));
          const r =
            (sumR[r1 + x1] - sumR[r0 + x1] - sumR[r1 + x0] + sumR[r0 + x0]) *
            invArea;
          const g =
            (sumG[r1 + x1] - sumG[r0 + x1] - sumG[r1 + x0] + sumG[r0 + x0]) *
            invArea;
          const b =
            (sumB[r1 + x1] - sumB[r0 + x1] - sumB[r1 + x0] + sumB[r0 + x0]) *
            invArea;
          const o = (gy * TPL_SIZE + gx) * 3;
          patchRgb[o] = r;
          patchRgb[o + 1] = g;
          patchRgb[o + 2] = b;
          mean += r + g + b;
        }
      }
      if (!check2DTexture) return true;

      mean /= patchRgb.length;
      let variance = 0;
      for (let i = 0; i < patchRgb.length; i++) {
        const d = patchRgb[i] - mean;
        variance += d * d;
      }
      if (variance < 2.2) return false;

      // Reject 1D straight card borders / bars (must have genuine 2D icon detail)
      let gradX = 0;
      let gradY = 0;
      for (let gy = 2; gy < TPL_SIZE - 2; gy++) {
        for (let gx = 2; gx < TPL_SIZE - 2; gx++) {
          const o = (gy * TPL_SIZE + gx) * 3;
          const ox = o + 3;
          const oy = o + TPL_SIZE * 3;
          gradX +=
            Math.abs(patchRgb[ox] - patchRgb[o]) +
            Math.abs(patchRgb[ox + 1] - patchRgb[o + 1]) +
            Math.abs(patchRgb[ox + 2] - patchRgb[o + 2]);
          gradY +=
            Math.abs(patchRgb[oy] - patchRgb[o]) +
            Math.abs(patchRgb[oy + 1] - patchRgb[o + 1]) +
            Math.abs(patchRgb[oy + 2] - patchRgb[o + 2]);
        }
      }
      const maxG = Math.max(gradX, gradY);
      const minG = Math.min(gradX, gradY);
      return maxG > 3.0 && minG >= maxG * 0.25;
    };

    const minSide = Math.min(w, h);
    const candidateSizes = [36, 46, 58, 72, 90, 112, 140, 174].filter(
      (s) => s <= minSide * 0.95
    );
    if (candidateSizes.length === 0 && minSide >= 20) {
      candidateSizes.push(Math.floor(minSide * 0.85));
    }

    const coarseSites: CoarseSite[] = [];
    const coarseMinScore = isPortrait ? 0.58 : 0.56;
    const refinedMinScore = isPortrait ? 0.75 : 0.76;
    const scoresBuf = new Float32Array(templates.length);

    for (const sz of candidateSizes) {
      const stride = Math.max(4, Math.round(sz * 0.09));
      for (let y = 0; y <= h - sz; y += stride) {
        for (let x = 0; x <= w - sz; x += stride) {
          if (!fillPatchFromIntegral(x, y, sz, true)) continue;

          let bestS = -1;
          for (let t = 0; t < templates.length; t++) {
            const sc = scorePatchAgainstTemplate(patchRgb, templates[t]);
            scoresBuf[t] = sc;
            if (sc > bestS) bestS = sc;
          }

          if (bestS >= coarseMinScore) {
            // Keep top-5 candidate templates at this site so sibling tiers
            // (e.g. 强固模具 vs 重型强固模具) compete fairly at the refined alignment
            const topIdx: number[] = [];
            for (let k = 0; k < 5 && k < templates.length; k++) {
              let bt = -1;
              let bs = -2;
              for (let t = 0; t < templates.length; t++) {
                if (scoresBuf[t] > bs && !topIdx.includes(t)) {
                  bs = scoresBuf[t];
                  bt = t;
                }
              }
              if (bt >= 0) topIdx.push(bt);
            }
            coarseSites.push({
              x,
              y,
              size: sz,
              bestScore: bestS,
              topTemplateIndices: topIdx,
            });
          }
        }
      }
    }

    // Same-scale spatial NMS over coarse candidate sites so unrefined off-scale windows
    // (e.g. 36px sub-patches or 174px super-boxes that later fail refinedMinScore)
    // can never prematurely suppress the true icon scale before refinement!
    coarseSites.sort((a, b) => b.bestScore - a.bestScore);
    const keptSites: CoarseSite[] = [];
    for (const site of coarseSites) {
      if (
        keptSites.some(
          (k) =>
            k.size === site.size &&
            overlapsBox(k.x, k.y, k.size, site.x, site.y, site.size)
        )
      ) {
        continue;
      }
      keptSites.push(site);
    }

    const refinedHits: RawDetection[] = [];
    for (const site of keptSites) {
      let bestHit: RawDetection | null = null;
      const step = Math.max(2, Math.round(site.size * 0.035));
      for (const sf of [0.92, 0.96, 1.0, 1.04, 1.08]) {
        const rsz = Math.round(site.size * sf);
        if (rsz < 22 || rsz > minSide) continue;
        for (let dy = -2; dy <= 2; dy++) {
          for (let dx = -2; dx <= 2; dx++) {
            const rx = site.x + dx * step;
            const ry = site.y + dy * step;
            if (rx < 0 || ry < 0 || rx + rsz > w || ry + rsz > h) continue;
            fillPatchFromIntegral(rx, ry, rsz, false);
            for (const tidx of site.topTemplateIndices) {
              const sc = scorePatchAgainstTemplate(patchRgb, templates[tidx]);
              if (sc >= refinedMinScore && (!bestHit || sc > bestHit.score)) {
                bestHit = {
                  templateId: templates[tidx].id,
                  x: rx,
                  y: ry,
                  size: rsz,
                  score: sc,
                };
              }
            }
          }
        }
      }
      if (bestHit) {
        refinedHits.push(bestHit);
      }
    }

    refinedHits.sort((a, b) => b.score - a.score);
    const spatialKept: RawDetection[] = [];
    const seenTemplates = new Set<string>();
    for (const hit of refinedHits) {
      if (seenTemplates.has(hit.templateId)) continue;
      if (spatialKept.some((k) => overlapsDetection(k, hit))) continue;
      spatialKept.push(hit);
      seenTemplates.add(hit.templateId);
    }

    if (spatialKept.length === 0) {
      return { workCanvas, detections: [] };
    }

    // Dominant grid-scale & confidence consistency filter:
    // All cards in a single backpack/roster screenshot render at one uniform UI grid size.
    spatialKept.sort((a, b) => b.score - a.score);
    const topScore = spatialKept[0].score;
    const anchorHits = spatialKept.filter((d) => d.score >= topScore - 0.09);
    const sortedAnchorSizes = anchorHits
      .map((d) => d.size)
      .sort((a, b) => a - b);
    const dominantSize =
      sortedAnchorSizes[Math.floor(sortedAnchorSizes.length / 2)];
    const adaptiveFloor = Math.max(
      isPortrait ? 0.75 : 0.74,
      topScore - 0.16
    );

    const consistent = spatialKept.filter(
      (d) =>
        d.score >= adaptiveFloor &&
        d.size >= dominantSize * 0.76 &&
        d.size <= dominantSize * 1.32
    );

    return { workCanvas, detections: consistent };
  } finally {
    URL.revokeObjectURL(url);
  }
}

function cropToDataUrl(
  canvas: HTMLCanvasElement,
  x: number,
  y: number,
  w: number,
  h: number
): string {
  const sx = Math.max(0, Math.round(x));
  const sy = Math.max(0, Math.round(y));
  const sw = Math.max(1, Math.min(canvas.width - sx, Math.round(w)));
  const sh = Math.max(1, Math.min(canvas.height - sy, Math.round(h)));
  const out = document.createElement("canvas");
  out.width = sw;
  out.height = sh;
  out.getContext("2d")!.drawImage(canvas, sx, sy, sw, sh, 0, 0, sw, sh);
  return out.toDataURL("image/png");
}

export async function recognizeInventoryScreenshots(
  files: File[]
): Promise<RecognizedInventoryHit[]> {
  const templates = await getItemTemplates();
  const byItem = new Map<string, RecognizedInventoryHit>();

  for (const file of files) {
    const { workCanvas, detections } = await scanImageWithTemplates(
      file,
      templates,
      false
    );
    for (const det of detections) {
      const item = PLANNER_CATALOG.items[det.templateId];
      if (!item) continue;

      const parsed = readBadgeNumber(
        workCanvas,
        det.x - det.size * 0.12,
        det.y + det.size * 0.68,
        det.size * 1.24,
        det.size * 0.8,
        99_999
      );

      const cropDataUrl = cropToDataUrl(
        workCanvas,
        det.x - det.size * 0.1,
        det.y - det.size * 0.06,
        det.size * 1.2,
        det.size * 1.42
      );

      const unit =
        item.id === "item_gold"
          ? "万"
          : item.category === "currency_exp"
            ? "本"
            : "个";

      const prev = byItem.get(item.id);
      if (!prev || det.score > prev.matchScore) {
        byItem.set(item.id, {
          itemId: item.id,
          name: item.name,
          icon: item.icon,
          rarity: item.rarity,
          unit,
          count: parsed.value ?? 1,
          countConfidence: parsed.confidence,
          matchScore: det.score,
          cropDataUrl,
          selected: true,
        });
      }
    }
  }

  return [...byItem.values()].sort(
    (a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore
  );
}

export async function recognizeRosterScreenshots(
  files: File[]
): Promise<RecognizedRosterHit[]> {
  const templates = await getOperatorTemplates();
  const byOp = new Map<string, RecognizedRosterHit>();

  for (const file of files) {
    const { workCanvas, detections } = await scanImageWithTemplates(
      file,
      templates,
      true
    );
    for (const det of detections) {
      const op = PLANNER_CATALOG.operators[det.templateId];
      if (!op) continue;

      // det is the central 80%×74% portrait face crop; card level footer sits at +0.85..+1.90 of det.size
      const parsedLv = readBadgeNumber(
        workCanvas,
        det.x - det.size * 0.18,
        det.y + det.size * 0.85,
        det.size * 1.36,
        det.size * 1.05,
        90
      );
      const level = parsedLv.value ?? 80;
      const elite = level >= 80 ? 4 : minBreakForLevel(level);

      const cropDataUrl = cropToDataUrl(
        workCanvas,
        det.x - det.size * 0.14,
        det.y - det.size * 0.08,
        det.size * 1.28,
        det.size * 1.85
      );

      const prev = byOp.get(op.name);
      if (!prev || det.score > prev.matchScore) {
        byOp.set(op.name, {
          operatorName: op.name,
          rarity: op.rarity,
          level,
          elite,
          levelConfidence: parsedLv.confidence,
          matchScore: det.score,
          cropDataUrl,
          selected: true,
        });
      }
    }
  }

  return [...byOp.values()].sort(
    (a, b) => b.rarity - a.rarity || b.matchScore - a.matchScore
  );
}
