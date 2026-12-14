import { useEffect, useRef } from "react";
import type { ReactNode } from "react";

interface PageHeaderProps {
  /** Rendered as the page's only h1. */
  title: string;
  /** One line of secondary text under the title. Static page copy only. */
  description?: string;
  /** Right-side action slot. Nothing is rendered for it when absent. */
  actions?: ReactNode;
}

/**
 * Page title (focused on page change), optional description and the page's
 * action slot. All are direct children of the root; a grid places the
 * description under the title and the actions to the right of both.
 */
export default function PageHeader({ title, description, actions }: PageHeaderProps) {
  const headingRef = useRef<HTMLHeadingElement>(null);

  // Keyed on the title, not the location: re-activating the current section
  // leaves focus on the link the user activated.
  useEffect(() => {
    headingRef.current?.focus();
  }, [title]);

  return (
    <div className="grid grid-cols-[minmax(0,1fr)_auto] items-end gap-x-4">
      <h1
        ref={headingRef}
        tabIndex={-1}
        className="col-start-1 row-start-1 min-w-0 break-words text-title font-bold text-ink focus:outline-none"
      >
        {title}
      </h1>
      {description && <p className="col-start-1 row-start-2 mt-1 text-sm text-muted">{description}</p>}
      {actions && (
        <div className="col-start-2 row-span-2 row-start-1 flex items-center justify-end gap-2 self-end">
          {actions}
        </div>
      )}
    </div>
  );
}
