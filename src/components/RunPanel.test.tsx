import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useExporterStore } from "../stores/exporterStore";
import RunPanel from "./RunPanel";
import { revealLog } from "../lib/exporterClient";

vi.mock("../lib/exporterClient", () => ({ revealLog: vi.fn() }));

const set = (run: ReturnType<typeof useExporterStore.getState>["run"]) => useExporterStore.setState({ run });
beforeEach(() => set({ status: "idle" }));

describe("RunPanel", () => {
  it("progress events render steps and rows", () => {
    set({
      status: "running",
      step: "data",
      schema: { done: 120, total: 430 },
      data: { done: 14, total: 62, rows: 3000000, rowCount: 18400000 },
      copying: [
        { name: "dbo.Orders", rows: 1200000, rowCount: 3400000, rowByRow: false },
        null,
        { name: "dbo.Notes", rows: 5, rowCount: 0, rowByRow: true },
      ],
    });
    render(<RunPanel />);
    const items = screen.getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("Extract schemaDone");
    expect(items[1]).toHaveTextContent("Prepare databaseDone");
    expect(items[2]).toHaveTextContent("Create objects 120 / 430Done");
    expect(items[3]).toHaveTextContent("Copy data 14 / 62 tablesIn progress");
    expect(items[4]).toHaveTextContent("Update sequencesWaiting");
    const lines = within(screen.getByRole("list", { name: "Copying now" })).getAllByRole("listitem");
    expect(lines.map((l) => l.textContent)).toEqual(["dbo.Orders1,200,000 / 3,400,000 rows", "dbo.Notesrow by row5 / 0 rows"]);
    expect(screen.getByRole("progressbar", { name: "dbo.Orders" })).toHaveAttribute("value", "1200000");
    expect(screen.getByRole("progressbar", { name: "dbo.Notes" })).toHaveAttribute("max", "1");
    expect(screen.getByText("4,200,005 / 18,400,000 rows in total")).toBeVisible();
  });

  it("summary lists skipped objects", () => {
    set({
      status: "done",
      summary: {
        skipped: [{ object: "dbo.RemoteView", error: "Invalid object name" }],
        tablesCopied: 61,
        rowsCopied: 2500,
        tablesSkipped: ["dbo.Broken"],
        tablesRowByRow: [],
        tables: [],
        copyMillis: 0,
      },
    });
    render(<RunPanel />);
    expect(screen.getByText("Refresh complete")).toBeVisible();
    expect(screen.getByText("61 tables, 2,500 rows, 0.0 MB copied in < 0.1 s")).toBeVisible();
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
    set({ status: "done", summary: { skipped: [], tablesCopied: 1, rowsCopied: 1, tablesSkipped: [], tablesRowByRow: [], tables: [], copyMillis: 0 } });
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
        tablesRowByRow: [],
        tables: [],
        copyMillis: 0,
      },
    });
    render(<RunPanel />);
    expect(screen.getByText("first")).toBeVisible();
    expect(screen.getByText("second")).toBeVisible();
    expect(error.mock.calls.flat().join(" ")).not.toMatch(/same key/);
    error.mockRestore();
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

  const summary = { skipped: [], tablesCopied: 1, rowsCopied: 1, tablesSkipped: [], tablesRowByRow: [], tables: [], copyMillis: 0 };
  const failure = { kind: "refresh_failed" as const, step: "data" as const, table: null, message: "x", output: null };

  it.each([
    ["running", { status: "running" as const }],
    ["done", { status: "done" as const, summary }],
    ["failed", { status: "failed" as const, error: failure }],
  ])("shows the log file name and reveals it while %s", async (_n, run) => {
    set({ ...run, log: "C:\\Users\\me\\logs\\run-1.log" });
    render(<RunPanel />);
    expect(screen.getByText("run-1.log")).toHaveClass("font-mono");
    await userEvent.click(screen.getByRole("button", { name: "Show log file" }));
    expect(revealLog).toHaveBeenCalledWith("C:\\Users\\me\\logs\\run-1.log");
  });

  it("says so when the log folder can't be opened, and clears it on a later success", async () => {
    vi.mocked(revealLog).mockRejectedValueOnce(new Error("no opener"));
    set({ status: "failed", error: failure, log: "/home/me/logs/run-3.log" });
    render(<RunPanel />);
    const button = screen.getByRole("button", { name: "Show log file" });
    await userEvent.click(button);
    expect(await screen.findByText("Couldn't open the log folder.")).toBeVisible();
    vi.mocked(revealLog).mockResolvedValueOnce(undefined);
    await userEvent.click(button);
    expect(screen.queryByText("Couldn't open the log folder.")).toBeNull();
  });

  it("handles forward slashes in the log path", () => {
    set({ status: "running", log: "/home/me/logs/run-2.log" });
    render(<RunPanel />);
    expect(screen.getByText("run-2.log")).toBeVisible();
  });

  it.each([
    ["running", { status: "running" as const }],
    ["done", { status: "done" as const, summary }],
    ["failed", { status: "failed" as const, error: failure }],
  ])("says the log is unavailable while %s", (_n, run) => {
    set({ ...run, log: null });
    render(<RunPanel />);
    expect(screen.getByText("Log unavailable for this run.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Show log file" })).toBeNull();
  });

  it("shows nothing about the log before the event arrives", () => {
    set({ status: "running" });
    render(<RunPanel />);
    expect(screen.queryByText("Log unavailable for this run.")).toBeNull();
    expect(screen.queryByRole("button", { name: "Show log file" })).toBeNull();
  });

  it("says why a run was refused when the servers turn out to be the same", () => {
    set({ status: "failed", error: { kind: "destination_is_source" } });
    render(<RunPanel />);
    expect(screen.getByText("The destination can't be the same database as the source.")).toBeVisible();
  });

  it("says why when sqlpackage has gone missing", () => {
    set({ status: "failed", error: { kind: "sqlpackage_missing" } });
    render(<RunPanel />);
    expect(screen.getByRole("alert")).toHaveTextContent(/sqlpackage wasn't found/);
  });

  it("shows each table's size and time, slowest first, and sorts by any column", async () => {
    const t = (table: string, rows: number, mb: number, millis: number) => ({ table, rows, bytes: mb * 2 ** 20, millis });
    set({
      status: "done",
      summary: {
        ...summary,
        tablesCopied: 3,
        rowsCopied: 9312,
        tablesRowByRow: ["dbo.Documents"],
        tables: [t("dbo.Status", 12, 0.01, 50), t("dbo.Orders", 9000, 2048, 130_000), t("dbo.Documents", 300, 512, 9_400)],
        copyMillis: 131_000,
      },
    });
    render(<RunPanel />);
    expect(screen.getByText("3 tables, 9,312 rows, 2.5 GB copied in 2 min 11 s")).toBeVisible();
    const region = screen.getByRole("region", { name: "Copied tables" });
    const rows = () => within(region).getAllByRole("row").slice(1).map((r) => r.textContent);
    expect(rows()).toEqual([
      "dbo.Orders9,0002.0 GB2 min 10 s",
      "dbo.Documentsrow by row300512 MB9.4 s",
      "dbo.Status12< 0.1 MB< 0.1 s",
    ]);
    expect(within(screen.getByRole("status")).queryByRole("table")).toBeNull();
    const first = () => rows()[0];
    await userEvent.click(within(region).getByRole("button", { name: "Table" }));
    expect(first()).toMatch(/^dbo.Documents/);
    await userEvent.click(within(region).getByRole("button", { name: "Size" }));
    expect(first()).toMatch(/^dbo.Orders/);
    await userEvent.click(within(region).getByRole("button", { name: "Rows" }));
    await userEvent.click(within(region).getByRole("button", { name: "Rows" }));
    expect(first()).toMatch(/^dbo.Status/);
  });

  it("keeps the finished count but not the table lines after a failure", () => {
    set({
      status: "failed",
      step: "data",
      error: failure,
      data: { done: 2, total: 9, rows: 10, rowCount: 100 },
      copying: [{ name: "dbo.Orders", rows: 5, rowCount: 10, rowByRow: false }],
    });
    render(<RunPanel />);
    expect(screen.getByText("2 / 9 tables")).toBeVisible();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });
});
