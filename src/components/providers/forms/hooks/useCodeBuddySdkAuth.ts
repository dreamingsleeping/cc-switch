import { useCallback, useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "@/lib/toast";
import {
  codeBuddySdkApi,
  settingsApi,
  type CodeBuddySdkAccount,
  type CodeBuddySdkRegion,
} from "@/lib/api";

type PollingState = "idle" | "polling" | "success" | "error";

const ACCOUNTS_KEY = ["codebuddy-sdk-accounts"] as const;

export function useCodeBuddySdkAuth() {
  const queryClient = useQueryClient();
  const {
    data: accounts = [],
    isSuccess: isStatusSuccess,
    isError: isStatusError,
    refetch: refetchStatus,
  } = useQuery<CodeBuddySdkAccount[]>({
    queryKey: ACCOUNTS_KEY,
    queryFn: () => codeBuddySdkApi.listAccounts(),
    staleTime: 0,
    refetchInterval: 5000,
  });
  const [pollingState, setPollingState] = useState<PollingState>("idle");
  const [authUrl, setAuthUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [completedAccountId, setCompletedAccountId] = useState<string | null>(
    null,
  );
  const [removing, setRemoving] = useState(false);
  const [reloadingGateway, setReloadingGateway] = useState(false);
  const loadingGatewayRef = useRef(false);
  const flowIdRef = useRef<string | null>(null);
  const timerRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const generationRef = useRef(0);
  const authUrlRef = useRef<string | null>(null);

  const stopTimer = useCallback(() => {
    if (timerRef.current) {
      clearInterval(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  useEffect(() => {
    return () => {
      generationRef.current += 1;
      stopTimer();
      const flow = flowIdRef.current;
      if (flow) void codeBuddySdkApi.cancelLogin(flow).catch(() => undefined);
    };
  }, [stopTimer]);

  const cancelAuth = useCallback(() => {
    generationRef.current += 1;
    stopTimer();
    const flowId = flowIdRef.current;
    flowIdRef.current = null;
    if (flowId) {
      void codeBuddySdkApi.cancelLogin(flowId).catch(() => undefined);
    }
    setStarting(false);
    setPollingState("idle");
    setAuthUrl(null);
    authUrlRef.current = null;
    setError(null);
  }, [stopTimer]);

  const reloadGateway = useCallback(async (accountId?: string, restart = true) => {
    if (loadingGatewayRef.current) return;
    loadingGatewayRef.current = true;
    setReloadingGateway(true);
    try {
      if (accountId && !restart) {
        try {
          await codeBuddySdkApi.listModels(accountId);
        } catch (error) {
          if (!String(error).includes("QODER_SDK_GATEWAY_ACCOUNT_UNAVAILABLE")) throw error;
          await codeBuddySdkApi.restartGateway();
          await codeBuddySdkApi.listModels(accountId);
        }
      } else {
        await codeBuddySdkApi.restartGateway();
        if (accountId) await codeBuddySdkApi.listModels(accountId);
      }
      toast.success(accountId ? "所选账号网关已就绪，可以获取模型目录。" : "网关已就绪，可以获取模型目录。");
    } catch (error) {
      toast.error(`网关加载失败：${error instanceof Error ? error.message : String(error)}`);
    } finally {
      loadingGatewayRef.current = false;
      setReloadingGateway(false);
    }
  }, []);

  const startLogin = useCallback(
    (region: CodeBuddySdkRegion) => {
      if (starting || pollingState === "polling") return;
      const generation = ++generationRef.current;
      let cancelled = false;
      setStarting(true);
      setError(null);
      setAuthUrl(null);
      authUrlRef.current = null;
      setCompletedAccountId(null);

      const fail = (message: string) => {
        if (cancelled || generation !== generationRef.current) return;
        cancelled = true;
        stopTimer();
        flowIdRef.current = null;
        setStarting(false);
        setPollingState("error");
        setError(message);
      };

      const finish = async (accountId: string) => {
        if (cancelled || generation !== generationRef.current) return;
        cancelled = true;
        stopTimer();
        flowIdRef.current = null;
        setStarting(false);
        setPollingState("success");
        setAuthUrl(null);
        authUrlRef.current = null;
        await queryClient.invalidateQueries({ queryKey: ACCOUNTS_KEY });
        if (generation !== generationRef.current) return;
        setCompletedAccountId(accountId);
        setPollingState("idle");
      };

      void (async () => {
        let flowId: string;
        try {
          flowId = await codeBuddySdkApi.startLogin(region);
        } catch (e) {
          fail(e instanceof Error ? e.message : String(e));
          return;
        }
        if (cancelled || generation !== generationRef.current) {
          void codeBuddySdkApi.cancelLogin(flowId).catch(() => undefined);
          return;
        }
        flowIdRef.current = flowId;
        setStarting(false);
        setPollingState("polling");
        const pollOnce = async () => {
          if (cancelled || generation !== generationRef.current) return;
          try {
            const progress = await codeBuddySdkApi.pollLogin(flowId);
            if (cancelled || generation !== generationRef.current) return;
            if (progress.authUrl && progress.authUrl !== authUrlRef.current) {
              authUrlRef.current = progress.authUrl;
              setAuthUrl(progress.authUrl);
              void settingsApi
                .openExternal(progress.authUrl)
                .catch(() => {
                  if (generation === generationRef.current && !cancelled)
                    setError("浏览器未能自动打开，请复制下方官方登录链接，在浏览器中打开。");
                });
            }
            if (progress.error) {
              fail(progress.error);
              return;
            }
            if (progress.complete && progress.accountId) {
              await finish(progress.accountId);
            }
          } catch (e) {
            fail(e instanceof Error ? e.message : String(e));
          }
        };
        timerRef.current = setInterval(() => {
          void pollOnce();
        }, 1500);
        void pollOnce();
      })();
    },
    [starting, pollingState, stopTimer, queryClient],
  );

  const removeAccount = useCallback(
    async (accountId: string) => {
      setRemoving(true);
      try {
        const next = await codeBuddySdkApi.removeAccount(accountId);
        queryClient.setQueryData(ACCOUNTS_KEY, next);
        await queryClient.invalidateQueries({ queryKey: ACCOUNTS_KEY });
        return true;
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
        return false;
      } finally {
        setRemoving(false);
      }
    },
    [queryClient],
  );

  return {
    accounts,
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
  };
}
