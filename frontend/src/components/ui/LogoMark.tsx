import { useId } from "react";

/**
 * The Rentierio mark: a rounded-corner diamond with a blue gradient and a
 * centered "R", matching the GitHub organization's avatar. Kept as a
 * component (not an <img>) so it stays crisp at any size and needs no
 * extra network request; `public/favicon.svg` is a static duplicate for
 * the browser tab icon, which can't reference a React component.
 */
export function LogoMark({ className }: { className?: string }) {
  const gradientId = useId();

  return (
    <svg viewBox="0 0 64 64" className={className} aria-hidden="true">
      <defs>
        <linearGradient id={gradientId} x1="0%" y1="0%" x2="100%" y2="100%">
          <stop offset="0%" stopColor="#60a5fa" />
          <stop offset="100%" stopColor="#1d4ed8" />
        </linearGradient>
      </defs>
      <rect
        x="14"
        y="14"
        width="36"
        height="36"
        rx="8"
        fill={`url(#${gradientId})`}
        transform="rotate(45 32 32)"
      />
      <text
        x="32"
        y="33"
        textAnchor="middle"
        dominantBaseline="middle"
        fontFamily="system-ui, sans-serif"
        fontWeight="700"
        fontSize="26"
        fill="#ffffff"
      >
        R
      </text>
    </svg>
  );
}
