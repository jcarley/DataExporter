import { NavLink, Outlet } from "react-router";
import { navItems } from "../navigation/navItems";

const LINK =
  "group flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-sm text-ink hover:bg-wash focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary aria-[current=page]:bg-primary-soft aria-[current=page]:font-semibold aria-[current=page]:text-primary-strong";

/** The only header, nav and main; pages render in the Outlet and add none. */
export default function AppLayout() {
  return (
    <div className="grid h-screen grid-cols-[240px_minmax(0,1fr)] grid-rows-[60px_minmax(0,1fr)] overflow-hidden bg-paper">
      <header className="col-span-2 flex items-center border-b border-border px-5">
        <span className="text-card-title font-semibold text-ink">Data Exporter</span>
      </header>
      <nav aria-label="Main" className="border-e border-border bg-sidebar px-3 pt-3">
        <ul className="flex flex-col gap-0.5">
          {navItems.map(({ to, label, icon: Icon }) => (
            <li key={to}>
              <NavLink to={to} end className={LINK}>
                <Icon aria-hidden="true" className="size-4.5 shrink-0 text-muted group-aria-[current=page]:text-primary-strong" />
                <span className="min-w-0 truncate">{label}</span>
              </NavLink>
            </li>
          ))}
        </ul>
      </nav>
      {/* relative: otherwise screen-reader-only text far down a page stretches the window, which then scrolls too. */}
      <main className="relative min-w-0 overflow-y-auto px-7 pb-8 pt-2">
        <Outlet />
      </main>
    </div>
  );
}
