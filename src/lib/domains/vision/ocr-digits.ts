import { clamp } from "#lib/utils/math";
export const DIGIT_BOX_W = 14;
export const DIGIT_BOX_H = 18;
const DIGIT_PAD = 2;

export interface DigitGlyph {
  digit: number;
  bitmap: Float32Array;
}

export interface ConnectedBlob {
  x1: number; y1: number; x2: number; y2: number;
  w: number; h: number; area: number;
}

export interface ClassifiedDigitBlob extends ConnectedBlob {
  digit: number;
  corr: number;
}

const BITMAP_GLYPHS: readonly (readonly string[])[] = [
  ["01111110", "11100111", "11000011", "11000011", "11000011", "11000011", "11000011", "11000011", "11000011", "11000011", "11100111", "01111110"],
  ["00011100", "00111100", "01111100", "00011100", "00011100", "00011100", "00011100", "00011100", "00011100", "00011100", "01111111", "01111111"],
  ["01111110", "11100111", "11000011", "00000011", "00000110", "00001100", "00011000", "00110000", "01100000", "11000000", "11111111", "11111111"],
  ["01111110", "11100111", "00000011", "00000011", "00011110", "00011110", "00000011", "00000011", "00000011", "11000011", "11100111", "01111110"],
  ["00001110", "00011110", "00110110", "01100110", "11000110", "11000110", "11111111", "11111111", "00000110", "00000110", "00000110", "00000110"],
  ["11111111", "11111111", "11000000", "11000000", "11111110", "11100111", "00000011", "00000011", "00000011", "11000011", "11100111", "01111110"],
  ["00111110", "01100111", "11000000", "11000000", "11111110", "11100111", "11000011", "11000011", "11000011", "11000011", "11100111", "01111110"],
  ["11111111", "11111111", "00000011", "00000110", "00001100", "00001100", "00011000", "00011000", "00110000", "00110000", "00110000", "00110000"],
  ["01111110", "11100111", "11000011", "11000011", "01111110", "01111110", "11000011", "11000011", "11000011", "11000011", "11100111", "01111110"],
  ["01111110", "11100111", "11000011", "11000011", "11000011", "11100111", "01111111", "00000011", "00000011", "00000011", "11100110", "01111100"],
];

let cachedDigitGlyphs: DigitGlyph[] | null = null;

function makeOffscreenCanvas(
  w: number,
  h: number,
): [OffscreenCanvas, OffscreenCanvasRenderingContext2D] {
  const canvas = new OffscreenCanvas(w, h);
  return [canvas, canvas.getContext("2d", { willReadFrequently: true })!];
}

