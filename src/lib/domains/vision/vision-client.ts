import type { BirpcReturn } from "birpc";
import { createWorkerRpcClient } from "#lib/utils/worker-rpc";
import type {
  RecognizedInventoryHit,
  RecognizedRosterHit,
  VisionScanProgress,
} from "./scanner";
import type { VisionWorkerApi, VisionWorkerClientApi } from "./vision.worker";
import VisionWorker from "./vision.worker?worker";

export type { RecognizedInventoryHit, RecognizedRosterHit, VisionScanProgress };

let activeProgressHandler: ((progress: VisionScanProgress) => void) | null = null;
let queueTail: Promise<void> = Promise.resolve();

const workerClient = createWorkerRpcClient<VisionWorkerApi, VisionWorkerClientApi>({
  createWorker: () => new VisionWorker(),
  localApi: {
    onProgress(progress) {
      activeProgressHandler?.(progress);
    },
  },
  errorPrefix: "截图识别",
  disposeReason: "截图识别线程已重置",
});

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    activeProgressHandler = null;
    workerClient.dispose("截图识别线程已释放");
  });
}

function enqueueScan<T>(
  task: (rpc: BirpcReturn<VisionWorkerApi, VisionWorkerClientApi>) => Promise<T>,
  onProgress?: (progress: VisionScanProgress) => void,
): Promise<T> {
  const run = queueTail.then(async () => {
    activeProgressHandler = onProgress ?? null;
    try {
      return await task(workerClient.getRpc());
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
