import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
  cleanup,
} from "@testing-library/react";
import { beforeEach, afterEach, expect, it, vi } from "vitest";
import type { ComponentProps, PropsWithChildren } from "react";
import { useForm } from "react-hook-form";
import { Form } from "@/components/ui/form";
import { CodexFormFields } from "@/components/providers/forms/CodexFormFields";

const calls = vi.hoisted(() => ({
  invoke: vi.fn(),
  error: vi.fn(),
  success: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: calls.invoke }));
vi.mock("@/lib/toast", () => ({
  toast: { error: calls.error, success: calls.success },
}));
vi.mock("@/hooks/useModelMetadataFill", () => ({
  useModelMetadataFill: () => () => {},
}));
vi.mock("@/components/providers/forms/CodeBuddySdkAuthSection", () => ({
  CodeBuddySdkAuthSection: () => null,
}));
afterEach(cleanup);
beforeEach(() => {
  calls.invoke.mockReset();
  calls.error.mockReset();
  calls.success.mockReset();
});

function Shell({ children }: PropsWithChildren) {
  const form = useForm();
  return <Form {...form}>{children}</Form>;
}
function propsFor(account: string): ComponentProps<typeof CodexFormFields> {
  return {
    codexApiKey: "synthetic-gateway-key",
    onApiKeyChange: vi.fn(),
    category: "third_party",
    shouldShowApiKeyLink: false,
    websiteUrl: "",
    codexBaseUrl: `http://127.0.0.1:8090/accounts/${account}/v1`,
    onBaseUrlChange: vi.fn(),
    isFullUrl: false,
    onFullUrlChange: vi.fn(),
    isEndpointModalOpen: false,
    onEndpointModalToggle: vi.fn(),
    autoSelect: false,
    onAutoSelectChange: vi.fn(),
    codexModel: "",
    onModelChange: vi.fn(),
    apiFormat: "openai_responses",
    onApiFormatChange: vi.fn(),
    anthropicAuthField: "ANTHROPIC_AUTH_TOKEN",
    onAnthropicAuthFieldChange: vi.fn(),
    impersonateClaudeCode: false,
    onImpersonateClaudeCodeChange: vi.fn(),
    maxOutputTokens: "",
    onMaxOutputTokensChange: vi.fn(),
    promptCacheRouting: "auto",
    onPromptCacheRoutingChange: vi.fn(),
    speedTestEndpoints: [],
    customUserAgent: "",
    onCustomUserAgentChange: vi.fn(),
    localProxyHeadersOverride: "",
    onLocalProxyHeadersOverrideChange: vi.fn(),
    localProxyBodyOverride: "",
    onLocalProxyBodyOverrideChange: vi.fn(),
    shouldShowSpeedTest: true,
  };
}

for (const region of ["cn", "global"])
  it(`passes current ${region} binding and retains its address`, async () => {
    const account = region + "-" + "1".repeat(32),
      props = propsFor(account);
    calls.invoke.mockImplementation(async (command: string) =>
      command === "add_qoder_gateway_account" ? account : { phase: "running" },
    );
    render(
      <Shell>
        <CodexFormFields {...props} />
      </Shell>,
    );
    fireEvent.change(screen.getByLabelText("Qoder 个人访问令牌（PAT）"), {
      target: { value: "synthetic-new-pat" },
    });
    fireEvent.click(screen.getByRole("button", { name: "保存令牌并绑定" }));
    await waitFor(() =>
      expect(calls.invoke).toHaveBeenCalledWith("add_qoder_gateway_account", {
        region,
        pat: "synthetic-new-pat",
        preferredAccount: account,
      }),
    );
    await waitFor(() =>
      expect(props.onBaseUrlChange).toHaveBeenCalledWith(props.codexBaseUrl),
    );
    expect(calls.invoke).toHaveBeenCalledWith("restart_qoder_gateway");
  });

it("binds a genuinely different returned account only after save succeeds", async () => {
  const original = "cn-" + "1".repeat(32),
    other = "cn-" + "2".repeat(32),
    props = propsFor(original);
  calls.invoke.mockImplementation(async (command: string) =>
    command === "add_qoder_gateway_account" ? other : { phase: "running" },
  );
  render(
    <Shell>
      <CodexFormFields {...props} />
    </Shell>,
  );
  fireEvent.change(screen.getByLabelText("Qoder 个人访问令牌（PAT）"), {
    target: { value: "synthetic-other-pat" },
  });
  fireEvent.click(screen.getByRole("button", { name: "保存令牌并绑定" }));
  await waitFor(() =>
    expect(props.onBaseUrlChange).toHaveBeenCalledWith(
      `http://127.0.0.1:8090/accounts/${other}/v1`,
    ),
  );
});

