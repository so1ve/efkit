import { createBirpc, type BirpcReturn } from "birpc";
import {
  scanInventoryScreenshot,
  scanRosterScreenshot,
  type RecognizedInventoryHit,
  type RecognizedRosterHit,
  type VisionScanProgress,
} from "./scanner";

export type VisionWorkerClientApi = {
  onProgress(progress: VisionScanProgress): void;
};

export type VisionWorkerApi = {
  scanInventory(files: readonly Blob[]): Promise<RecognizedInventoryHit[]>;
  scanRoster(files: readonly Blob[]): Promise<RecognizedRosterHit[]>;
};

interface WorkerMessagePort {
  postMessage(data: unknown): void;
  addEventListener(type: "message", listener: (event: MessageEvent) => void): void;
  removeEventListener(type: "message", listener: (event: MessageEvent) => void): void;
}

const workerScope = self as unknown as WorkerMessagePort;
const listenerMap = new WeakMap<(data: unknown) => void, (event: MessageEvent) => void>();

let rpc: BirpcReturn<VisionWorkerClientApi, VisionWorkerApi> | null = null;

const emitProgress = (progress: VisionScanProgress): void => {
  void rpc?.onProgress.asEvent(progress);
};

const api: VisionWorkerApi = {
  scanInventory(files) {
    return scanInventoryScreenshot(files, emitProgress);
  },
  scanRoster(files) {
    return scanRosterScreenshot(files, emitProgress);
  },
};

rpc = createBirpc<VisionWorkerClientApi, VisionWorkerApi>(api, {
  post: (data) => workerScope.postMessage(data),
  on: (fn) => {
    const handler = (event: MessageEvent) => fn(event.data);
    listenerMap.set(fn, handler);
    workerScope.addEventListener("message", handler);
  },
  off: (fn) => {
    const handler = listenerMap.get(fn);
    if (handler) {
      workerScope.removeEventListener("message", handler);
      listenerMap.delete(fn);
    }
  },
  eventNames: ["onProgress"],
});
