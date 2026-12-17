import { CATALOG_BY_NAME } from "../lib/game-data";

interface OperatorAvatarProps {
  name: string;
  size?: "xs" | "sm" | "md" | "lg";
  className?: string;
}

const SIZE_CLASSES: Record<NonNullable<OperatorAvatarProps["size"]>, string> = {
  xs: "h-4 w-4 rounded-sm",
  sm: "h-6 w-6 rounded",
  md: "h-8 w-8 rounded",
  lg: "h-11 w-11 rounded-md",
};

const EXTRA_PORTRAITS: Record<string, string> = {
  管理员: "/images/operators/portrait_chr_0002_endminm.png",
};

export function OperatorAvatar({
  name,
  size = "sm",
  className = "",
}: OperatorAvatarProps) {
  const op = CATALOG_BY_NAME.get(name);
  const portrait = op?.portrait ?? EXTRA_PORTRAITS[name];
  const sz = SIZE_CLASSES[size];

  if (!portrait) {
    return (
      <span
        aria-hidden
        className={`inline-flex shrink-0 items-center justify-center bg-[var(--border)] text-[10px] font-semibold text-[var(--ink-muted)] ${sz} ${className}`}
      >
        {name.slice(0, 1)}
      </span>
    );
  }

  return (
    <img
      src={portrait}
      alt={name}
      className={`shrink-0 object-cover bg-[var(--surface-subtle)] ${sz} ${className}`}
      decoding="sync"
    />
  );
}
