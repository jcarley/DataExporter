import { render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useExporterStore } from "../stores/exporterStore";
import RunPanel from "./RunPanel";

const set = (run: ReturnType<typeof useExporterStore.getState>["run"]) => useExporterStore.setState({ run });
beforeEach(() => set({ status: "idle" }));

describe("RunPanel", () => {
  it("progress events render steps and rows", () => {
    set({
      status: "running",
      step: "data",
      schema: { done: 120, total: 430 },
      table: { name: "dbo.Orders", index: 14, total: 62, rowCount: 3400000, rows: 1200000 },
    });
    render(<RunPanel />);
    const items = screen.getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("Extract schemaDone");
    expect(items[1]).toHaveTextContent("Prepare databaseDone");
    expect(items[2]).toHaveTextContent("Create objects 120 / 430Done");
    expect(items[3]).toHaveTextContent("Copy data 14 / 62 tablesIn progress");
    expect(items[4]).toHaveTextContent("Update sequencesWaiting");
    expect(screen.getByText("dbo.Orders")).toBeVisible();
    expect(screen.getByText("1,200,000 / 3,400,000 rows")).toBeVisible();
  });

  it("summary lists skipped objects", () => {
    set({
      status: "done",
      summary: {
        skipped: [{ object: "dbo.RemoteView", error: "Invalid object name" }],
        tablesCopied: 61,
        rowsCopied: 2500,
        tablesSkipped: ["dbo.Broken"],
      },
    });
    render(<RunPanel />);
    expect(screen.getByText("Refresh complete")).toBeVisible();
    expect(screen.getByText("61 tables, 2500 rows copied")).toBeVisible();
    expect(screen.getByText("1 objects couldn't be created and were skipped")).toBeVisible();
    expect(screen.getByText("dbo.RemoteView")).toBeVisible();
    expect(screen.getByText("Invalid object name")).toBeVisible();
    expect(screen.getByText("dbo.Broken")).toBeVisible();
    expect(screen.getByText("Data not copied because the table couldn't be created")).toBeVisible();
  });

  it("completion is announced in a status region; counters are not", () => {
    set({ status: "running", step: "schema", schema: { done: 1, total: 2 } });
    const { rerender } = render(<RunPanel />);
    expect(screen.queryByRole("status")).toBeNull();
    set({ status: "done", summary: { skipped: [], tablesCopied: 1, rowsCopied: 1, tablesSkipped: [] } });
    rerender(<RunPanel />);
    expect(within(screen.getByRole("status")).getByText("Refresh complete")).toBeVisible();
    expect(within(screen.getByRole("status")).queryByText("Create objects")).toBeNull();
  });

  it("skipped objects with the same name render without key clashes", () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    set({
      status: "done",
      summary: {
        skipped: [
          { object: "Procedure [dbo].[P]", error: "first" },
          { object: "Procedure [dbo].[P]", error: "second" },
        ],
        tablesCopied: 0,
        rowsCopied: 0,
        tablesSkipped: [],
      },
    });
    render(<RunPanel />);
    expect(screen.getByText("first")).toBeVisible();
    expect(screen.getByText("second")).toBeVisible();
    expect(error.mock.calls.flat().join(" ")).not.toMatch(/same key/);
    error.mockRestore();
  });

  it("done with a save error shows the settings warning", () => {
    set({ status: "done", summary: { skipped: [], tablesCopied: 1, rowsCopied: 1, tablesSkipped: [] }, error: { kind: "internal", message: "disk full" } });
    render(<RunPanel />);
    expect(screen.getByText("Your settings couldn't be saved: disk full")).toBeVisible();
  });

  it("failure shows step and output", () => {
    set({
      status: "failed",
      error: { kind: "refresh_failed", step: "data", table: "dbo.Orders", message: "bcp exited 1", output: "line one\nline two" },
    });
    render(<RunPanel />);
    expect(screen.getByText("Refresh failed during Copy data")).toBeVisible();
    expect(within(screen.getByRole("alert")).getByText("dbo.Orders")).toBeVisible();
    expect(screen.getByText("bcp exited 1")).toBeVisible();
    expect(screen.getByText(/line one/)).toBeInTheDocument();
  });

  it("all shown steps are Done during cleanup", () => {
    set({ status: "running", step: "cleanup" });
    render(<RunPanel />);
    for (const li of screen.getAllByRole("listitem")) expect(li).toHaveTextContent("Done");
  });

  it("failed step shows Failed and later steps stay Waiting", () => {
    set({
      status: "failed",
      step: "schema",
      error: { kind: "refresh_failed", step: "schema", table: null, message: "x", output: null },
    });
    render(<RunPanel />);
    const items = screen.getAllByRole("listitem");
    expect(items[1]).toHaveTextContent("Done");
    expect(items[2]).toHaveTextContent("Failed");
    expect(items[3]).toHaveTextContent("Waiting");
    expect(screen.queryByText("In progress")).toBeNull();
  });
});
