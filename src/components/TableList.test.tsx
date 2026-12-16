import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { useExporterStore } from "../stores/exporterStore";
import TableList from "./TableList";

beforeEach(() =>
  useExporterStore.setState({
    tablesFor: useExporterStore.getState().source,
    tablesError: undefined,
    tables: [
      { schema: "dbo", name: "Orders", rowCount: 12345, rowByRow: null },
      { schema: "dbo", name: "Users", rowCount: 3, rowByRow: null },
      { schema: "audit", name: "Log", rowCount: 0, rowByRow: null },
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

  it("sorts by name and by rows, in both directions", async () => {
    useExporterStore.setState((s) => ({ tables: [...s.tables, { schema: "dbo", name: "Empty", rowCount: 0, rowByRow: null }] }));
    render(<TableList />);
    const names = () => screen.getAllByRole("checkbox").map((c) => c.getAttribute("aria-label"));
    const header = (name: string) => screen.getByRole("columnheader", { name });
    const click = (name: string) => userEvent.click(screen.getByRole("button", { name }));

    expect(names()).toEqual(["audit.Log", "dbo.Empty", "dbo.Orders", "dbo.Users"]);
    expect(header("Table")).toHaveAttribute("aria-sort", "ascending");

    await click("Rows");
    expect(names()).toEqual(["dbo.Orders", "dbo.Users", "audit.Log", "dbo.Empty"]);
    expect(header("Rows")).toHaveAttribute("aria-sort", "descending");
    expect(header("Table")).not.toHaveAttribute("aria-sort");

    await click("Rows");
    expect(names()).toEqual(["audit.Log", "dbo.Empty", "dbo.Users", "dbo.Orders"]);
    expect(header("Rows")).toHaveAttribute("aria-sort", "ascending");

    await click("Table");
    expect(names()).toEqual(["audit.Log", "dbo.Empty", "dbo.Orders", "dbo.Users"]);
    await click("Table");
    expect(names()).toEqual(["dbo.Users", "dbo.Orders", "dbo.Empty", "audit.Log"]);
    expect(header("Table")).toHaveAttribute("aria-sort", "descending");
  });

  it("labels tables that will or may be copied row by row, and says why", () => {
    const table = (name: string, rowByRow: "always" | "maybe" | null) => ({ schema: "dbo", name, rowCount: 1, rowByRow });
    useExporterStore.setState({ tables: [table("Documents", "always"), table("Notes", "maybe"), table("Orders", null)] });
    render(<TableList />);
    const row = (name: string) => screen.getByRole("checkbox", { name }).closest("tr");
    expect(row("dbo.Documents")).toHaveTextContent("dbo.DocumentsRow by row. Slower to copy: it has an XML or image column.");
    expect(row("dbo.Notes")).toHaveTextContent("May copy row by row. Slower to copy if any value is over 64 KB.");
    expect(row("dbo.Orders")).not.toHaveTextContent(/row by row/i);
  });

  it("says the ticks only control data", () => {
    render(<TableList />);
    expect(screen.getByRole("columnheader", { name: "Copy data" })).toBeVisible();
    expect(screen.getByText(/Every table's structure is copied/)).toBeVisible();
  });

  it("unticking updates count", async () => {
    render(<TableList />);
    expect(screen.getByText("Copying data for 3 of 3 tables")).toBeVisible();
    await userEvent.click(screen.getByRole("checkbox", { name: "dbo.Users" }));
    expect(screen.getByText("Copying data for 2 of 3 tables")).toBeVisible();
  });

  it("hides a list loaded for a different source and says how to load it", () => {
    useExporterStore.setState({ tablesFor: null });
    render(<TableList />);
    expect(screen.queryByRole("checkbox")).toBeNull();
    expect(screen.getByText("Test the source connection to load its tables.")).toBeVisible();
    expect(screen.getByRole("button", { name: "Select none" })).toBeDisabled();
  });

  it("shows a table load failure", () => {
    useExporterStore.setState({ tablesFor: null, tablesError: { kind: "connection", message: "Login failed" } });
    render(<TableList />);
    expect(screen.getByRole("alert")).toHaveTextContent("Couldn't load tables: Login failed");
  });

  it("select none unticks all", async () => {
    render(<TableList />);
    await userEvent.click(screen.getByRole("button", { name: "Select none" }));
    expect(screen.getByText("Copying data for 0 of 3 tables")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Select all" }));
    expect(screen.getByText("Copying data for 3 of 3 tables")).toBeVisible();
  });
});
