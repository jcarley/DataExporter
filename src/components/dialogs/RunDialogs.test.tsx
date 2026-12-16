import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../lib/exporterClient", () => ({
  checkSqlpackage: vi.fn(),
  connectionsExist: vi.fn(),
  checkDestination: vi.fn(),
  startRefresh: vi.fn(),
  onRefreshProgress: vi.fn(),
  saveUnticked: vi.fn(),
  saveSetups: vi.fn(),
  loadUnticked: vi.fn(),
  openSqlpackageDownload: vi.fn(),
}));

import * as client from "../../lib/exporterClient";
import RefreshPage from "../../pages/RefreshPage";
import { useExporterStore } from "../../stores/exporterStore";
import ConfirmDropDialog from "./ConfirmDropDialog";
import SetPasswordDialog from "./SetPasswordDialog";

const m = vi.mocked(client);
const conn = (server: string, database: string) => ({ server, database, auth: "windows" as const, trustServerCertificate: true });

beforeEach(() => {
  vi.resetAllMocks();
  m.checkSqlpackage.mockResolvedValue("/usr/bin/sqlpackage");
  m.connectionsExist.mockResolvedValue(false);
  m.loadUnticked.mockResolvedValue([]);
  const source = conn("test-srv", "SeedDb");
  useExporterStore.setState({
    sqlpackage: "found",
    lock: "none",
    source,
    tablesFor: source,
    destination: conn("localhost", "SeedLocal"),
    run: { status: "idle" },
    pendingSave: null,
  });
});

describe("refresh run dialogs", () => {
  it("remote destination blocked before confirm", async () => {
    m.checkDestination.mockRejectedValue({ kind: "destination_not_local" });
    render(<RefreshPage />);
    await userEvent.click(screen.getByRole("button", { name: "Refresh local database" }));
    expect(await screen.findByText("The destination must be a SQL Server on this computer.")).toBeVisible();
    expect(screen.queryByText("Replace local database?")).toBeNull();
  });

  it("same database as source is blocked", async () => {
    m.checkDestination.mockRejectedValue({ kind: "destination_is_source" });
    render(<RefreshPage />);
    await userEvent.click(screen.getByRole("button", { name: "Refresh local database" }));
    expect(await screen.findByText("The destination can't be the same database as the source.")).toBeVisible();
  });

  it("passes the check, confirms, and starts the refresh with ticked tables", async () => {
    m.checkDestination.mockResolvedValue();
    m.onRefreshProgress.mockResolvedValue(() => {});
    m.startRefresh.mockResolvedValue({ skipped: [], tablesCopied: 1, rowsCopied: 1, tablesSkipped: [], tablesRowByRow: [], tables: [], copyMillis: 0 });
    useExporterStore.setState({
      tables: [{ schema: "dbo", name: "A", rowCount: 1, rowByRow: null }, { schema: "dbo", name: "B", rowCount: 1, rowByRow: null }],
      unticked: new Set(["dbo.B"]),
    });
    render(<RefreshPage />);
    await userEvent.click(screen.getByRole("button", { name: "Refresh local database" }));
    await userEvent.type(await screen.findByLabelText("Type SeedLocal to confirm"), "SeedLocal");
    await userEvent.click(screen.getByRole("button", { name: "Replace database" }));
    await waitFor(() => expect(m.startRefresh).toHaveBeenCalled());
    expect(m.startRefresh.mock.calls[0][2]).toEqual(["dbo.A"]);
    expect(await screen.findByText("Refresh complete")).toBeVisible();
  });

  it("Refresh stays disabled until the source's tables are loaded", () => {
    useExporterStore.setState({ tablesFor: null });
    render(<RefreshPage />);
    expect(screen.getByRole("button", { name: "Refresh local database" })).toBeDisabled();
    expect(screen.getByText("Test the source connection to load its tables.")).toBeVisible();
  });

  it("confirm requires exact database name", async () => {
    const onConfirm = vi.fn();
    render(<ConfirmDropDialog open onCancel={() => {}} onConfirm={onConfirm} />);
    const body = "This will delete SeedLocal on localhost and rebuild it from SeedDb on test-srv. Anything you changed locally will be lost.";
    expect(screen.getByText((_, el) => el?.tagName === "P" && el.textContent === body)).toBeVisible();
    const button = screen.getByRole("button", { name: "Replace database" });
    expect(button).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Type SeedLocal to confirm"), "seedlocal");
    expect(button).toBeDisabled();
    await userEvent.clear(screen.getByLabelText("Type SeedLocal to confirm"));
    await userEvent.type(screen.getByLabelText("Type SeedLocal to confirm"), "SeedLocal");
    expect(button).toBeEnabled();
    await userEvent.click(button);
    expect(onConfirm).toHaveBeenCalled();
  });

  it("set password requires matching fields", async () => {
    useExporterStore.setState({ pendingSave: "S" });
    m.saveSetups.mockResolvedValue();
    render(<SetPasswordDialog />);
    const save = screen.getByRole("button", { name: "Save" });
    expect(save).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Password"), "abc");
    await userEvent.type(screen.getByLabelText("Confirm password"), "abd");
    expect(save).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Confirm password"), "{Backspace}c");
    expect(save).toBeEnabled();
    await userEvent.click(save);
    await waitFor(() => expect(useExporterStore.getState().pendingSave).toBeNull());
    expect(m.saveSetups).toHaveBeenCalledWith([expect.objectContaining({ name: "S" })], "abc");
  });

  it("set password saves once however often Save is pressed", async () => {
    useExporterStore.setState({ pendingSave: "S" });
    let finish = () => {};
    m.saveSetups.mockReturnValue(new Promise<void>((r) => (finish = r)));
    render(<SetPasswordDialog />);
    await userEvent.type(screen.getByLabelText("Password"), "a");
    await userEvent.type(screen.getByLabelText("Confirm password"), "a{Enter}{Enter}");
    expect(m.saveSetups).toHaveBeenCalledTimes(1);
    finish();
    await waitFor(() => expect(useExporterStore.getState().pendingSave).toBeNull());
  });

  it("set password shows a save error and Cancel closes", async () => {
    useExporterStore.setState({ pendingSave: "S" });
    m.saveSetups.mockRejectedValue({ kind: "internal", message: "disk full" });
    render(<SetPasswordDialog />);
    await userEvent.type(screen.getByLabelText("Password"), "a");
    await userEvent.type(screen.getByLabelText("Confirm password"), "a");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("disk full")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(useExporterStore.getState().pendingSave).toBeNull();
  });
});
