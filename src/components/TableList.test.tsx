import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { useExporterStore } from "../stores/exporterStore";
import TableList from "./TableList";

beforeEach(() =>
  useExporterStore.setState({
    tables: [
      { schema: "dbo", name: "Orders", rowCount: 12345 },
      { schema: "dbo", name: "Users", rowCount: 3 },
      { schema: "audit", name: "Log", rowCount: 0 },
    ],
    unticked: new Set(),
  }),
);

describe("TableList", () => {
  it("search filters rows", async () => {
    render(<TableList />);
    await userEvent.type(screen.getByRole("searchbox", { name: "Search tables" }), "ORD");
    expect(screen.getByRole("checkbox", { name: "dbo.Orders" })).toBeVisible();
    expect(screen.queryByRole("checkbox", { name: "dbo.Users" })).toBeNull();
    expect(screen.getByText("12,345")).toBeVisible();
  });

  it("unticking updates count", async () => {
    render(<TableList />);
    expect(screen.getByText("3 of 3 tables selected")).toBeVisible();
    await userEvent.click(screen.getByRole("checkbox", { name: "dbo.Users" }));
    expect(screen.getByText("2 of 3 tables selected")).toBeVisible();
  });

  it("select none unticks all", async () => {
    render(<TableList />);
    await userEvent.click(screen.getByRole("button", { name: "Select none" }));
    expect(screen.getByText("0 of 3 tables selected")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Select all" }));
    expect(screen.getByText("3 of 3 tables selected")).toBeVisible();
  });
});
