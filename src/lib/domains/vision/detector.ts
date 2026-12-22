import { clamp } from "#lib/utils/math";
import {
  loadImage,
  scorePatchAgainstTemplate,
  TPL_SIZE,
  type MaskedTemplate,
} from "./templates";

interface CoarseSite {
  x: number;
  y: number;
  size: number;
  bestScore: number;
  topTemplateIndices: number[];
}

export interface RawDetection {
  templateId: string;
  x: number;
  y: number;
  size: number;
  score: number;
}

/**
 * Suppresses overlapping, nested (small sub-patch inside larger card), or closely centered boxes.
 */
export function overlapsBox(
  ax: number,
  ay: number,
  asize: number,
  bx: number,
  by: number,
  bsize: number,
): boolean {
  const acx = ax + asize * 0.5;
  const acy = ay + asize * 0.5;
  const bcx = bx + bsize * 0.5;
  const bcy = by + bsize * 0.5;
  if (Math.hypot(acx - bcx, acy - bcy) < 0.72 * Math.max(asize, bsize)) {
    return true;
  }

  const xOverlap = Math.min(ax + asize, bx + bsize) - Math.max(ax, bx);
  const yOverlap = Math.min(ay + asize, by + bsize) - Math.max(ay, by);
  const ix = Math.max(0, xOverlap);
  const iy = Math.max(0, yOverlap);
  const inter = ix * iy;
  if (inter <= 0) return false;

  const areaA = asize * asize;
  const areaB = bsize * bsize;
  const containment = inter / Math.min(areaA, areaB);
  const iou = inter / (areaA + areaB - inter);
  return containment > 0.24 || iou > 0.22;
}

/**
 * Applies template deduplication, spatial NMS, and dominant grid-scale consistency filtering.
 */
export function suppressOverlappingDetections(
  refinedHits: readonly RawDetection[],
  isPortrait: boolean,
): RawDetection[] {
  const sorted = [...refinedHits].sort((a, b) => b.score - a.score);
  const spatialKept: RawDetection[] = [];
  const seenTemplates = new Set<string>();

  for (const hit of sorted) {
    if (seenTemplates.has(hit.templateId)) continue;
    if (spatialKept.some((k) => overlapsBox(k.x, k.y, k.size, hit.x, hit.y, hit.size))) {
      continue;
    }
    spatialKept.push(hit);
    seenTemplates.add(hit.templateId);
  }
  if (spatialKept.length === 0) return [];

  const topScore = spatialKept[0].score;
  const anchorHits = spatialKept.filter((d) => d.score >= topScore - 0.09);
  const sortedAnchorSizes = anchorHits.map((d) => d.size).sort((a, b) => a - b);
  const dominantSize = sortedAnchorSizes[Math.floor(sortedAnchorSizes.length / 2)];
  const adaptiveFloor = Math.max(isPortrait ? 0.75 : 0.74, topScore - 0.16);

  return spatialKept.filter(
    (d) =>
      d.score >= adaptiveFloor &&
      d.size >= dominantSize * 0.76 &&
      d.size <= dominantSize * 1.32,
  );
}

interface IntegralImage {
  w: number;
  h: number;
  strideW: number;
  sumR: Float64Array;
  sumG: Float64Array;
  sumB: Float64Array;
}

function buildIntegralImage(data: Uint8ClampedArray, w: number, h: number): IntegralImage {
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
      rowR += data[p] / 255;
      rowG += data[p + 1] / 255;
      rowB += data[p + 2] / 255;
      sumR[curRow + x + 1] = sumR[prevRow + x + 1] + rowR;
      sumG[curRow + x + 1] = sumG[prevRow + x + 1] + rowG;
      sumB[curRow + x + 1] = sumB[prevRow + x + 1] + rowB;
    }
  }
  return { w, h, strideW, sumR, sumG, sumB };
}