it("shows the backend partial-save reason without changing the old binding or restarting", async () => {
  const props = propsFor("cn-" + "1".repeat(32));
  calls.invoke.mockRejectedValue(
    "Qoder PAT 保存未全部完成，请重试；原登记与绑定保留",
  );
  render(
    <Shell>
      <CodexFormFields {...props} />
    </Shell>,
  );
  fireEvent.change(screen.getByLabelText("Qoder 个人访问令牌（PAT）"), {
    target: { value: "synthetic-new-pat" },
  });
  fireEvent.click(screen.getByRole("button", { name: "保存令牌并绑定" }));
  await waitFor(() =>
    expect(calls.error).toHaveBeenCalledWith(
      "Qoder PAT 保存未全部完成，请重试；原登记与绑定保留",
    ),
  );
  expect(props.onBaseUrlChange).not.toHaveBeenCalled();
  expect(calls.invoke).not.toHaveBeenCalledWith("restart_qoder_gateway");
});

it.each(["qoder", "workbuddy"] as const)("shows %s rates beside configured model names without starting the gateway", async (family) => {
  const region = family === "qoder" ? "cn" : "global";
  const account = `${family === "workbuddy" ? "cb-" : ""}${region}-${"a".repeat(32)}`;
  const { codexBaseUrl } = propsFor(account);
  const modelPrefix = family === "qoder" ? "qoder-cn" : "codebuddy-global";
  const models = [
    { model: `${modelPrefix}-paid`, displayName: "Custom model name" },
    { model: `${modelPrefix}-free`, displayName: "Zero model" },
    { model: `${modelPrefix}-unknown`, displayName: "Unknown model" },
  ];
  const onCatalogModelsChange = vi.fn();
  calls.invoke.mockImplementation(async (command: string) => {
    if (command !== "fetch_models_for_config") throw new Error(command);
    return [
      { id: models[0].model, displayName: "Remote name", qoderCatalogMetadata: { multiplier: 1.25 } },
      { id: models[1].model, qoderCatalogMetadata: { multiplier: 0 } },
      { id: models[2].model },
    ];
  });
  render(
    <Shell>
      <CodexFormFields
        {...propsFor(account)} variant="stack" catalogModels={models}
        onCatalogModelsChange={onCatalogModelsChange}
        isCodeBuddySdkPreset={family === "workbuddy"}
        selectedCodeBuddySdkAccountId={family === "workbuddy" ? account : null}
      />
    </Shell>,
  );
  await screen.findByText("1.25×");
  expect(within(screen.getByDisplayValue("Custom model name").parentElement!).getByText("1.25×")).toBeInTheDocument();
  expect(within(screen.getByDisplayValue("Zero model").parentElement!).getByText("0.00×")).toBeInTheDocument();
  expect(within(screen.getByDisplayValue("Unknown model").parentElement!).queryByText(/×/)).not.toBeInTheDocument();
  expect(calls.invoke).toHaveBeenCalledTimes(1);
  expect(calls.invoke).toHaveBeenCalledWith("fetch_models_for_config", expect.objectContaining({
    baseUrl: codexBaseUrl, modelsUrl: `${codexBaseUrl}/models`, startManagedGateway: false,
  }));
  await waitFor(() => expect(onCatalogModelsChange).toHaveBeenLastCalledWith([
    expect.objectContaining({ ...models[0], subscriptionMultiplier: 1.25 }),
    expect.objectContaining({ ...models[1], subscriptionMultiplier: 0 }),
    expect.objectContaining(models[2]),
  ]));
});

it("does not show a previous WorkBuddy account's rate after changing accounts", async () => {
  const first = `cb-global-${"a".repeat(32)}`;
  const second = `cb-global-${"b".repeat(32)}`;
  const catalogModels = [{ model: "codebuddy-global-same-id", displayName: "Shared model" }];
  calls.invoke.mockImplementation(async (_command: string, args: { baseUrl: string }) => [
    { id: catalogModels[0].model, qoderCatalogMetadata: { multiplier: args.baseUrl.includes(first) ? 1.25 : 0.75 } },
  ]);
  const form = (account: string) => (
    <Shell>
      <CodexFormFields {...propsFor(account)} variant="stack" catalogModels={catalogModels}
        onCatalogModelsChange={vi.fn()} isCodeBuddySdkPreset selectedCodeBuddySdkAccountId={account} />
    </Shell>
  );
  const { rerender } = render(form(first));
  await screen.findByText("1.25×");
  rerender(form(second));
  expect(screen.queryByText("1.25×")).not.toBeInTheDocument();
  await screen.findByText("0.75×");
});