function normalizeGlyphCanvas(
  srcCanvas: OffscreenCanvas,
  sx: number, sy: number, sw: number, sh: number,
  boxCtx: OffscreenCanvasRenderingContext2D,
): Float32Array {
  boxCtx.fillStyle = "#000";
  boxCtx.fillRect(0, 0, DIGIT_BOX_W, DIGIT_BOX_H);
  const scale = Math.min((DIGIT_BOX_W - DIGIT_PAD * 2) / Math.max(1, sw), (DIGIT_BOX_H - DIGIT_PAD * 2) / Math.max(1, sh));
  const dw = Math.max(1.5, sw * scale), dh = Math.max(2, sh * scale);
  boxCtx.drawImage(srcCanvas, sx, sy, sw, sh, (DIGIT_BOX_W - dw) * 0.5, (DIGIT_BOX_H - dh) * 0.5, dw, dh);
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

export function getDigitGlyphs(): DigitGlyph[] {
  if (cachedDigitGlyphs) return cachedDigitGlyphs;
  const out: DigitGlyph[] = [];
  const fonts = [
    '700 22px "Barlow Condensed", sans-serif',
    "700 20px Inter, system-ui, sans-serif",
    "600 20px sans-serif",
    "700 20px monospace",
  ];
  const [c, ctx] = makeOffscreenCanvas(36, 36);
  const [, boxCtx] = makeOffscreenCanvas(DIGIT_BOX_W, DIGIT_BOX_H);

  for (const font of fonts) {
    for (let d = 0; d <= 9; d++) {
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, 36, 36);
      ctx.fillStyle = "#fff";
      ctx.font = font;
      ctx.textBaseline = "top";
      ctx.fillText(String(d), 4, 4);
      const img = ctx.getImageData(0, 0, 36, 36).data;
      let minX = 36, minY = 36, maxX = 0, maxY = 0;
      for (let y = 0; y < 36; y++) {
        for (let x = 0; x < 36; x++) {
          if (img[(y * 36 + x) * 4] > 96) {
            minX = Math.min(minX, x); maxX = Math.max(maxX, x);
            minY = Math.min(minY, y); maxY = Math.max(maxY, y);
          }
        }
      }
      if (maxX >= minX && maxY >= minY) {
        out.push({ digit: d, bitmap: normalizeGlyphCanvas(c, minX, minY, maxX - minX + 1, maxY - minY + 1, boxCtx) });
      }
    }
  }

  for (let d = 0; d <= 9; d++) {
    const rows = BITMAP_GLYPHS[d];
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, 36, 36);
    ctx.fillStyle = "#fff";
    let minX = rows[0].length, maxX = 0;
    for (let y = 0; y < rows.length; y++) {
      for (let x = 0; x < rows[0].length; x++) {
        if (rows[y][x] === "1") {
          ctx.fillRect(x * 2, y * 2, 2, 2);
          minX = Math.min(minX, x); maxX = Math.max(maxX, x);
        }
      }
    }
    out.push({ digit: d, bitmap: normalizeGlyphCanvas(c, minX * 2, 0, (maxX - minX + 1) * 2, rows.length * 2, boxCtx) });
  }

  cachedDigitGlyphs = out;
  return out;
}

export function scoreGlyphPatch(vec: Float32Array, glyphs: readonly DigitGlyph[]): { digit: number; corr: number } {
  let digit = -1, corr = -1;
  for (const g of glyphs) {
    let dot = 0;
    for (let i = 0; i < vec.length; i++) dot += vec[i] * g.bitmap[i];
    if (dot > corr) { corr = dot; digit = g.digit; }
  }
  return { digit, corr };
}

export function extractConnectedBlobs(
  bin: Uint8Array,
  width: number,
  height: number,
  visited = new Uint8Array(width * height),
  queue = new Int32Array(width * height),
): ConnectedBlob[] {
  visited.fill(0);
  const blobs: ConnectedBlob[] = [];
  const maxDigitH = Math.min(height - 2, Math.round(height * 0.72));
  const minDigitH = Math.max(9, Math.round(height * 0.14));

  for (let y = 1; y < height - 1; y++) {
    for (let x = 1; x < width - 1; x++) {
      const start = y * width + x;
      if (!bin[start] || visited[start]) continue;
      let head = 0, tail = 0;
      queue[tail++] = start;
      visited[start] = 1;
      let bx1 = x, bx2 = x, by1 = y, by2 = y;

      while (head < tail) {
        const cur = queue[head++];
        const cy = Math.floor(cur / width), cx = cur - cy * width;
        if (cx < bx1) bx1 = cx; if (cx > bx2) bx2 = cx;
        if (cy < by1) by1 = cy; if (cy > by2) by2 = cy;
        for (let dy = -1; dy <= 1; dy++) {
          const ny = cy + dy;
          if (ny < 0 || ny >= height) continue;
          for (let dx = -1; dx <= 1; dx++) {
            const nx = cx + dx;
            if ((dx === 0 && dy === 0) || nx < 0 || nx >= width) continue;
            const ni = ny * width + nx;
            if (bin[ni] && !visited[ni]) { visited[ni] = 1; queue[tail++] = ni; }
          }
        }
      }

      const bw = bx2 - bx1 + 1, bh = by2 - by1 + 1, aspect = bw / bh;
      if (bh >= minDigitH && bh <= maxDigitH && bw >= 2 && bw <= Math.round(bh * 1.08) && aspect >= 0.15 && aspect <= 1.08 && tail >= 10 && bx1 > 0 && bx2 < width - 1) {
        blobs.push({ x1: bx1, y1: by1, x2: bx2, y2: by2, w: bw, h: bh, area: tail });
      }
    }
  }
  return blobs;
}