function fillPatchFromIntegral(
  integral: IntegralImage,
  patchRgb: Float32Array,
  xBounds: Int32Array,
  yBounds: Int32Array,
  wx: number,
  wy: number,
  sz: number,
  check2DTexture: boolean,
): boolean {
  const { w, h, strideW, sumR, sumG, sumB } = integral;
  for (let i = 0; i <= TPL_SIZE; i++) {
    xBounds[i] = wx + Math.round((i * sz) / TPL_SIZE);
    yBounds[i] = wy + Math.round((i * sz) / TPL_SIZE);
  }
  let mean = 0;
  for (let gy = 0; gy < TPL_SIZE; gy++) {
    const y0 = yBounds[gy];
    const y1 = clamp(yBounds[gy + 1], y0 + 1, h);
    const r0 = y0 * strideW;
    const r1 = y1 * strideW;
    const dy = y1 - y0;
    for (let gx = 0; gx < TPL_SIZE; gx++) {
      const x0 = xBounds[gx];
      const x1 = clamp(xBounds[gx + 1], x0 + 1, w);
      const invArea = 1 / (dy * (x1 - x0));
      const r = (sumR[r1 + x1] - sumR[r0 + x1] - sumR[r1 + x0] + sumR[r0 + x0]) * invArea;
      const g = (sumG[r1 + x1] - sumG[r0 + x1] - sumG[r1 + x0] + sumG[r0 + x0]) * invArea;
      const b = (sumB[r1 + x1] - sumB[r0 + x1] - sumB[r1 + x0] + sumB[r0 + x0]) * invArea;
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
  return maxG > 3.0 && Math.min(gradX, gradY) >= maxG * 0.25;
}

export async function scanImageWithTemplates(
  file: File,
  templates: readonly MaskedTemplate[],
  isPortrait: boolean,
): Promise<{ workCanvas: HTMLCanvasElement; detections: RawDetection[] }> {
  const url = URL.createObjectURL(file);
  try {
    const img = await loadImage(url);
    const maxEdge = Math.max(img.naturalWidth, img.naturalHeight);
    const ratio = Math.min(1, 960 / maxEdge);
    const w = Math.max(32, Math.round(img.naturalWidth * ratio));
    const h = Math.max(32, Math.round(img.naturalHeight * ratio));

    const workCanvas = document.createElement("canvas");
    workCanvas.width = w;
    workCanvas.height = h;
    const wctx = workCanvas.getContext("2d", { willReadFrequently: true })!;
    wctx.drawImage(img, 0, 0, w, h);

    const integral = buildIntegralImage(wctx.getImageData(0, 0, w, h).data, w, h);
    const patchRgb = new Float32Array(TPL_SIZE * TPL_SIZE * 3);
    const xBounds = new Int32Array(TPL_SIZE + 1);
    const yBounds = new Int32Array(TPL_SIZE + 1);
    const minSide = Math.min(w, h);
    const candidateSizes = [36, 46, 58, 72, 90, 112, 140, 174].filter((s) => s <= minSide * 0.95);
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
          if (!fillPatchFromIntegral(integral, patchRgb, xBounds, yBounds, x, y, sz, true)) continue;
          let bestS = -1;
          for (let t = 0; t < templates.length; t++) {
            const sc = scorePatchAgainstTemplate(patchRgb, templates[t]);
            scoresBuf[t] = sc;
            if (sc > bestS) bestS = sc;
          }
          if (bestS >= coarseMinScore) {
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
            coarseSites.push({ x, y, size: sz, bestScore: bestS, topTemplateIndices: topIdx });
          }
        }
      }
    }

    coarseSites.sort((a, b) => b.bestScore - a.bestScore);
    const keptSites: CoarseSite[] = [];
    for (const site of coarseSites) {
      if (keptSites.some((k) => k.size === site.size && overlapsBox(k.x, k.y, k.size, site.x, site.y, site.size))) {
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
            fillPatchFromIntegral(integral, patchRgb, xBounds, yBounds, rx, ry, rsz, false);
            for (const tidx of site.topTemplateIndices) {
              const sc = scorePatchAgainstTemplate(patchRgb, templates[tidx]);
              if (sc >= refinedMinScore && (!bestHit || sc > bestHit.score)) {
                bestHit = { templateId: templates[tidx].id, x: rx, y: ry, size: rsz, score: sc };
              }
            }
          }
        }
      }
      if (bestHit) refinedHits.push(bestHit);
    }

    return { workCanvas, detections: suppressOverlappingDetections(refinedHits, isPortrait) };
  } finally {
    URL.revokeObjectURL(url);
  }
}
