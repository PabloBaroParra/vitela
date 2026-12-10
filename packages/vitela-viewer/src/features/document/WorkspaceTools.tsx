// The workspace's own tools in the tools panel, by mode: the ones that act
// on the whole document rather than on what is on a page (those are the
// viewer's). Presentational: each button says what it does, and whether it
// can now and why not. The button pressed is handed to `onTool` too, so the
// dialog it opens can give the focus back to it.

import { useId, type MouseEvent } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { Icon, type IconName } from '../../ui/Icon';
import type { ViewerMode } from '../viewer/DocumentViewer';

export interface WorkspaceTool {
  readonly id: string;
  readonly label: string;
  readonly icon?: IconName;
  readonly disabled?: boolean;
  /** Why it is off, said under it. */
  readonly description?: string;
  /** A tool that is a mode of its own: pressed while on. */
  readonly pressed?: boolean;
  readonly onSelect: () => void;
}

interface WorkspaceToolsProps {
  readonly mode: ViewerMode;
  readonly tools: readonly WorkspaceTool[];
  /** The button a tool was chosen with: where its dialog gives the focus back. */
  readonly onTrigger: (button: HTMLButtonElement) => void;
  /** Said under the tools (Edit's "click something on a page"). */
  readonly hint?: string;
}

export function WorkspaceTools({ mode, tools, onTrigger, hint }: WorkspaceToolsProps) {
  const t = useT();
  const base = useId();
  if (tools.length === 0) return null;
  return (
    <div className="workspace-tools" role="group" aria-label={t(GROUP_LABELS[mode])} data-mode={mode}>
      {tools.map((tool) => {
        const describedBy = tool.description ? `${base}-${tool.id}` : undefined;
        return (
          <div key={tool.id} className="workspace-tools__item">
            <button
              type="button"
              className="workspace-tools__button"
              data-tool={tool.id}
              aria-pressed={tool.pressed}
              // aria-disabled keeps a refused tool focusable, so its reason can be read.
              aria-disabled={tool.disabled || undefined}
              aria-describedby={describedBy}
              onClick={(event: MouseEvent<HTMLButtonElement>) => {
                if (tool.disabled) return;
                // Safari does not focus a clicked button: a dialog closing would give the focus to the page.
                event.currentTarget.focus({ preventScroll: true });
                onTrigger(event.currentTarget);
                tool.onSelect();
              }}
            >
              {tool.icon && <Icon name={tool.icon} />}
              <span>{tool.label}</span>
            </button>
            {tool.description && (
              <p id={describedBy} className="workspace-tools__why">
                {tool.description}
              </p>
            )}
          </div>
        );
      })}
      {hint && <p className="workspace-tools__hint">{hint}</p>}
    </div>
  );
}

const GROUP_LABELS = {
  edit: 'document.panelEdit',
  annotate: 'document.panelAnnotate',
  sign: 'document.panelSign',
  protect: 'document.panelProtect',
} as const satisfies Readonly<Record<ViewerMode, string>>;
