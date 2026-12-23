import {
  fireEvent,
  render,
  screen,
  waitFor,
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
