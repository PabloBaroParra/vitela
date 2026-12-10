// A tool's icon on a tinted tile: the shared shell icon (assets/icons), in
// the tool's tint. `tone` picks the hue (`--tone-<tone>-*`).

import { Icon, type IconName } from '@vitela/viewer';

interface ToolIconProps {
  readonly icon: IconName;
  readonly tone: string;
  readonly size?: 'md' | 'lg';
}

export function ToolIcon({ icon, tone, size = 'md' }: ToolIconProps) {
  return (
    <span className={`tool-icon tool-icon--${size} tone-${tone}`} aria-hidden="true">
      <Icon name={icon} size={size === 'lg' ? 32 : 22} />
    </span>
  );
}
