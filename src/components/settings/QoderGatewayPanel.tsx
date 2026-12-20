import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  SettingsBlock,
  SettingsCard,
  SettingsRow,
} from "@/components/settings/SettingsLayout";

interface QoderGatewayStatus {
  phase: "stopped" | "starting" | "running" | "failed" | "missing";
  message: string;
  pid?: number | null;
  port: number;
  launcherAvailable: boolean;
  lastError?: string | null;
}

const INITIAL_STATUS: QoderGatewayStatus = {
  phase: "stopped",
  message: "未查询",
  pid: null,
  port: 8090,
  launcherAvailable: false,
  lastError: null,
};

export function QoderGatewayPanel() {
  const { i18n } = useTranslation();
  const zh = (i18n.resolvedLanguage || i18n.language || "")
    .toLowerCase()
    .startsWith("zh");
  const text = zh
    ? {
        title: "Qoder SDK Gateway（订阅）",
        label: "本机 sidecar 状态",
        helpTitle: "Qoder SDK Gateway",
        helpBody:
          "在 Codex 供应商表单填写 Qoder 个人访问令牌（Access Tokens）。此处管理本机网关。",
        copyKey: "复制本机密钥",
        copied: "已复制本机网关密钥。Qoder 供应商表单也可通过“获取本机连接”自动填写。",
        copyFailed: "复制本机密钥失败",
        start: "启动",
        stop: "停止",
        restart: "重启",
        actionFailed: "操作失败",
        phase: {
          stopped: "已停止",
          starting: "启动中",
          running: "运行中",
          failed: "失败",
          missing: "未找到 sidecar",
        } as Record<string, string>,
      }
    : {
        title: "Qoder SDK Gateway (Subscription)",
        label: "Local sidecar status",
        helpTitle: "Qoder SDK Gateway",
        helpBody:
          "Enter your Qoder personal access token in the Codex provider form.",
        copyKey: "Copy local key",
        copied: "Local gateway key copied. The Qoder provider form can also fill this automatically.",
        copyFailed: "Copy local key failed",
        start: "Start",
        stop: "Stop",
        restart: "Restart",
        actionFailed: "Action failed",
        phase: {
          stopped: "Stopped",
          starting: "Starting",
          running: "Running",
          failed: "Failed",
          missing: "Sidecar missing",
        } as Record<string, string>,
      };
  const [status, setStatus] = useState<QoderGatewayStatus>(INITIAL_STATUS);
  const [queues, setQueues] = useState<{region: string; model: string; local: boolean; elapsed_ms: number | null; service_available: boolean | null}[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const refresh = useCallback(async () => {
    try {
      const next = await invoke<QoderGatewayStatus>(
        "get_qoder_gateway_status",
      );
      setStatus(next);
      const waiting = await invoke<typeof queues>("get_qoder_gateway_queue_status");
      setQueues(waiting);
    } catch (cause) {
      setQueues([]);
      setError(String(cause));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), 2000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const copyGatewayKey = useCallback(async () => {
    setNotice(null);
    setError(null);
    try {
      await invoke<boolean>("copy_qoder_gateway_key_to_clipboard");
      setNotice(text.copied);
    } catch (cause) {
      setError(`${text.copyFailed}: ${String(cause)}`);
    }
  }, [text.copyFailed, text.copied]);

  const run = useCallback(
    async (command: string) => {
      setBusy(true);
      setError(null);
      try {
        const next = await invoke<QoderGatewayStatus>(command);
        setStatus(next);
      } catch (cause) {
        setError(`${text.actionFailed}: ${String(cause)}`);
        await refresh();
      } finally {
        setBusy(false);
      }
    },
    [refresh, text.actionFailed],
  );

  const running = status.phase === "running" || status.phase === "starting";
  const detail = [
    text.phase[status.phase] || status.message,
    `127.0.0.1:${status.port}`,
    status.pid ? `PID ${status.pid}` : null,
    status.lastError ? String(status.lastError) : null,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <SettingsBlock
      title={text.title}
      help={{ title: text.helpTitle, body: text.helpBody }}
    >
      <SettingsCard>
        <SettingsRow
          label={text.label}
          description={
            <span>
              {detail}
              {queues.map((queue, index) => (
                <span key={index} className="block text-muted-foreground" role="status">
                  {queue.region === "cn" ? (zh ? "国内" : "China") : (zh ? "国际" : "Global")} · {queue.model} ·
                  {queue.local ? (zh ? " 本机排队" : " Local queue") : (zh ? " Qoder 上游排队" : " Qoder upstream queue")}
                  {queue.elapsed_ms !== null ? ` · ${Math.floor(queue.elapsed_ms / 1000)}s` : ""}
                  {queue.service_available === false ? (zh ? " · 服务暂不可用" : " · Service unavailable") : ""}
                </span>
              ))}
              {!status.launcherAvailable && status.phase !== "starting" ? (
                <span className="block">{status.message}</span>
              ) : null}
              {error ? (
                <span className="block text-danger" role="alert">
                  {error}
                </span>
              ) : null}
              {notice ? (
                <span className="block text-muted-foreground" role="status">
                  {notice}
                </span>
              ) : null}
            </span>
          }
          control={
            <>
              <Button
                variant="neutral"
                size="compact"
                disabled={busy || !status.launcherAvailable}
                onClick={() => void copyGatewayKey()}
              >
                {text.copyKey}
              </Button>
              <Button
                variant="neutral"
                size="compact"
                disabled={busy || running || !status.launcherAvailable}
                onClick={() => void run("start_qoder_gateway")}
              >
                {text.start}
              </Button>
              <Button
                variant="quiet"
                size="compact"
                disabled={busy || !running}
                onClick={() => void run("stop_qoder_gateway")}
              >
                {text.stop}
              </Button>
              <Button
                variant="quiet"
                size="compact"
                disabled={busy || !status.launcherAvailable}
                onClick={() => void run("restart_qoder_gateway")}
              >
                {text.restart}
              </Button>
            </>
          }
        />
      </SettingsCard>
    </SettingsBlock>
  );
}
