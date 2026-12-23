import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { QoderGatewayPanel } from "@/components/settings/QoderGatewayPanel";

const mock = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mock.invoke }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ i18n: { resolvedLanguage: "zh" } }),
}));

describe("Qoder gateway queue status", () => {
  it("shows upstream queue details and removes them on the next refresh", async () => {
    let waiting = true;
    mock.invoke.mockImplementation(async (command: string) => {
      if (command === "get_qoder_gateway_status") {
        return { phase: "running", port: 8090, launcherAvailable: true };
      }
      if (command === "get_qoder_gateway_queue_status") {
        return waiting ? [{ region: "cn", model: "Qwen3.8", local: false, elapsed_ms: 30000, service_available: false }] : [];
      }
      throw Error(command);
    });
    const view = render(<QoderGatewayPanel />);
    expect(await screen.findByText(/Qwen3.8.*上游排队.*30s.*服务暂不可用/)).toBeTruthy();
    waiting = false;
    await waitFor(() => expect(screen.queryByText(/Qwen3.8.*上游排队/)).toBeNull(), { timeout: 3500 });
    view.unmount();
  });
});