export interface BadgeNumberResult {
  value: number | null;
  confidence: "high" | "low";
  unitSuffix: "wan" | null;
}

export interface ReadBadgeOptions {
  detectUnit?: boolean;
}

function extractRawComponents(
  bin: Uint8Array,
  width: number,
  height: number,
  visited = new Uint8Array(width * height),
  queue = new Int32Array(width * height),
): ConnectedBlob[] {
  visited.fill(0);
  const blobs: ConnectedBlob[] = [];
  for (let y = 1; y < height - 1; y++) {
    for (let x = 1; x < width - 1; x++) {
      const start = y * width + x;
      if (!bin[start] || visited[start]) continue;
      let head = 0;
      let tail = 0;
      queue[tail++] = start;
      visited[start] = 1;
      let bx1 = x, bx2 = x, by1 = y, by2 = y;

      while (head < tail) {
        const cur = queue[head++];
        const cy = Math.floor(cur / width);
        const cx = cur - cy * width;
        if (cx < bx1) bx1 = cx;
        if (cx > bx2) bx2 = cx;
        if (cy < by1) by1 = cy;
        if (cy > by2) by2 = cy;
        for (let dy = -1; dy <= 1; dy++) {
          const ny = cy + dy;
          if (ny < 0 || ny >= height) continue;
          for (let dx = -1; dx <= 1; dx++) {
            const nx = cx + dx;
            if ((dx === 0 && dy === 0) || nx < 0 || nx >= width) continue;
            const ni = ny * width + nx;
            if (bin[ni] && !visited[ni]) {
              visited[ni] = 1;
              queue[tail++] = ni;
            }
          }
        }
      }

      const bw = bx2 - bx1 + 1;
      const bh = by2 - by1 + 1;
      if (tail >= 3 && bx1 > 0 && bx2 < width - 1) {
        blobs.push({ x1: bx1, y1: by1, x2: bx2, y2: by2, w: bw, h: bh, area: tail });
      }
    }
  }
  return blobs;
}

function detectDecimalAndWanSuffix(
  list: readonly ClassifiedDigitBlob[],
  rawBlobs: readonly ConnectedBlob[],
): { value: number; unitSuffix: "wan" | null } {
  const lineH = list.reduce((s, d) => s + d.h, 0) / list.length;
  const lineCy = list.reduce((s, d) => s + (d.y1 + d.y2) * 0.5, 0) / list.length;
  const lineBottom = Math.max(...list.map((d) => d.y2));
  const last = list[list.length - 1];

  // Detect a trailing CJK "万" glyph immediately to the right of the rightmost digit.
  let suffixMinX = Number.POSITIVE_INFINITY;
  let suffixMaxX = Number.NEGATIVE_INFINITY;
  let suffixMinY = Number.POSITIVE_INFINITY;
  let suffixMaxY = Number.NEGATIVE_INFINITY;
  let suffixArea = 0;

  for (const b of rawBlobs) {
    if (b.x1 < last.x2) continue;
    if (b.x1 > last.x2 + lineH * 1.45) continue;
    const bCy = (b.y1 + b.y2) * 0.5;
    if (Math.abs(bCy - lineCy) > lineH * 0.55) continue;
    if (b.h > lineH * 1.65) continue;
    suffixMinX = Math.min(suffixMinX, b.x1);
    suffixMaxX = Math.max(suffixMaxX, b.x2);
    suffixMinY = Math.min(suffixMinY, b.y1);
    suffixMaxY = Math.max(suffixMaxY, b.y2);
    suffixArea += b.area;
  }

  let unitSuffix: "wan" | null = null;
  if (suffixArea >= 12 && Number.isFinite(suffixMinX)) {
    const sw = suffixMaxX - suffixMinX + 1;
    const sh = suffixMaxY - suffixMinY + 1;
    if (
      suffixMinX - last.x2 <= lineH * 0.9 &&
      sw >= lineH * 0.55 &&
      sw <= lineH * 1.75 &&
      sh >= lineH * 0.65 &&
      sh <= lineH * 1.6
    ) {
      unitSuffix = "wan";
    }
  }

  // Detect a decimal dot between adjacent digits (e.g. "42.5万") when unitSuffix === "wan".
  let decimalAfterIdx = -1;
  if (unitSuffix === "wan" && list.length >= 2) {
    for (let i = 0; i < list.length - 1; i++) {
      const left = list[i];
      const right = list[i + 1];
      if (right.x1 - left.x2 < lineH * 0.12) continue;
      const hasDot = rawBlobs.some((b) => {
        if (b.x1 < left.x2 - 1 || b.x2 > right.x1 + 1) return false;
        const bCy = (b.y1 + b.y2) * 0.5;
        return (
          b.w <= lineH * 0.4 &&
          b.h <= lineH * 0.4 &&
          bCy >= lineCy + lineH * 0.1 &&
          b.y2 <= lineBottom + lineH * 0.25
        );
      });
      if (hasDot) {
        decimalAfterIdx = i;
        break;
      }
    }
  }

  const rawDigits = list.map((d) => String(d.digit)).join("");
  const value =
    decimalAfterIdx >= 0
      ? Number(
          `${rawDigits.slice(0, decimalAfterIdx + 1)}.${rawDigits.slice(decimalAfterIdx + 1)}`,
        )
      : Number(rawDigits);

  return { value, unitSuffix };
}

