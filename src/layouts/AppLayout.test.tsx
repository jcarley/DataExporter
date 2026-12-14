import { render, screen } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router";
import { describe, expect, it } from "vitest";
import AppLayout from "./AppLayout";
import { navItems } from "../navigation/navItems";

describe("AppLayout", () => {
  it("renders one banner, nav and main in order", () => {
    render(
      <MemoryRouter>
        <Routes>
          <Route element={<AppLayout />}>
            <Route index element={<p>page</p>} />
          </Route>
        </Routes>
      </MemoryRouter>,
    );
    const [banner, nav, main] = [screen.getByRole("banner"), screen.getByRole("navigation"), screen.getByRole("main")];
    expect(banner.compareDocumentPosition(nav) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(nav.compareDocumentPosition(main) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(navItems.map((i) => i.label)).toEqual(["Refresh", "Logs"]);
    expect(screen.getByRole("link", { name: "Refresh" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Logs" })).toHaveAttribute("href", "/logs");
  });
});
