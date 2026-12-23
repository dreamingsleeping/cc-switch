import { invoke } from "@tauri-apps/api/core";

export interface SdkComponent {
  id: string;
  version: string;
  cliVersion: string;
}

export interface SdkRuntimeStatus {
  components: SdkComponent[];
  loadedComponents: SdkComponent[] | null;
  latestComponents: SdkComponent[] | null;
  installedVersion: string | null;
  availableVersion: string | null;
  updateAvailable: boolean;
  pendingLoad: boolean;
}

export const sdkRuntimeApi = {
  status: () => invoke<SdkRuntimeStatus>("get_sdk_runtime_status"),
  check: () => invoke<SdkRuntimeStatus>("check_sdk_runtime_updates"),
  install: (componentId: string, expectedVersion: string) =>
    invoke<SdkRuntimeStatus>("install_sdk_runtime_update", {
      componentId,
      expectedVersion,
    }),
};
