import { render, screen, cleanup } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { RequestLogTable } from "@/components/usage/RequestLogTable";
import type { RequestLog } from "@/types/usage";

const fixture = vi.hoisted(() => ({ logs: [] as RequestLog[] }));
vi.mock("@/lib/query/usage", () => ({
  useRequestLogs: () => ({
    data: { data: fixture.logs, total: 1 },
    isLoading: false,
  }),
}));
vi.mock("@/hooks/useMoneyFormat", () => ({
  useMoneyFormat: () => ({
    money: (v: string) => `$${v}`,
    usdHint: (v: string) => `$${v}`,
  }),
}));
vi.mock("@/components/ui/hover-tip", () => ({
  HoverTip: ({ children }: any) => children,
}));
vi.mock("@/components/ui/help-tip", () => ({ HelpTip: () => null }));
afterEach(cleanup);
const base = {
  requestId: "qoder-one",
  providerId: "qoder",
  appType: "codex",
  model: "qoder-cn-example",
  costMultiplier: "1",
  inputTokens: 1000,
  freshInputTokens: 200,
  outputTokens: 20,
  cacheReadTokens: 800,
  cacheCreationTokens: 0,
  inputCostUsd: "0",
  outputCostUsd: "0",
  cacheReadCostUsd: "0",
  cacheCreationCostUsd: "0",
  totalCostUsd: "0",
  isStreaming: true,
  latencyMs: 1000,
  statusCode: 200,
  createdAt: 1797820000,
} satisfies RequestLog;

it("shows official Credits beside the three real token counters", () => {
  fixture.logs = [
    {
      ...base,
      qoderUsage: {
        source: "qoder_sdk",
        token_status: "PRESENT",
        credits: 2.5,
        input_tokens: 1000,
        output_tokens: 20,
        cache_read_input_tokens: 800,
        cache_creation_input_tokens: 0,
      },
    },
  ];
  render(<RequestLogTable range={{ preset: "all" }} refreshIntervalMs={0} />);
  expect(screen.getByText("2.5 Credits")).toBeTruthy();
  expect(screen.getByText("200")).toBeTruthy();
  expect(screen.getByText("800")).toBeTruthy();
  expect(screen.queryByText("$0")).toBeNull();
});

it("does not display compatibility zeroes as measured or free usage", () => {
  fixture.logs = [
    {
      ...base,
      inputTokens: 0,
      freshInputTokens: 0,
      outputTokens: 0,
      cacheReadTokens: 0,
      qoderUsage: { source: "qoder_sdk", token_status: "ZERO_UNVERIFIED" },
    },
  ];
  render(<RequestLogTable range={{ preset: "all" }} refreshIntervalMs={0} />);
  expect(screen.getByText("Credits 未提供")).toBeTruthy();
  expect(screen.getAllByText("未提供").length).toBeGreaterThanOrEqual(3);
  expect(screen.queryByText("$0")).toBeNull();
});
