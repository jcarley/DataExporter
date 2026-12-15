import { render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";

vi.mock("../lib/exporterClient", () => ({ checkSqlpackage: vi.fn(), connectionsExist: vi.fn() }));

import * as client from "../lib/exporterClient";
import { useExporterStore } from "../stores/exporterStore";
import RefreshPage from "./RefreshPage";

beforeEach(() => {
  vi.mocked(client.checkSqlpackage).mockResolvedValue("/sqlpackage");
  vi.mocked(client.connectionsExist).mockResolvedValue(false);
  useExporterStore.setState(useExporterStore.getInitialState(), true);
});

it("connections can't be edited during a run, so the ones saved after it are the ones it used", async () => {
  useExporterStore.setState({ run: { status: "running" } });
  render(<RefreshPage />);
  const fields = [...screen.getAllByLabelText("Server"), ...screen.getAllByLabelText("Trust server certificate")];
  expect(fields).toHaveLength(4);
  for (const f of fields) expect(f).toBeDisabled();
  useExporterStore.setState({ run: { status: "done" } });
  expect(await screen.findAllByLabelText("Server")).toHaveLength(2);
  for (const f of fields) expect(f).toBeEnabled();
});
