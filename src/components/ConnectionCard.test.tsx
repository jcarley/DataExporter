import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../lib/exporterClient", () => ({ testConnection: vi.fn() }));

import * as client from "../lib/exporterClient";
import type { Connection } from "../lib/exporterClient";
import ConnectionCard from "./ConnectionCard";

const base: Connection = { server: "s", database: "d", auth: "sql", trustServerCertificate: false };

beforeEach(() => vi.resetAllMocks());

describe("ConnectionCard", () => {
  it("password fields hidden for windows auth", () => {
    const { rerender } = render(<ConnectionCard title="Source (test)" value={base} onChange={() => {}} />);
    expect(screen.getByLabelText("Password")).toHaveAttribute("type", "password");
    rerender(<ConnectionCard title="Source (test)" value={{ ...base, auth: "windows" }} onChange={() => {}} />);
    expect(screen.queryByLabelText("Password")).toBeNull();
    expect(screen.queryByLabelText("Username")).toBeNull();
  });

  it("test connection shows error message", async () => {
    vi.mocked(client.testConnection).mockRejectedValue({ kind: "connection", message: "Login failed for user" });
    render(<ConnectionCard title="Destination (local)" value={base} onChange={() => {}} />);
    await userEvent.click(screen.getByRole("button", { name: "Test connection" }));
    expect(await screen.findByText("Login failed for user")).toBeVisible();
  });

  it("success shows Connected and runs onConnected; its failure is shown", async () => {
    vi.mocked(client.testConnection).mockResolvedValue();
    const onConnected = vi.fn().mockRejectedValue({ kind: "connection", message: "list failed" });
    render(<ConnectionCard title="Source (test)" value={base} onChange={() => {}} onConnected={onConnected} />);
    await userEvent.click(screen.getByRole("button", { name: "Test connection" }));
    expect(await screen.findByText("list failed")).toBeVisible();
    expect(onConnected).toHaveBeenCalled();
  });

  it("editing a field clears the status", async () => {
    vi.mocked(client.testConnection).mockResolvedValue();
    render(<ConnectionCard title="Source (test)" value={base} onChange={() => {}} />);
    await userEvent.click(screen.getByRole("button", { name: "Test connection" }));
    expect(await screen.findByText("Connected")).toBeVisible();
    await userEvent.type(screen.getByLabelText("Server"), "x");
    expect(screen.queryByText("Connected")).toBeNull();
  });

  it("second click while testing does not test twice", async () => {
    vi.mocked(client.testConnection).mockReturnValue(new Promise(() => {}));
    render(<ConnectionCard title="Source (test)" value={base} onChange={() => {}} />);
    const btn = screen.getByRole("button", { name: "Test connection" });
    await userEvent.click(btn);
    await userEvent.click(btn);
    expect(client.testConnection).toHaveBeenCalledTimes(1);
  });

  it("editing during a pending test drops its result", async () => {
    let resolve!: () => void;
    vi.mocked(client.testConnection).mockReturnValue(new Promise<void>((r) => (resolve = r)));
    const onConnected = vi.fn().mockResolvedValue(undefined);
    render(<ConnectionCard title="Source (test)" value={base} onChange={() => {}} onConnected={onConnected} />);
    await userEvent.click(screen.getByRole("button", { name: "Test connection" }));
    await userEvent.type(screen.getByLabelText("Server"), "x");
    resolve();
    await waitFor(() => expect(screen.getByRole("button", { name: "Test connection" })).not.toHaveAttribute("aria-disabled"));
    expect(screen.queryByText("Connected")).toBeNull();
    expect(onConnected).not.toHaveBeenCalled();
  });
});
