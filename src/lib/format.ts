const short = (v: number) => (v < 99.95 ? v.toFixed(1) : Math.round(v).toLocaleString("en-US"));

/** MB below 1,024 MB, else GB (1,024-based, as SQL Server's tools count). */
export function formatBytes(bytes: number): string {
  const mb = bytes / 2 ** 20;
  if (bytes > 0 && mb < 0.1) return "< 0.1 MB";
  return mb < 1023.5 ? `${short(mb)} MB` : `${short(mb / 1024)} GB`;
}

export function formatDuration(ms: number): string {
  if (ms < 100) return "< 0.1 s";
  if (ms < 59_950) return `${(ms / 1000).toFixed(1)} s`;
  const s = Math.round(ms / 1000);
  const min = Math.floor(s / 60);
  return min < 60 ? `${min} min ${s % 60} s` : `${Math.floor(min / 60)} h ${min % 60} min`;
}
