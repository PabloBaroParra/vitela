// The shell icons (assets/icons, shared with the Linux and Windows shells),
// drawn in the text colour around them: `currentColor` takes the place of the
// files' `#000000` tint token, so a CSS `color` tints them (the mode bar's
// per-tool tints, a checked button's accent). Decorative: the control they
// sit in carries the name.

import { createElement, type CSSProperties } from 'react';
import { ICONS, type IconName } from './icons.generated';

export type { IconName } from './icons.generated';

interface IconProps {
  readonly name: IconName;
  /** Edge in CSS px (default 18). */
  readonly size?: number;
  readonly className?: string;
  readonly style?: CSSProperties;
}

/** React's names for the SVG attributes the icon files use. */
function reactAttributes(attributes: Readonly<Record<string, string>>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [name, value] of Object.entries(attributes)) {
    out[name.replace(/-([a-z])/g, (_, letter: string) => letter.toUpperCase())] = value;
  }
  return out;
}

export function Icon({ name, size = 18, className, style }: IconProps) {
  const elements: readonly (readonly [string, Readonly<Record<string, string>>])[] = ICONS[name];
  return (
    <svg
      className={className ? `icon ${className}` : 'icon'}
      style={style}
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      data-icon={name}
    >
      {elements.map(([tag, attributes], index) => createElement(tag, { key: index, ...reactAttributes(attributes) }))}
    </svg>
  );
}
