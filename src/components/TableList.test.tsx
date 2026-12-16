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
