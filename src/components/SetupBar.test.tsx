import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";

vi.mock("../lib/exporterClient", () => ({
  saveSetups: vi.fn(),
  saveUnticked: vi.fn(),
  loadUnticked: vi.fn(),
  listTables: vi.fn(),
}));

import * as client from "../lib/exporterClient";
import type { Setup } from "../lib/exporterClient";
import { useExporterStore } from "../stores/exporterStore";
import SetupBar from "./SetupBar";

const m = vi.mocked(client);
const conn = (server: string) => ({ server, database: "Db", auth: "windows" as const, trustServerCertificate: true });
const setup = (name: string): Setup => ({ name, source: conn(name), destination: conn("localhost"), unticked: [] });
const button = (name: string) => screen.getByRole("button", { name });
const edit = () => useExporterStore.getState().setDestination(conn("edited"));

beforeEach(async () => {
  vi.resetAllMocks();
  m.listTables.mockResolvedValue([]);
  m.loadUnticked.mockResolvedValue([]);
  useExporterStore.setState({ ...useExporterStore.getInitialState(), lock: "unlocked", setups: [setup("One"), setup("Two")] }, true);
  await useExporterStore.getState().openSetup("One");
});

it("opens a picked setup", async () => {
  render(<SetupBar />);
  expect(screen.getByText("Saved")).toBeVisible();
  await userEvent.selectOptions(screen.getByLabelText("Setup"), "Two");
  expect(useExporterStore.getState().source.server).toBe("Two");
});

it("asks before dropping unsaved changes", async () => {
  edit();
  render(<SetupBar />);
  expect(screen.getByText("Unsaved changes")).toBeVisible();
  await userEvent.selectOptions(screen.getByLabelText("Setup"), "Two");
  await userEvent.click(button("Cancel"));
  expect(useExporterStore.getState()).toMatchObject({ setup: "One", destination: conn("edited") });
  await userEvent.selectOptions(screen.getByLabelText("Setup"), "Two");
  await userEvent.click(button("Discard changes"));
  expect(useExporterStore.getState().setup).toBe("Two");
});

it("Save updates the open setup, and shows a failure", async () => {
  edit();
  render(<SetupBar />);
  m.saveSetups.mockRejectedValueOnce({ kind: "internal", message: "disk full" });
  await userEvent.click(button("Save"));
  expect(await screen.findByRole("alert")).toHaveTextContent("Couldn't save your setups: disk full");
  await userEvent.click(button("Save"));
  expect(await screen.findByText("Saved")).toBeVisible();
  expect(useExporterStore.getState().setups.map((s) => s.name)).toEqual(["One", "Two"]);
  expect(screen.queryByRole("alert")).toBeNull();
});

it("Save as refuses a name in use, then adds the new one", async () => {
  render(<SetupBar />);
  await userEvent.click(button("Save as…"));
  await userEvent.type(screen.getByLabelText("Name"), "two ");
  expect(screen.getByText("A setup with this name already exists.")).toBeVisible();
  await userEvent.type(screen.getByLabelText("Name"), "b{Enter}");
  await waitFor(() => expect(useExporterStore.getState().setup).toBe("two b"));
  expect(useExporterStore.getState().setups.map((s) => s.name)).toEqual(["two b", "One", "Two"]);
});

it("Delete asks first", async () => {
  render(<SetupBar />);
  await userEvent.click(button("Delete"));
  expect(m.saveSetups).not.toHaveBeenCalled();
  await userEvent.click(button("Delete setup"));
  await waitFor(() => expect(useExporterStore.getState().setups.map((s) => s.name)).toEqual(["Two"]));
});

it.each([
  ["startup hasn't checked for a saved file", { lock: "unknown" as const }],
  ["a refresh is running", { run: { status: "running" as const } }],
])("is locked while %s", (_, state) => {
  edit();
  useExporterStore.setState(state);
  render(<SetupBar />);
  for (const name of ["Save", "Save as…", "Delete"]) expect(button(name)).toBeDisabled();
  expect(screen.getByLabelText("Setup")).toBeDisabled();
});
