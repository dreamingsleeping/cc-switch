import React, { useEffect, useRef, useState } from "react";
import { Loader2, Plus } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import {
  ManagedAccountsGroup,
  type GroupAccountRow,
} from "@/components/settings/auth/ManagedAccountsGroup";
import {
  ManagedAccountRemoveDialog,
  type ManagedAccountRemoveTarget,
} from "@/components/providers/forms/ManagedAccountRemoveDialog";
import { signedInDate } from "@/components/settings/auth/accountDetails";
import { useTranslation } from "react-i18next";
import { settingsApi, type CodeBuddySdkAccount, type CodeBuddySdkRegion } from "@/lib/api";
import { copyText } from "@/lib/clipboard";
import { toast } from "@/lib/toast";
import { useCodeBuddySdkAuth } from "./hooks/useCodeBuddySdkAuth";

interface CodeBuddySdkAuthSectionProps {
  className?: string;
  mode?: "manage" | "select";
  selectedAccountId?: string | null;
  onAccountSelect?: (accountId: string | null) => void;
  onManageAccounts?: () => void;
  helpSide?: "top" | "bottom";
  fixedRegion?: CodeBuddySdkRegion;
}

function regionLabel(region: string): string {
  return region === "global" ? "国际" : "国内";
}

function accountLabel(account: CodeBuddySdkAccount): string {
  const name = account.userNickname || account.userName || account.userId;
  return account.enterprise ? `${name} · ${account.enterprise}` : name;
}

export const CodeBuddySdkAuthSection: React.FC<
  CodeBuddySdkAuthSectionProps
