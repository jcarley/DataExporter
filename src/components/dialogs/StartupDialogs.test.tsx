import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../lib/exporterClient", () => ({
  checkSqlpackage: vi.fn(),
  connectionsExist: vi.fn(),
  unlockConnections: vi.fn(),
  resetConnections: vi.fn(),
  openSqlpackageDownload: vi.fn(),
}));

import * as client from "../../lib/exporterClient";
import { useExporterStore } from "../../stores/exporterStore";
import SqlpackageDialog from "./SqlpackageDialog";
import UnlockDialog from "./UnlockDialog";
import RefreshPage from "../../pages/RefreshPage";

const m = vi.mocked(client);

beforeEach(() => {
  vi.resetAllMocks();
  useExporterStore.setState({ sqlpackage: "checking", lock: "unknown" });
});

describe("startup dialogs", () => {
  it("shows install dialog when sqlpackage missing", async () => {
    useExporterStore.setState({ sqlpackage: "missing", lock: "none" });
    m.checkSqlpackage.mockResolvedValue("/usr/bin/sqlpackage");
    m.connectionsExist.mockResolvedValue(false);
    render(<SqlpackageDialog />);
    expect(screen.getByText("sqlpackage is not installed")).toBeVisible();
    expect(screen.getByText("dotnet tool install -g microsoft.sqlpackage")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Check again" }));
    expect(m.checkSqlpackage).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(screen.queryByText("sqlpackage is not installed")).toBeNull());
  });

  it("unlock wrong password shows error", async () => {
    useExporterStore.setState({ sqlpackage: "found", lock: "locked" });
    m.unlockConnections.mockRejectedValue({ kind: "wrong_password" });
    render(<UnlockDialog />);
    await userEvent.type(screen.getByLabelText("Password"), "nope");
    await userEvent.click(screen.getByRole("button", { name: "Unlock" }));
    expect(await screen.findByText("That password didn't work. Try again.")).toBeVisible();
    expect(screen.getByText("Unlock saved connections")).toBeVisible();
  });

  it("start fresh confirms then resets", async () => {
    useExporterStore.setState({ sqlpackage: "found", lock: "locked" });
    m.resetConnections.mockResolvedValue();
    render(<UnlockDialog />);
    await userEvent.click(screen.getByRole("button", { name: "Start fresh" }));
    expect(screen.getByText("Delete your saved connections? Your table selections are kept.")).toBeVisible();
    expect(m.resetConnections).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Delete connections" }));
    await waitFor(() => expect(useExporterStore.getState().lock).toBe("none"));
    expect(m.resetConnections).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("Unlock saved connections")).toBeNull();
  });

  it("rejected startup shows the error and Try again recovers", async () => {
    m.checkSqlpackage.mockRejectedValueOnce({ kind: "internal", message: "boom" });
    m.connectionsExist.mockResolvedValue(false);
    render(<RefreshPage />);
    expect(await screen.findByText(/Couldn't check your setup\. boom/)).toBeVisible();
    m.checkSqlpackage.mockResolvedValue("/usr/bin/sqlpackage");
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(screen.queryByText(/Couldn't check your setup/)).toBeNull());
    expect(useExporterStore.getState().sqlpackage).toBe("found");
  });

  it("Check again shows the error in the dialog when the re-check rejects", async () => {
    useExporterStore.setState({ sqlpackage: "missing", lock: "none" });
    m.checkSqlpackage.mockRejectedValue({ kind: "internal", message: "boom" });
    m.connectionsExist.mockResolvedValue(false);
    render(<SqlpackageDialog />);
    await userEvent.click(screen.getByRole("button", { name: "Check again" }));
    expect(await screen.findByText(/Couldn't check your setup\. boom/)).toBeVisible();
  });

  it("startup after unlock leaves lock unlocked", async () => {
    useExporterStore.setState({ sqlpackage: "found", lock: "unlocked" });
    m.checkSqlpackage.mockResolvedValue("/usr/bin/sqlpackage");
    m.connectionsExist.mockResolvedValue(true);
    await useExporterStore.getState().startup();
    expect(useExporterStore.getState().lock).toBe("unlocked");
  });
});
