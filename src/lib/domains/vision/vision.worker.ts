import type { BirpcReturn } from "birpc";
import { exposeWorkerRpc } from "#lib/utils/worker-rpc";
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

rpc = exposeWorkerRpc<VisionWorkerApi, VisionWorkerClientApi>(api, {
  eventNames: ["onProgress"],
});
