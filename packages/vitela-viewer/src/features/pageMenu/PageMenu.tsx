// A page's right-click menu: Linux's page section, in its order (its "Insert
// blank page" submenu is two entries here), then the way to Organize. What is
// not possible now is listed but off, with the reason. Presentational.

import type { RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { ContextMenu } from '../../ui/ContextMenu';
import type { Anchor } from '../../ui/menuPlacement';
import type { PageRun } from '../organize/selection';
import type { PageSteps } from './usePageSteps';

/** The ways out of the viewer; each entry shows only with its own. */
export interface PageMenuDoors {
  /** Extract: `busy` while it, or Split, is already open. */
  readonly pageTools?: { readonly busy: boolean; readonly extract: (pages: PageRun) => void };
  readonly onOrganize?: () => void;
}

interface PageMenuProps extends PageMenuDoors {
  /** Where it was opened, in the viewport. */
  readonly anchor: Anchor;
  /** The scrolling pages. */
  readonly over: RefObject<Element | null>;
  /** The page, from 1, and its id. */
  readonly page: number;
  readonly pageId: number;
  readonly pageCount: number;
  /** Whether the document lets its pages be changed. */
  readonly allowed: boolean;
  readonly steps: PageSteps;
  readonly onReturnFocus: () => void;
  readonly onClose: () => void;
}

export function PageMenu({ anchor, over, page, pageId, pageCount, allowed, steps, pageTools, onOrganize, onReturnFocus, onClose }: PageMenuProps) {
  const t = useT();
  const refusal = allowed ? undefined : t('organize.blocked');
  const step = (label: string, onSelect: () => void, reason = refusal) => ({ label, onSelect, disabled: reason !== undefined, description: reason });
  return (
    <ContextMenu
      label={t('pageMenu.label', { page })}
      tools={[
        step(t('pageMenu.insertBefore'), () => steps.insertBlank(pageId, 'before')),
        step(t('pageMenu.insertAfter'), () => steps.insertBlank(pageId, 'after')),
        step(t('pageMenu.duplicate'), () => steps.duplicate(pageId)),
        // Not an edit: its dialog says why a document refuses.
        ...(pageTools
          ? [{ label: t('pageMenu.extract'), disabled: pageTools.busy, onSelect: () => steps.extract(pageId, pageTools.extract) }]
          : []),
        step(t('pageMenu.rotateLeft'), () => steps.rotate(pageId, -90)),
        step(t('pageMenu.rotateRight'), () => steps.rotate(pageId, 90)),
        step(t('pageMenu.delete'), () => steps.remove(pageId), refusal ?? (pageCount <= 1 ? t('pageMenu.lastPage') : undefined)),
        ...(onOrganize ? [{ label: t('pageMenu.organize'), startsGroup: true, onSelect: onOrganize }] : []),
      ]}
      anchor={anchor}
      over={over}
      onReturnFocus={onReturnFocus}
      onClose={onClose}
    />
  );
}
