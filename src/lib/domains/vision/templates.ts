import { resolveOperatorPortrait } from "#lib/domains/operators/operators.gen";
import {
  ensurePlannerCatalog,
  getPlannerCatalog,
  getPlannerOperators,
} from "#lib/domains/planner/catalog";
import { getItemImageUrl, getOperatorImageUrl } from "#lib/utils/assets/urls";

export const TPL_SIZE = 20;

export interface MaskedTemplate {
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

let cachedItemTemplatesPromise: Promise<MaskedTemplate[]> | null = null;
let cachedOperatorTemplatesPromise: Promise<MaskedTemplate[]> | null = null;
let scratchTemplateCanvas: OffscreenCanvas | null = null;
let scratchTemplateCtx: OffscreenCanvasRenderingContext2D | null = null;

function getTemplateScratchContext(): OffscreenCanvasRenderingContext2D {
  if (!scratchTemplateCanvas || !scratchTemplateCtx) {
    scratchTemplateCanvas = new OffscreenCanvas(TPL_SIZE, TPL_SIZE);
    scratchTemplateCtx = scratchTemplateCanvas.getContext("2d", {
      willReadFrequently: true,
    })!;
  }
  return scratchTemplateCtx;
}

export function areItemTemplatesCached(): boolean {
  return cachedItemTemplatesPromise !== null;
}

export function areOperatorTemplatesCached(): boolean {
  return cachedOperatorTemplatesPromise !== null;
}

export async function loadImageBitmap(src: string): Promise<ImageBitmap> {
  if (!src) {
    throw new Error("无法加载图片资源：资源路径为空");
  }
  const response = await fetch(src);
  if (!response.ok) {
    throw new Error(`无法加载图片资源: ${src}`);
  }
  const blob = await response.blob();
  return createImageBitmap(blob);
}

export function buildTemplateFromBitmap(
  id: string,
  name: string,
  iconUrl: string,
  img: ImageBitmap,
  isPortrait: boolean,
): MaskedTemplate {
  const ctx = getTemplateScratchContext();
  ctx.clearRect(0, 0, TPL_SIZE, TPL_SIZE);

  if (isPortrait) {
    // Central face/hair crop (skip outer border & bottom UI text overlay)
    const sx = img.width * 0.1;
    const sy = img.height * 0.06;
    const sw = img.width * 0.8;
    const sh = img.height * 0.74;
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
      if (data[idx * 4 + 3] >= alphaGate) maskList.push(idx);
    }
  }

  if (maskList.length < 36) {
    maskList.length = 0;
    for (let y = 0; y < maxY; y++) {
      for (let x = 0; x < TPL_SIZE; x++) {
        const idx = y * TPL_SIZE + x;
        if (isPortrait || data[idx * 4 + 3] >= 48) maskList.push(idx);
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

export function scorePatchAgainstTemplate(
  patchRgb: Float32Array,
  tpl: MaskedTemplate,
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
  return 0.64 * (dot / std) + 0.36 * (1 - colorDiffSum / n);
}

export async function getItemTemplates(): Promise<MaskedTemplate[]> {
  if (!cachedItemTemplatesPromise) {
    cachedItemTemplatesPromise = (async () => {
      await ensurePlannerCatalog();
      const catalog = getPlannerCatalog();
      return Promise.all(
        Object.values(catalog.items).map(async (item) => {
          const url = getItemImageUrl(item.icon);
          const bitmap = await loadImageBitmap(url);
          try {
            return buildTemplateFromBitmap(item.id, item.name, url, bitmap, false);
          } finally {
            bitmap.close();
          }
        }),
      );
    })().catch((err: unknown) => {
      cachedItemTemplatesPromise = null;
      throw err;
    });
  }
  return cachedItemTemplatesPromise;
}

export async function getOperatorTemplates(): Promise<MaskedTemplate[]> {
  if (!cachedOperatorTemplatesPromise) {
    cachedOperatorTemplatesPromise = (async () => {
      await ensurePlannerCatalog();
      const operators = getPlannerOperators();
      return Promise.all(
        operators.map(async (op) => {
          const rawPortrait = op.portrait || resolveOperatorPortrait(op.id);
          const url = getOperatorImageUrl(rawPortrait);
          const bitmap = await loadImageBitmap(url);
          try {
            return buildTemplateFromBitmap(op.id, op.name, url, bitmap, true);
          } finally {
            bitmap.close();
          }
        }),
      );
    })().catch((err: unknown) => {
      cachedOperatorTemplatesPromise = null;
      throw err;
    });
  }
  return cachedOperatorTemplatesPromise;
}
