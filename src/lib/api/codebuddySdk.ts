import { invoke } from "@tauri-apps/api/core";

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
};
