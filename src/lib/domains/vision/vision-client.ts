import { createBirpc, type BirpcReturn } from "birpc";
import type {
  RecognizedInventoryHit,
  RecognizedRosterHit,
  VisionScanProgress,
} from "./scanner";
import type { VisionWorkerApi, VisionWorkerClientApi } from "./vision.worker";
import VisionWorker from "./vision.worker?worker";

export type { RecognizedInventoryHit, RecognizedRosterHit, VisionScanProgress };

interface VisionWorkerSlot {
  worker: Worker;
  rpc: BirpcReturn<VisionWorkerApi, VisionWorkerClientApi>;
}

const VISION_RPC_TIMEOUT_MS = 120_000;

let slot: VisionWorkerSlot | null = null;
let activeProgressHandler: ((progress: VisionScanProgress) => void) | null = null;
let queueTail: Promise<void> = Promise.resolve();

function destroyWorker(reason?: string): void {
  if (!slot) return;
  const current = slot;
  slot = null;
  const err = new Error(reason ?? "截图识别线程已重置");
  try {
    current.rpc.$close(err);
  } catch {
    // ignore close errors
  }
  try {
    current.worker.terminate();
  } catch {
    // ignore terminate errors
  }
}

export function disposeVisionWorker(): void {
  activeProgressHandler = null;
  destroyWorker("截图识别线程已释放");
}

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    disposeVisionWorker();
  });
}

function getVisionWorkerSlot(): VisionWorkerSlot {
  if (typeof Worker === "undefined") {
    throw new Error("当前环境不支持 Web Worker");
  }
  if (!slot) {
    const worker = new VisionWorker();
    const listeners = new Map<(data: unknown) => void, (e: MessageEvent) => void>();
    const rpc = createBirpc<VisionWorkerApi, VisionWorkerClientApi>(
      {
        onProgress(progress) {
          activeProgressHandler?.(progress);
        },
      },
      {
        post: (data) => worker.postMessage(data),
        on: (fn) => {
          const handler = (e: MessageEvent) => fn(e.data);
          listeners.set(fn, handler);
          worker.addEventListener("message", handler);
        },
        off: (fn) => {
          const handler = listeners.get(fn);
          if (handler) {
            worker.removeEventListener("message", handler);
            listeners.delete(fn);
          }
        },
        timeout: VISION_RPC_TIMEOUT_MS,
      },
    );
    worker.onmessageerror = () => {
      destroyWorker("截图识别结果反序列化失败，请重试");
    };
    worker.onerror = (event: ErrorEvent) => {
      const detail = event.message?.trim();
      destroyWorker(detail ? `截图识别线程异常：${detail}` : "截图识别线程异常，请重试");
    };
    slot = { worker, rpc };
  }
  return slot;
}

function enqueueScan<T>(
  task: (rpc: BirpcReturn<VisionWorkerApi, VisionWorkerClientApi>) => Promise<T>,
  onProgress?: (progress: VisionScanProgress) => void,
): Promise<T> {
  const run = queueTail.then(async () => {
    activeProgressHandler = onProgress ?? null;
    try {
      const workerSlot = getVisionWorkerSlot();
      return await task(workerSlot.rpc);
    } finally {
      activeProgressHandler = null;
    }
  });
  queueTail = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
}

export function scanInventoryInWorker(
  files: readonly Blob[],
  onProgress?: (progress: VisionScanProgress) => void,
): Promise<RecognizedInventoryHit[]> {
  return enqueueScan((rpc) => rpc.scanInventory([...files]), onProgress);
}

export function scanRosterInWorker(
  files: readonly Blob[],
  onProgress?: (progress: VisionScanProgress) => void,
): Promise<RecognizedRosterHit[]> {
  return enqueueScan((rpc) => rpc.scanRoster([...files]), onProgress);
}