> = ({
  className,
  mode,
  selectedAccountId,
  onAccountSelect,
  onManageAccounts,
  helpSide,
  fixedRegion,
}) => {
  const { t, i18n } = useTranslation();
  const [selectedRegion, setRegion] = useState<CodeBuddySdkRegion>("cn");
  const [pendingAccountId, setPendingAccountId] = useState<string | null>(null);
  const region = fixedRegion ?? selectedRegion;
  const [removeTarget, setRemoveTarget] =
    React.useState<ManagedAccountRemoveTarget | null>(null);
  const {
    accounts: allAccounts,
    isStatusSuccess,
    isStatusError,
    refetchStatus,
    pollingState,
    authUrl,
    error,
    starting,
    removing,
    completedAccountId,
    startLogin,
    cancelAuth,
    removeAccount,
    reloadGateway,
    reloadingGateway,
  } = useCodeBuddySdkAuth();
  const resolvedMode = mode ?? (onAccountSelect ? "select" : "manage");
  const accounts = allAccounts.filter((account) =>
    (account.region === "cn" || account.region === "global")
    && account.id.startsWith(`cb-${account.region}-`)
    && (!fixedRegion || (account.region === fixedRegion
      && (account.regionVerified || account.source === "workbuddy"))));
  const pendingAccount = accounts.find((account) => account.id === pendingAccountId);
  const hasLegacyDomesticAccount = fixedRegion === "cn" && allAccounts.some((account) =>
    account.region === "cn" && account.id.startsWith("cb-cn-")
    && account.source === "sdk" && !account.regionVerified);
  const selectedAccount = accounts.find((account) => account.id === selectedAccountId && account.sdkReady);
  const busy = starting || pollingState === "polling";
  const gatewayControl = accounts.some((account) => account.sdkReady) ? (
    <div className="space-y-2 text-xs text-fg-2">
      <p>{t("codebuddySdk.gatewayHint", { defaultValue: "登录与删除账号只保存配置。请先结束现有请求，再加载账号并获取模型目录。" })}</p>
      <Button type="button" variant="outline" size="compact"
        disabled={busy || reloadingGateway || (resolvedMode === "select" && !selectedAccount)}
        onClick={() => void reloadGateway(selectedAccount?.id)}>
        {reloadingGateway ? "正在重启网关…" : "加载账号（重启网关）"}
      </Button>
    </div>
  ) : null;
  const lastCompletedRef = useRef<string | null>(null);

  useEffect(() => {
    if (!completedAccountId || (fixedRegion && !completedAccountId.startsWith(`cb-${fixedRegion}-`))) return;
    if (lastCompletedRef.current === completedAccountId) return;
    lastCompletedRef.current = completedAccountId;
    setPendingAccountId(null);
    onAccountSelect?.(completedAccountId);
  }, [completedAccountId, fixedRegion, onAccountSelect]);

  useEffect(() => {
    if (isStatusSuccess && selectedAccountId && !accounts.some((account) =>
      account.id === selectedAccountId && account.sdkReady)) onAccountSelect?.(null);
  }, [isStatusSuccess, selectedAccountId, accounts, onAccountSelect]);

  const handleRemove = async (accountId: string) => {
    const removed = await removeAccount(accountId);
    if (removed && selectedAccountId === accountId) {
      onAccountSelect?.(null);
    }
    return removed;
  };

  const removeDialog = (
    <ManagedAccountRemoveDialog
      target={removeTarget}
      serviceName="WorkBuddy / CodeBuddy SDK"
      users={[]}
      othersRemain={accounts.length > 1}
      pending={removing}
      onConfirm={() => {
        const target = removeTarget;
        setRemoveTarget(null);
        if (!target || target.kind !== "one") return;
        void handleRemove(target.accountId);
      }}
      onCancel={() => setRemoveTarget(null)}
    />
  );

  if (resolvedMode === "manage") {
    const rows: GroupAccountRow[] = accounts.map((account) => {
      const date = signedInDate(account.authenticatedAt, i18n.language);
      return {
        id: account.id,
        login: accountLabel(account),
        details: [
          regionLabel(account.region),
          date
            ? t("authCenter.signedInOn", {
                defaultValue: "{{date}}登录",
                date,
              })
            : null,
        ].filter(Boolean),
        isDefault: false,
        needsReauth: !account.sdkReady,
        removeDisabledReason: account.source === "workbuddy" ? "此账号来自 WorkBuddy 授权中心，请在 WorkBuddy 账号管理中移除。" : undefined,
        users: [],
      };
    });
    return (
      <>
        <ManagedAccountsGroup
          slug="codebuddy-sdk"
          name="WorkBuddy / CodeBuddy SDK"
          iconName="codebuddy"
          help={t("authCenter.group.codebuddySdkHelp", {
            defaultValue:
              "WorkBuddy／CodeBuddy 官方 TypeScript SDK 的网页登录账号，用于 Codex 模块的 SDK 成员与聚合。国内与国际账号分开保存。",
          })}
          helpSide={helpSide}
          accounts={rows}
          status={
            isStatusError ? "error" : isStatusSuccess ? "ready" : "loading"
          }
          statusErrorText={t("authCenter.codebuddySdkStatusLoadFailed", {
            defaultValue: "无法读取 CodeBuddy SDK 账号，请重试。",
          })}
          onRetryStatus={() => void refetchStatus()}
          emptyText={t("authCenter.codebuddySdkEmpty", {
            defaultValue: "还没有登录 WorkBuddy／CodeBuddy SDK 账号。",
          })}
          onAdd={() => startLogin(region)}
          canReauth
          onReauth={(accountId) => {
            const accountRegion = accounts.find((item) => item.id === accountId)?.region;
            if (accountRegion !== "cn" && accountRegion !== "global") return;
            setRegion(accountRegion);
            startLogin(accountRegion);
          }}
          settingDefault={false}
          onRemove={(accountId, login) =>
            setRemoveTarget({ kind: "one", accountId, login })
          }
          removing={removing}
          login={{
            starting,
            polling: pollingState === "polling",
            pollingState,
            pendingNote: authUrl ? undefined : "正在初始化官方登录组件，获取授权地址…",
            deviceCode: authUrl
              ? { user_code: "", verification_uri: authUrl }
              : null,
            error,
            onCancel: cancelAuth,
            onRetry: () => startLogin(region),
          }}
          loginControl={
            <select
              aria-label={t("codebuddySdk.region", { defaultValue: "SDK 登录地区" })}
              value={region}
              disabled={busy}
              onChange={(event) =>
                setRegion(event.target.value as CodeBuddySdkRegion)
              }
              className="h-7 rounded border border-border bg-surface px-2 text-caption text-fg-1"
            >
              <option value="cn">{t("common.cn", "国内")}</option>
              <option value="global">{t("common.global", "国际")}</option>
            </select>
          }
        >
          {gatewayControl}
          {removeDialog}
        </ManagedAccountsGroup>
      </>
    );
  }

  const copyLink = async () => {
    if (!authUrl) return;
    try {
      await copyText(authUrl);
      toast.success(t("authCenter.pending.linkCopied", { defaultValue: "登录链接已复制。" }));
    } catch (e) {
      console.debug("[CodeBuddySdk] Failed to copy login link:", e);
    }
  };

  return (
    <div className={`space-y-3 rounded-lg border border-border p-3 ${className ?? ""}`}>
      <div className="flex items-center justify-between gap-2">
        <Label>{t("codebuddySdk.authStatus", "WorkBuddy／CodeBuddy 官方 SDK 登录")}</Label>
        <Badge variant={accounts.length > 0 ? "default" : "secondary"}>
          {accounts.length > 0
            ? `${accounts.length} 个授权账号`
            : t("codebuddySdk.notAuthenticated", "未登录")}
        </Badge>
      </div>

      {accounts.length > 0 ? (
        <select
          aria-label={t("codebuddySdk.account", { defaultValue: "选择 SDK 账号" })}
          value={pendingAccount?.id ?? selectedAccount?.id ?? ""}
          disabled={busy || reloadingGateway}
          onChange={(event) => {
            const account = accounts.find((item) => item.id === event.target.value);
            setPendingAccountId(account && !account.sdkReady ? account.id : null);
            onAccountSelect?.(account?.sdkReady ? account.id : null);
            if (account?.sdkReady) void reloadGateway(account.id, false);
          }}
          className="h-9 w-full rounded border border-border bg-surface px-2 text-sm text-fg-1"
        >
          <option value="">{t("codebuddySdk.selectAccount", "请选择已登录的 SDK 账号")}</option>
          {accounts.map((account) => (
            <option key={account.id} value={account.id}>
              {regionLabel(account.region)} · {accountLabel(account)}{account.sdkReady ? "" : "（需 SDK 网页授权）"}
            </option>
          ))}
        </select>
      ) : (
        <p className="m-0 text-xs text-fg-2">
          {t("codebuddySdk.hint", "尚未登录。选择地区后点击下方按钮，在浏览器完成官方授权。")}
        </p>
      )}

      {pendingAccount && !pendingAccount.sdkReady && (
        <p className="m-0 text-xs text-fg-2">{t("codebuddySdk.pendingAccountHint", { defaultValue: "此账号已在 WorkBuddy 授权中心收录，无需在 WorkBuddy 页面点击添加。首次用于 SDK，请完成该地区的官方网页授权。" })}</p>
      )}

      {hasLegacyDomesticAccount && (
        <p className="m-0 text-xs text-fg-2">{t("codebuddySdk.domesticReauthHint", { defaultValue: "检测到旧的国内 SDK 账号登记。请使用国内官方 SDK 重新授权，再加载账号获取模型。" })}</p>
      )}

      <div className="flex flex-wrap items-center gap-2">
        <select
          aria-label={t("codebuddySdk.region", { defaultValue: "SDK 登录地区" })}
          value={region}
          disabled={busy || Boolean(fixedRegion)}
          onChange={(event) => setRegion(event.target.value as CodeBuddySdkRegion)}
          className="h-8 rounded border border-border bg-surface px-2 text-xs text-fg-1"
        >
          <option value="cn">{t("common.cn", "国内")}</option>
          <option value="global">{t("common.global", "国际")}</option>
        </select>
        <Button
          type="button"
          variant="outline"
          size="compact"
          disabled={busy}
          onClick={() => startLogin(pendingAccount?.region === "cn" || pendingAccount?.region === "global" ? pendingAccount.region : region)}
        >
          {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Plus className="h-4 w-4" />}
          {accounts.length > 0
            ? t("codebuddySdk.addOrReauth", "添加账号或重新登录")
            : t("codebuddySdk.login", "使用官方 SDK 登录")}
        </Button>
        {onManageAccounts && (
          <Button type="button" variant="ghost" size="compact" onClick={onManageAccounts}>
            {t("codebuddySdk.manage", "管理账号")}
          </Button>
        )}
      </div>

      {pollingState === "polling" && (
        <div className="space-y-2 rounded border bg-subtle p-3 text-xs text-fg-2">
          <div className="flex items-center gap-2">
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
            {authUrl ? t("codebuddySdk.waiting", "等待官方网页授权完成…") : "正在初始化官方登录组件，获取授权地址…"}
          </div>
          {authUrl && (
            <div className="flex flex-wrap items-center gap-2">
              <a
                href={authUrl}
                rel="noopener noreferrer"
                onClick={(event) => {
                  event.preventDefault();
                  void settingsApi.openExternal(authUrl).catch(() => undefined);
                }}
                className="break-all text-fg-1 underline"
              >
                {authUrl}
              </a>
              <Button type="button" variant="quiet" size="compact" onClick={() => void copyLink()}>
                {t("authCenter.pending.copyLink", "复制登录链接")}
              </Button>
            </div>
          )}
          {error && <p className="m-0 text-danger-text">{error}</p>}
          <Button type="button" variant="ghost" size="compact" onClick={cancelAuth}>
            {t("common.cancel", "取消")}
          </Button>
        </div>
      )}

      {pollingState === "error" && error && (
        <div className="space-y-2 text-xs text-danger-text">
          <p className="m-0">{error}</p>
          <div className="flex gap-2">
            <Button type="button" variant="outline" size="compact" onClick={() => startLogin(region)}>
              {t("codebuddySdk.retry", "重试")}
            </Button>
            <Button type="button" variant="ghost" size="compact" onClick={cancelAuth}>
              {t("common.cancel", "取消")}
            </Button>
          </div>
        </div>
      )}

      {accounts.some((account) => account.id === selectedAccountId && account.source === "sdk") && selectedAccountId && (
        <div className="text-right">
          <Button
            type="button"
            variant="ghost"
            size="compact"
            disabled={removing}
            onClick={() => {
              const account = accounts.find((item) => item.id === selectedAccountId);
              setRemoveTarget({
                kind: "one",
                accountId: selectedAccountId,
                login: account ? accountLabel(account) : selectedAccountId,
              });
            }}
          >
            {t("codebuddySdk.removeSelected", "移除所选账号…")}
          </Button>
        </div>
      )}

      {gatewayControl}
      {removeDialog}
    </div>
  );
};
