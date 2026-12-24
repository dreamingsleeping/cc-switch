import { useTranslation } from "react-i18next";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowUpCircle, Loader2, RefreshCw } from "lucide-react";
import { sdkRuntimeApi } from "@/lib/api/sdkRuntime";
import { Button } from "@/components/ui/button";
import { AppGlyph } from "@/components/shell/AppGlyph";
import { toast } from "@/lib/toast";
import { extractErrorMessage } from "@/utils/errorUtils";
import { isUpdateAvailable } from "@/lib/version";

const key = ["sdk-runtime-status"] as const;
const entries = [
  { id: "qoder-cn", name: "Qoder 国内 SDK", app: "qoder" },
  { id: "qoder-global", name: "Qoder 国际 SDK", app: "qoder" },
  { id: "codebuddy-cn", name: "CodeBuddy SDK", app: "codebuddy" },
] as const;

export function SdkRuntimePanel() {
  const { t } = useTranslation();
  const client = useQueryClient();
  const status = useQuery({
    queryKey: key,
    queryFn: sdkRuntimeApi.status,
    retry: false,
    refetchOnWindowFocus: false,
  });
  const check = useMutation({
    mutationFn: sdkRuntimeApi.check,
    onSuccess: (value) => client.setQueryData(key, value),
    onError: (error) => toast.error(extractErrorMessage(error)),
  });
  const install = useMutation({
    mutationFn: (id: string) =>
      sdkRuntimeApi.install(id, status.data!.latestComponents!.find((item) => item.id === id)!.version),
    onSuccess: (value) => {
      client.setQueryData(key, value);
      toast.success(
        "官方 SDK 已更新，下次网关正常启动时加载。当前请求继续使用原版本。",
      );
    },
    onError: (error) => toast.error(extractErrorMessage(error)),
  });
  const busy = check.isPending || install.isPending;
  return (
    <section aria-label={t("sdkRuntime.title", { defaultValue: "SDK 组件" })} className="mt-5">
      <div className="mb-2 flex items-center justify-between gap-3">
        <h2 className="text-caption font-medium text-fg-2">{t("sdkRuntime.title", { defaultValue: "SDK 组件" })} · {entries.length}</h2>
        <Button
          variant="neutral"
          size="compact"
          disabled={busy}
          onClick={() => check.mutate()}
        >
          {check.isPending ? (
            <Loader2 className="size-3.5 animate-spin" />
          ) : (
            <RefreshCw className="size-3.5" />
          )}
          {t("sdkRuntime.check", { defaultValue: "检查 SDK 更新" })}
        </Button>
      </div>
      <p className="mb-3 text-caption text-fg-2">
        {t("sdkRuntime.help", { defaultValue: "供模型网关使用，与上面的独立 CLI 分开管理。有官方 SDK 新版即可更新，无需重装 CC Switch。" })}
      </p>
      {status.isError && (
        <p role="alert" className="mb-2 text-caption text-red-500">
          {extractErrorMessage(status.error)}
        </p>
      )}
      <div className="divide-y divide-border overflow-hidden rounded-panel border border-border bg-surface">
        {entries.map(({ id, name, app }) => {
          const current = status.data?.components.find(
            (item) => item.id === id,
          );
          const loaded = status.data?.loadedComponents?.find(
            (item) => item.id === id,
          );
          const latest = status.data?.latestComponents?.find(
            (item) => item.id === id,
          );
          const canUpdate = Boolean(current && latest && isUpdateAvailable(current.version, latest.version));
          const loadedGlobal = app === "codebuddy" ? status.data?.loadedComponents?.find((item) => item.id === "codebuddy-global") : undefined;
          const splitLoadedVersions = loadedGlobal && loaded && loadedGlobal.version !== loaded.version;
          const pending = Boolean(status.data?.pendingLoad && current &&
            ((loaded && loaded.version !== current.version) || (loadedGlobal && loadedGlobal.version !== current.version)));
          return (
            <div
              key={id}
              data-sdk-row={id}
              className="flex items-center gap-4 px-4 py-3"
            >
              <AppGlyph app={app} size={20} />
              <div className="min-w-0 flex-1">
                <div className="text-strong text-fg-1">{name}</div>
                {current && (
                  <div className="mt-0.5 text-caption text-fg-2">
                    {t("sdkRuntime.cli", { defaultValue: "配套 CLI" })} {current.cliVersion}
                    {splitLoadedVersions
                      ? ` · 当前运行 SDK（国内 ${loaded.version} / 国际 ${loadedGlobal.version}）`
                      : pending && loaded
                      ? ` · 当前运行 SDK ${loaded.version}`
                      : ""}
                  </div>
                )}
                {id.startsWith("codebuddy-") && (
                  <div className="text-caption text-fg-3">
                    {t("sdkRuntime.shared", { defaultValue: "WorkBuddy / CodeBuddy 共用官方 SDK，地区账号独立" })}
                  </div>
                )}
              </div>
              <div className="text-end">
                <div className="font-mono text-body tabular-nums">
                  {current?.version ??
                    (status.isPending ? "读取中…" : "未就绪")}
                </div>
                {latest && canUpdate && (
                  <div className="text-caption text-fg-2">
                    {t("sdkRuntime.available", { defaultValue: "可更新至" })} {latest.version}
                  </div>
                )}
                {pending && (
                  <div className="text-caption text-fg-2">{t("sdkRuntime.pending", { defaultValue: "已更新，待加载" })}</div>
                )}
              </div>
              <Button
                variant="neutral"
                size="compact"
                disabled={busy || !canUpdate}
                onClick={() => install.mutate(id)}
              >
                {install.isPending && install.variables === id ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <ArrowUpCircle className="size-3.5" />
                )}
                {t("sdkRuntime.update", { defaultValue: "更新 SDK" })}
              </Button>
            </div>
          );
        })}
      </div>
      <p className="mt-2 text-caption text-fg-3">
        {t("sdkRuntime.updateScope", { defaultValue: "Qoder 国内与国际分别更新。CodeBuddy 更新一次，两区在下次启动网关时使用同一份 SDK。" })}
      </p>
    </section>
  );
}
