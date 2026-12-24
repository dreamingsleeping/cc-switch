import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import { http, HttpResponse } from "msw";
import { server } from "../msw/server";
import { SdkRuntimePanel } from "@/components/apps/SdkRuntimePanel";

const components = [
  "qoder-cn",
  "qoder-global",
  "codebuddy-cn",
  "codebuddy-global",
].map((id) => ({
  id,
  version: id.startsWith("qoder-") ? "1.0.63" : "0.3.310",
  cliVersion: "fixture-cli",
}));
const initial = {
  components,
  loadedComponents: components,
  latestComponents: null,
  installedVersion: "old",
  availableVersion: null,
  updateAvailable: false,
  pendingLoad: false,
};

it("一次更新共用的双区 CodeBuddy SDK，保留在用版本和独立 Qoder 条目", async () => {
  const install = vi.fn();
  const latest = components.map((item) => ({
    ...item,
    version: item.id.startsWith("codebuddy-") ? "0.3.318" : item.version,
  }));
  server.use(
    http.post("http://tauri.local/get_sdk_runtime_status", () =>
      HttpResponse.json(initial),
    ),
    http.post("http://tauri.local/check_sdk_runtime_updates", () =>
      HttpResponse.json({
        ...initial,
        latestComponents: latest,
        availableVersion: null,
        updateAvailable: false,
      }),
    ),
    http.post(
      "http://tauri.local/install_sdk_runtime_update",
      async ({ request }) => {
        install(await request.json());
        return HttpResponse.json({
          ...initial,
          components: latest,
          latestComponents: latest,
          installedVersion: "new",
          availableVersion: null,
          pendingLoad: true,
        });
      },
    ),
  );
  const { container } = render(
    <QueryClientProvider
      client={
        new QueryClient({ defaultOptions: { queries: { retry: false } } })
      }
    >
      <SdkRuntimePanel />
    </QueryClientProvider>,
  );
  await screen.findByText("Qoder 国内 SDK");
  await waitFor(() =>
    expect(container.querySelectorAll("[data-sdk-row]")).toHaveLength(3),
  );
  expect(
    screen
      .getAllByRole("button", { name: "更新 SDK" })
      .every((b) => b.hasAttribute("disabled")),
  ).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "检查 SDK 更新" }));
  await screen.findByText("可更新至 0.3.318");
  const row = container.querySelector('[data-sdk-row="codebuddy-cn"]')!;
  fireEvent.click(
    within(row as HTMLElement).getByRole("button", { name: "更新 SDK" }),
  );
  await waitFor(() =>
    expect(install).toHaveBeenCalledWith({
      componentId: "codebuddy-cn",
      expectedVersion: "0.3.318",
    }),
  );
  await waitFor(() =>
    expect(within(row as HTMLElement).getByText("0.3.318")).toBeInTheDocument(),
  );
  expect(
    within(row as HTMLElement).getByText(/当前运行 SDK 0.3.310/),
  ).toBeInTheDocument();
  expect(
    within(row as HTMLElement).getByText("已更新，待加载"),
  ).toBeInTheDocument();
  expect(container.querySelector('[data-sdk-row="codebuddy-global"]')).toBeNull();
  expect(within(row as HTMLElement).getByRole("button", { name: "更新 SDK" })).toBeDisabled();
  expect(within(container.querySelector('[data-sdk-row="qoder-cn"]') as HTMLElement).getByRole("button", {name:"更新 SDK"})).toBeDisabled();
});
