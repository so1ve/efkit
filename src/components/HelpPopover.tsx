import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { HelpCircle } from "lucide-react";

interface HelpTipProps {
  title: string;
  children: React.ReactNode;
  ariaLabel?: string;
}

export function HelpTip({ title, children, ariaLabel }: HelpTipProps) {
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<React.CSSProperties | null>(null);
  const btnRef = useRef<HTMLButtonElement | null>(null);
  const popRef = useRef<HTMLDivElement | null>(null);

  const updatePos = () => {
    const el = btnRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const width = 280;
    const estimatedH = 180;
    const spaceBelow = window.innerHeight - rect.bottom;
    const openUp = spaceBelow < estimatedH && rect.top > spaceBelow;
    const left = Math.max(12, Math.min(rect.left - 12, window.innerWidth - width - 12));
    if (openUp) {
      setPos({
        position: "fixed",
        left,
        bottom: window.innerHeight - rect.top + 8,
        width,
        zIndex: 70,
      });
    } else {
      setPos({
        position: "fixed",
        left,
        top: rect.bottom + 8,
        width,
        zIndex: 70,
      });
    }
  };

  useLayoutEffect(() => {
    if (!open) return;
    updatePos();
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      const t = e.target as Node;
      if (
        btnRef.current &&
        !btnRef.current.contains(t) &&
        (!popRef.current || !popRef.current.contains(t))
      ) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    const onReposition = () => updatePos();
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    window.addEventListener("scroll", onReposition, true);
    window.addEventListener("resize", onReposition);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("scroll", onReposition, true);
      window.removeEventListener("resize", onReposition);
    };
  }, [open]);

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
            ? "text-[var(--ink)] bg-[var(--accent-bg)]"
            : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
        }`}
      >
        <HelpCircle className="h-3.5 w-3.5" />
      </button>

      {open &&
        pos &&
        createPortal(
          <div
            ref={popRef}
            role="dialog"
            aria-label={title}
            style={pos}
            onClick={(e) => e.stopPropagation()}
            className="rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-3 text-xs leading-relaxed text-[var(--ink-secondary)] shadow-xl"
          >
            <div className="mb-1.5 flex items-center gap-1.5 font-semibold text-[var(--ink)]">
              <span
                aria-hidden="true"
                className="h-3 w-1 shrink-0 rounded-xs bg-[var(--accent-bright)]"
              />
              <span>{title}</span>
            </div>
            <div className="space-y-1.5">{children}</div>
          </div>,
          document.body
        )}
    </>
  );
}
