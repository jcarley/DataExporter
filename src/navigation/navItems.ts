import { RefreshCw, ScrollText } from "lucide-react";
import type { LucideIcon } from "lucide-react";

export const navItems: { label: string; to: string; icon: LucideIcon }[] = [
  { label: "Refresh", to: "/", icon: RefreshCw },
  { label: "Logs", to: "/logs", icon: ScrollText },
];