export function decodeBadgeDigits(
  classified: readonly ClassifiedDigitBlob[],
  maxAllowed: number,
  rawBlobs?: readonly ConnectedBlob[],
): { value: number; score: number; unitSuffix: "wan" | null } | null {
  if (classified.length === 0) return null;
  const maxDigits = Math.max(5, String(Math.floor(Math.max(1, maxAllowed))).length);
  let bestParsed: { value: number; score: number; unitSuffix: "wan" | null } | null = null;

  for (const anchor of classified) {
    const acy = (anchor.y1 + anchor.y2) * 0.5;
    const line = classified
      .filter((o) => {
        const hRatio = o.h / anchor.h;
        return Math.abs((o.y1 + o.y2) * 0.5 - acy) <= anchor.h * 0.35 && hRatio >= 0.68 && hRatio <= 1.48;
      })
      .sort((a, b) => a.x1 - b.x1);

    const dedupLine: ClassifiedDigitBlob[] = [];
    for (const item of line) {
      const prev = dedupLine[dedupLine.length - 1];
      if (prev && Math.min(prev.x2, item.x2) - Math.max(prev.x1, item.x1) > 2) {
        if (item.corr > prev.corr) dedupLine[dedupLine.length - 1] = item;
      } else {
        dedupLine.push(item);
      }
    }

    const clusters: ClassifiedDigitBlob[][] = [[dedupLine[0]]];
    for (let i = 1; i < dedupLine.length; i++) {
      const prev = dedupLine[i - 1], cur = dedupLine[i];
      if (cur.x1 - prev.x2 > Math.max(prev.h, cur.h) * 0.62) clusters.push([cur]);
      else clusters[clusters.length - 1].push(cur);
    }

    for (let ci = clusters.length - 1; ci >= 0; ci--) {
      const cl = clusters[ci];
      if (cl.length > maxDigits) continue;
      const subLists = maxAllowed <= 90 && cl.length > 2 ? [cl, cl.slice(-2)] : [cl];
      for (const list of subLists) {
        const { value: val, unitSuffix } = rawBlobs
          ? detectDecimalAndWanSuffix(list, rawBlobs)
          : { value: Number(list.map((d) => String(d.digit)).join("")), unitSuffix: null };
        const avgCorr = list.reduce((s, d) => s + d.corr, 0) / list.length;
        const lineRank = avgCorr + Math.min(2, list.length - 1) * 0.035;
        if (val > 0 && val <= maxAllowed && (!bestParsed || lineRank > bestParsed.score)) {
          bestParsed = { value: val, score: lineRank, unitSuffix };
        }
      }
    }
  }
  return bestParsed;
}

