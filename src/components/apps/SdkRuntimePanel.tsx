import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowUpCircle, Loader2, RefreshCw } from "lucide-react";
import { sdkRuntimeApi } from "@/lib/api/sdkRuntime";
import { Button } from "@/components/ui/button";
import { AppGlyph } from "@/components/shell/AppGlyph";
import { toast } from "@/lib/toast";
import { extractErrorMessage } from "@/utils/errorUtils";

const key = ["sdk-runtime-status"] as const;
const entries = [
  { id: "qoder-cn", name: "Qoder 国内 SDK", app: "qoder" },
  { id: "qoder-global", name: "Qoder 国际 SDK", app: "qoder" },
  { id: "codebuddy-cn", name: "CodeBuddy 国内 SDK", app: "codebuddy" },
  { id: "codebuddy-global", name: "CodeBuddy 国际 SDK", app: "codebuddy" },
] as const;

export function SdkRuntimePanel() {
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
      sdkRuntimeApi.install(id, status.data!.availableVersion!),
    onSuccess: (value) => {
      client.setQueryData(key, value);
      toast.success(
        "SDK 组件包已更新，下次网关正常启动时加载。当前请求继续使用原版本。",
      );
    },
    onError: (error) => toast.error(extractErrorMessage(error)),
  });
  const busy = check.isPending || install.isPending;
  return (
    <section aria-label="SDK 组件" className="mt-5">
      <div className="mb-2 flex items-center justify-between gap-3">
        <h2 className="text-caption font-medium text-fg-2">SDK 组件 · 4</h2>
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
          检查 SDK 更新
        </Button>
      </div>
      <p className="mb-3 text-caption text-fg-2">
        供模型网关使用，与上面的独立 CLI 分开管理。SDK
        和配套接线一起更新，无需重新安装 CC Switch。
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
                    配套 CLI {current.cliVersion}
                    {status.data?.pendingLoad && loaded
                      ? ` · 当前运行 SDK ${loaded.version}`
                      : ""}
                  </div>
                )}
                {id.startsWith("codebuddy-") && (
                  <div className="text-caption text-fg-3">
                    WorkBuddy / CodeBuddy 共用官方 SDK，地区账号独立
                  </div>
                )}
              </div>
              <div className="text-end">
                <div className="font-mono text-body tabular-nums">
                  {current?.version ??
                    (status.isPending ? "读取中…" : "未就绪")}
                </div>
                {latest && status.data?.updateAvailable && (
                  <div className="text-caption text-fg-2">
                    {latest.version === current?.version
                      ? "配套接线可更新"
                      : `可更新至 ${latest.version}`}
                  </div>
                )}
                {status.data?.pendingLoad && (
                  <div className="text-caption text-fg-2">已更新，待加载</div>
                )}
              </div>
              <Button
                variant="neutral"
                size="compact"
                disabled={busy || !status.data?.updateAvailable}
                onClick={() => install.mutate(id)}
              >
                {install.isPending && install.variables === id ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <ArrowUpCircle className="size-3.5" />
                )}
                更新组件包
              </Button>
            </div>
          );
        })}
      </div>
      <p className="mt-2 text-caption text-fg-3">
        四项使用已验证的兼容组件包；更新时相关 SDK
        一起更新，账号与聊天保留，不自动重启网关。
      </p>
    </section>
  );
}
