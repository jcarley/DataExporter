import { expect, it } from "vitest";
import { formatBytes, formatDuration } from "./format";

const MB = 2 ** 20;

it.each([
  [0, "0.0 MB"],
  [8192, "< 0.1 MB"],
  [1.5 * MB, "1.5 MB"],
  [99.96 * MB, "100 MB"],
  [1023 * MB, "1,023 MB"],
  [1023.9 * MB, "1.0 GB"],
  [2150 * MB, "2.1 GB"],
  [2048 * 1024 * MB, "2,048 GB"],
])("formats %d bytes as %s", (bytes, text) => expect(formatBytes(bytes)).toBe(text));

it.each([
  [0, "< 0.1 s"],
  [9_400, "9.4 s"],
  [59_960, "1 min 0 s"],
  [348_000, "5 min 48 s"],
  [3_599_800, "1 h 0 min"],
  [7_500_000, "2 h 5 min"],
])("formats %d ms as %s", (ms, text) => expect(formatDuration(ms)).toBe(text));