export function readBadgeNumber(
  sourceCanvas: OffscreenCanvas,
  rx: number, ry: number, rw: number, rh: number,
  maxAllowed: number,
  options?: ReadBadgeOptions,
): BadgeNumberResult {
  const x0 = Math.max(0, Math.round(rx)), y0 = Math.max(0, Math.round(ry));
  const w = Math.min(sourceCanvas.width - x0, Math.round(rw));
  const h = Math.min(sourceCanvas.height - y0, Math.round(rh));
  if (w < 12 || h < 8) return { value: null, confidence: "low", unitSuffix: null };

  const scale = clamp(84 / h, 1.25, 2.4);
  const targetW = Math.max(20, Math.round(w * scale)), targetH = Math.max(16, Math.round(h * scale));
  const [, sctx] = makeOffscreenCanvas(targetW, targetH);
  sctx.drawImage(sourceCanvas, x0, y0, w, h, 0, 0, targetW, targetH);
  const rgba = sctx.getImageData(0, 0, targetW, targetH).data;

  const lum = new Float32Array(targetW * targetH);
  let minL = 1, maxL = 0;
  for (let i = 0; i < lum.length; i++) {
    const l = (0.299 * rgba[i * 4] + 0.587 * rgba[i * 4 + 1] + 0.114 * rgba[i * 4 + 2]) / 255;
    lum[i] = l;
    if (l < minL) minL = l; if (l > maxL) maxL = l;
  }
  if (maxL - minL < 0.24) return { value: null, confidence: "low", unitSuffix: null };

  const glyphs = getDigitGlyphs();
  const [, boxCtx] = makeOffscreenCanvas(DIGIT_BOX_W, DIGIT_BOX_H);
  const [patchCanvas, pctx] = makeOffscreenCanvas(1, 1);
  const bin = new Uint8Array(targetW * targetH);
  const visited = new Uint8Array(targetW * targetH);
  const queue = new Int32Array(targetW * targetH);
  let bestParsed: { value: number; score: number; unitSuffix: "wan" | null } | null = null;

  for (const [bright, ratio] of [[true, 0.64], [true, 0.52], [false, 0.34]] as const) {
    const thresh = minL + (maxL - minL) * ratio;
    for (let i = 0; i < lum.length; i++) bin[i] = (bright ? lum[i] >= thresh : lum[i] <= thresh) ? 1 : 0;
    const classified: ClassifiedDigitBlob[] = [];
    for (const b of extractConnectedBlobs(bin, targetW, targetH, visited, queue)) {
      if (patchCanvas.width !== b.w) patchCanvas.width = b.w;
      if (patchCanvas.height !== b.h) patchCanvas.height = b.h;
      const pImg = pctx.createImageData(b.w, b.h);
      for (let yy = 0; yy < b.h; yy++) {
        for (let xx = 0; xx < b.w; xx++) {
          const v = bin[(b.y1 + yy) * targetW + (b.x1 + xx)] ? 255 : 0;
          const o = (yy * b.w + xx) * 4;
          pImg.data[o] = pImg.data[o + 1] = pImg.data[o + 2] = v;
          pImg.data[o + 3] = 255;
        }
      }
      pctx.putImageData(pImg, 0, 0);
      const { digit, corr } = scoreGlyphPatch(normalizeGlyphCanvas(patchCanvas, 0, 0, b.w, b.h, boxCtx), glyphs);
      if (digit >= 0 && corr >= 0.56) classified.push({ ...b, digit, corr });
    }
    const rawBlobs = options?.detectUnit
      ? extractRawComponents(bin, targetW, targetH, visited, queue)
      : undefined;
    const parsed = decodeBadgeDigits(classified, maxAllowed, rawBlobs);
    if (parsed && (!bestParsed || parsed.score > bestParsed.score)) bestParsed = parsed;
  }

  return bestParsed
    ? {
        value: bestParsed.value,
        confidence: bestParsed.score >= 0.7 ? "high" : "low",
        unitSuffix: bestParsed.unitSuffix,
      }
    : { value: null, confidence: "low", unitSuffix: null };
}
