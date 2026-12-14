import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import LogsPage, { logDate } from "./LogsPage";
import { copyText, listLogs, openLogsFolder, readLog } from "../lib/exporterClient";
import type { LogEntry } from "../lib/exporterClient";

vi.mock("../lib/exporterClient", () => ({
  listLogs: vi.fn(),
  readLog: vi.fn(),
  openLogsFolder: vi.fn(),
  copyText: vi.fn(),
}));

const entries: LogEntry[] = [
  { name: "refresh-2026-12-14-154210.log", outcome: "failed", size: 10 },
  { name: "refresh-2026-12-13-090300.log", outcome: "succeeded", size: 20 },
  { name: "refresh-2026-12-12-080000.log", outcome: "unfinished", size: 5 },
];

beforeEach(() => {
  vi.mocked(listLogs).mockReset().mockResolvedValue(entries);
  vi.mocked(readLog).mockReset().mockImplementation(async (name) => `contents of ${name}`);
  vi.mocked(openLogsFolder).mockReset().mockResolvedValue(undefined);
  vi.mocked(copyText).mockReset().mockResolvedValue(undefined);
});

const runList = () => screen.findByRole("list", { name: "Refresh runs" });

describe("LogsPage", () => {
  it("lists runs newest first with date and outcome labels", async () => {
    render(<LogsPage />);
    const rows = within(await runList()).getAllByRole("button");
    expect(rows.map((r) => r.textContent)).toEqual([
      `${logDate(entries[0].name)}Failed`,
      `${logDate(entries[1].name)}Succeeded`,
      `${logDate(entries[2].name)}Unfinished`,
    ]);
  });

  it("opens the newest log in monospace", async () => {
    render(<LogsPage />);
    const text = await screen.findByText("contents of refresh-2026-12-14-154210.log");
    expect(text).toHaveClass("font-mono");
    expect(readLog).toHaveBeenCalledWith("refresh-2026-12-14-154210.log");
    expect(within(await runList()).getAllByRole("button")[0]).toHaveAttribute("aria-current", "true");
  });

  it("shows another log when its row is clicked", async () => {
    render(<LogsPage />);
    await userEvent.click(within(await runList()).getAllByRole("button")[1]);
    expect(await screen.findByText("contents of refresh-2026-12-13-090300.log")).toBeVisible();
    const rows = within(await runList()).getAllByRole("button");
    expect(rows[1]).toHaveAttribute("aria-current", "true");
    expect(rows[1]).toHaveClass("bg-primary-soft");
    expect(rows[0]).not.toHaveAttribute("aria-current");
  });

  it("opens the logs folder, and says so when it can't", async () => {
    render(<LogsPage />);
    await userEvent.click(screen.getByRole("button", { name: "Open logs folder" }));
    expect(openLogsFolder).toHaveBeenCalled();
    expect(screen.queryByText("Couldn't open the logs folder.")).toBeNull();
    vi.mocked(openLogsFolder).mockRejectedValueOnce(new Error("no"));
    await userEvent.click(screen.getByRole("button", { name: "Open logs folder" }));
    expect(await screen.findByText("Couldn't open the logs folder.")).toBeVisible();
  });

  it("copies the log, and says so when it can't", async () => {
    render(<LogsPage />);
    await screen.findByText("contents of refresh-2026-12-14-154210.log");
    await userEvent.click(screen.getByRole("button", { name: "Copy" }));
    expect(copyText).toHaveBeenCalledWith("contents of refresh-2026-12-14-154210.log");
    expect(await screen.findByText("Copied")).toBeVisible();
    vi.mocked(copyText).mockRejectedValueOnce(new Error("denied"));
    await userEvent.click(screen.getByRole("button", { name: "Copy" }));
    expect(await screen.findByText("Couldn't copy the log.")).toBeVisible();
  });

  it("shows an empty state and no viewer when there are no logs", async () => {
    vi.mocked(listLogs).mockResolvedValue([]);
    render(<LogsPage />);
    expect(await screen.findByText("No refresh runs logged yet.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Copy" })).toBeNull();
    expect(readLog).not.toHaveBeenCalled();
  });

  it("shows the error when the list can't be read", async () => {
    vi.mocked(listLogs).mockRejectedValue({ kind: "internal", message: "list logs: denied" });
    render(<LogsPage />);
    expect(await screen.findByText("list logs: denied")).toBeVisible();
  });

  it("announces copy results and errors to screen readers", async () => {
    render(<LogsPage />);
    await screen.findByText("contents of refresh-2026-12-14-154210.log");
    await userEvent.click(screen.getByRole("button", { name: "Copy" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Copied");
    vi.mocked(copyText).mockRejectedValueOnce(new Error("denied"));
    await userEvent.click(screen.getByRole("button", { name: "Copy" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Couldn't copy the log.");
    vi.mocked(openLogsFolder).mockRejectedValueOnce(new Error("no"));
    await userEvent.click(screen.getByRole("button", { name: "Open logs folder" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Couldn't open the logs folder.");
  });

  it("announces a list error", async () => {
    vi.mocked(listLogs).mockRejectedValue({ kind: "internal", message: "list logs: denied" });
    render(<LogsPage />);
    expect(await screen.findByRole("alert")).toHaveTextContent("list logs: denied");
  });

  it("formats the date from the file name", () => {
    expect(logDate("refresh-2026-12-14-154210.log")).toBe("14 Dec 2026, 15:42:10");
    expect(logDate("refresh-2026-12-14-154210-2.log")).toBe("14 Dec 2026, 15:42:10");
  });
});
