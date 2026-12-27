// Where the lines of the selected paragraph are aligned and how far apart
// they are, in the card of the text's look (`TextLookControls`).
// Presentational.

import type { TextAlignment } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { TextAlignIcon } from '../../ui/TextAlignIcon';
import { PointsField } from './PointsField';
import type { LinesView, TextLookEditing } from './useTextLook';

const ALIGNMENTS = [
  ['left', 'content.alignLeft'],
  ['center', 'content.alignCenter'],
  ['right', 'content.alignRight'],
  ['justified', 'content.alignJustified'],
] as const satisfies readonly (readonly [TextAlignment, string])[];

interface LinesControlsProps {
  readonly view: LinesView;
  readonly editing: TextLookEditing;
  /** The id of what says why some of it may not be used. */
  readonly whyId: string | undefined;
}

export function LinesControls({ view, editing, whyId }: LinesControlsProps) {
  const t = useT();
  return (
    <>
      <div className="text-look__align">
        <span className="text-look__label">{t('content.alignment')}</span>
        <div className="text-look__align-buttons" role="group" aria-label={t('content.alignment')} aria-describedby={whyId}>
          {ALIGNMENTS.map(([alignment, name]) => (
            <button
              key={alignment}
              type="button"
              aria-label={t(name)}
              title={t(name)}
              aria-pressed={view.alignedAs.includes(alignment)}
              aria-disabled={view.canAlign[alignment] ? undefined : 'true'}
              onClick={() => editing.align(alignment)}
            >
              <TextAlignIcon alignment={alignment} />
            </button>
          ))}
        </div>
      </div>
      <PointsField
        className="text-look__spacing"
        view={view.spacing}
        caption={t('content.spacing')}
        name={t('content.spacingName')}
        less={t('content.spacingDown')}
        more={t('content.spacingUp')}
        onType={(text) => editing.type('leading', text)}
        onCommit={(entered) => editing.commitField('leading', entered)}
        onCancel={() => editing.cancelField('leading')}
        onStep={(by) => editing.step('leading', by)}
      />
    </>
  );
}
