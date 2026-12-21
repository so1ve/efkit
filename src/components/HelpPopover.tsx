import { useRef, useState } from "react";
import { HelpCircle } from "lucide-react";
import { ResponsivePopover } from "./FloatingOverlay";

interface HelpTipProps {
  title: string;
  children: React.ReactNode;
  ariaLabel?: string;
}

export function HelpTip({ title, children, ariaLabel }: HelpTipProps) {
  const [open, setOpen] = useState(false);
  const btnRef = useRef<HTMLButtonElement | null>(null);

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        aria-label={ariaLabel ?? `查看「${title}」说明`}
        aria-expanded={open}
        onClick={(e) => {
          e.stopPropagation();
          setOpen((v) => !v);
        }}
        className={`inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full transition-colors ${
          open
            ? "bg-[var(--accent-bg)] text-[var(--ink)]"
            : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
        }`}
      >
        <HelpCircle className="h-3.5 w-3.5" />
      </button>

      <ResponsivePopover
        open={open}
        title={title}
        anchorRef={btnRef}
        disableMobileSheet
        sideOffset={8}
        role="dialog"
        ariaLabel={title}
        onClose={() => setOpen(false)}
        panelClassName="w-[280px] p-3 text-xs leading-relaxed text-[var(--ink-secondary)]"
      >
        <div className="mb-1.5 font-semibold text-[var(--ink)]">{title}</div>
        <div className="space-y-1.5">{children}</div>
      </ResponsivePopover>
    </>
  );
}
