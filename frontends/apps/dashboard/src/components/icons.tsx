import type { ReactNode, SVGProps } from "react";

/**
 * The dashboard's icons, and the only icons it draws: Feather
 * (feathericons.com, `feather-icons` 4.29.2, MIT). A 24 unit grid, a 2 unit
 * stroke, round caps and joins, no fill, in `currentColor`. Each icon is the
 * markup Feather publishes for it, copied here once: a new icon is a new
 * entry copied from Feather, never from another set (`cargo xtask
 * verify-icons` fails on another icon package and on an `<svg` outside this
 * file).
 */
type IconProps = Omit<SVGProps<SVGSVGElement>, "children"> & {
  size?: number;
};

function Feather({
  size = 24,
  children,
  ...rest
}: IconProps & { children: ReactNode }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2}
      strokeLinecap="round"
      strokeLinejoin="round"
      {...rest}
    >
      {children}
    </svg>
  );
}

/** Feather `arrow-left`. */
export function ArrowLeft(props: IconProps) {
  return (
    <Feather {...props}>
      <line x1="19" y1="12" x2="5" y2="12" />
      <polyline points="12 19 5 12 12 5" />
    </Feather>
  );
}

/** Feather `check`. */
export function Check(props: IconProps) {
  return (
    <Feather {...props}>
      <polyline points="20 6 9 17 4 12" />
    </Feather>
  );
}

/** Feather `chevron-left`. */
export function ChevronLeft(props: IconProps) {
  return (
    <Feather {...props}>
      <polyline points="15 18 9 12 15 6" />
    </Feather>
  );
}

/** Feather `chevron-right`. */
export function ChevronRight(props: IconProps) {
  return (
    <Feather {...props}>
      <polyline points="9 18 15 12 9 6" />
    </Feather>
  );
}

/** Feather `log-out`. */
export function LogOut(props: IconProps) {
  return (
    <Feather {...props}>
      <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
      <polyline points="16 17 21 12 16 7" />
      <line x1="21" y1="12" x2="9" y2="12" />
    </Feather>
  );
}

/** Feather `moon`. */
export function Moon(props: IconProps) {
  return (
    <Feather {...props}>
      <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
    </Feather>
  );
}

/** Feather `sun`. */
export function Sun(props: IconProps) {
  return (
    <Feather {...props}>
      <circle cx="12" cy="12" r="5" />
      <line x1="12" y1="1" x2="12" y2="3" />
      <line x1="12" y1="21" x2="12" y2="23" />
      <line x1="4.22" y1="4.22" x2="5.64" y2="5.64" />
      <line x1="18.36" y1="18.36" x2="19.78" y2="19.78" />
      <line x1="1" y1="12" x2="3" y2="12" />
      <line x1="21" y1="12" x2="23" y2="12" />
      <line x1="4.22" y1="19.78" x2="5.64" y2="18.36" />
      <line x1="18.36" y1="5.64" x2="19.78" y2="4.22" />
    </Feather>
  );
}
