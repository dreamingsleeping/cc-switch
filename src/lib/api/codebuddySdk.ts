import { invoke } from "@tauri-apps/api/core";
import { fetchModelsForConfig } from "./model-fetch";

export type CodeBuddySdkRegion = "cn" | "global";

export interface CodeBuddySdkAccount {
  id: string;
  region: CodeBuddySdkRegion | string;
  userId: string;
  userName: string;
  userNickname: string;
  authenticatedAt: number;
  enterpriseId?: string;
  enterprise?: string;
  regionVerified: boolean;
  sdkReady: boolean;
  source: "sdk" | "workbuddy";
}

export interface CodeBuddySdkLoginProgress {
  authUrl?: string | null;
  complete: boolean;
  error?: string | null;
  accountId?: string | null;
}

export const codeBuddySdkApi = {
  startLogin: (region: CodeBuddySdkRegion) =>
    invoke<string>("codebuddy_sdk_start_login", { region }),
  pollLogin: (flowId: string) =>
    invoke<CodeBuddySdkLoginProgress>("codebuddy_sdk_poll_login", { flowId }),
  cancelLogin: (flowId: string) =>
    invoke<void>("codebuddy_sdk_cancel_login", { flowId }),
  listAccounts: () =>
    invoke<CodeBuddySdkAccount[]>("codebuddy_sdk_list_accounts"),
  removeAccount: (accountId: string) =>
    invoke<CodeBuddySdkAccount[]>("codebuddy_sdk_remove_account", {
      accountId,
    }),
  restartGateway: () => invoke("restart_qoder_gateway"),
  listModels: async (accountId: string) => {
    if (!/^cb-(cn|global)-[a-f0-9]{32}$/.test(accountId)) {
      throw new Error("CodeBuddy SDK 账号标识无效");
    }
    const key = await invoke<string>("get_qoder_gateway_local_key");
    const base = `http://127.0.0.1:8090/accounts/${accountId}/v1`;
    return fetchModelsForConfig(base, key, false, `${base}/models`);
  },
};
