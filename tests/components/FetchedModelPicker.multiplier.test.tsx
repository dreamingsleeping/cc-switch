import { fireEvent, render, screen, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import { FetchedModelPicker } from "@/components/providers/forms/FetchedModelPicker";

it("选择器显示各模型倍率，零倍率保留，缺失不补零，同名模型按ID选择", () => {
  const onApply = vi.fn();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <FetchedModelPicker
        models={[
          {
            id: "flash",
            displayName: "Flash",
            ownedBy: "codebuddy-global",
            qoderCatalogMetadata: { multiplier: 0 },
          },
          {
            id: "flash-sg",
            displayName: "Flash",
            ownedBy: "codebuddy-global",
            qoderCatalogMetadata: { multiplier: 0.03 },
          },
          { id: "auto", displayName: "Auto", ownedBy: "codebuddy-global" },
          {
            id: "qoder-hy4",
            displayName: "Hy4",
            ownedBy: "qoder-cn",
            qoderCatalogMetadata: { multiplier: 0.29 },
          },
        ]}
        configuredModelIds={[]}
        onApply={onApply}
        onFetch={vi.fn()}
        isFetching={false}
      />
    </QueryClientProvider>,
  );
  fireEvent.click(
    screen.getByRole("button", { name: "providerForm.modelPicker.title" }),
  );
  const rows = screen.getAllByRole("listitem");
  expect(within(rows[0]).getByText("0.00×")).toBeInTheDocument();
  expect(within(rows[1]).getByText("0.03×")).toBeInTheDocument();
  expect(rows[2].textContent).not.toContain("×");
  expect(screen.getByTitle("flash-sg").nextElementSibling).toHaveTextContent(
    "0.03×",
  );
  expect(screen.getByTitle("qoder-hy4").nextElementSibling).toHaveTextContent(
    "0.29×",
  );
  fireEvent.click(within(rows[1]).getByRole("checkbox"));
  fireEvent.click(
    screen.getByRole("button", { name: "providerForm.modelPicker.apply" }),
  );
  expect(onApply).toHaveBeenCalledWith({ add: ["flash-sg"], remove: [] });
});
