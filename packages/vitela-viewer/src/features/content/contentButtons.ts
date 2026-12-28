// What the buttons and the handles over the selected content, and those of the
// panel, do in the "Edit content" mode: what their containers do, once what is
// still typed or picked for the selection has gone in (`useFieldsFirst`). Pure
// wiring: which of them waits for what.

import type { PageRect } from '@vitela/core';
import { resizedAs } from './itemFrame';
import type { SystemTextWrite } from './systemClipboard';
import type { ContentClipboard } from './useContentClipboard';
import type { ContentCrop } from './useContentCrop';
import type { ContentDuplicate } from './useContentDuplicate';
import type { Press } from './useFieldsFirst';
import type { ImageEditing } from './useImageEditing';
import type { ParagraphEditing } from './useParagraphEditing';
import type { PathEditing } from './usePathEditing';
import type { TextLookEditing } from './useTextLook';
import type { TextRunEditing } from './useTextRunEditing';

/** The containers whose buttons wait. */
export interface ContentParts {
  readonly textRuns: TextRunEditing;
  readonly paragraphs: ParagraphEditing;
  readonly images: ImageEditing;
  readonly paths: PathEditing;
  readonly clipboard: ContentClipboard;
  readonly duplicate: ContentDuplicate;
  readonly textLook: TextLookEditing;
  readonly crop: ContentCrop;
}

/** Does `act` with the containers as they are once `isReady` says it may be done. */
type After = (act: Act, isReady: Press<ContentParts>['isReady'], more?: Pick<Press<ContentParts>, 'joins' | 'begin' | 'letGo'>) => void;
type Act = Press<ContentParts>['act'];

/** `parts` with their buttons made to wait: `after` for all the fields, `afterPlace` for the place and the size alone, as the text's look takes its own. `sayLeft` says that the line left its paragraph. */
export function contentButtons(after: After, afterPlace: After, parts: ContentParts, focusPages: () => void, sayLeft: () => void) {
  const { textRuns, paragraphs, images, paths, clipboard, duplicate, textLook, crop } = parts;
  const startCrop = () => after(({ crop }) => crop.start(), ({ crop: { view } }) => view !== null && (!view.off || view.why !== null));
  const { whole } = textLook;
  const ofLook = (act: (look: TextLookEditing) => void) =>
    // Moved, a line may have left the paragraph this is for: it is not for the line alone.
    afterPlace(({ textLook }) => {
      if (!whole || textLook.whole) return act(textLook);
      sayLeft();
      return false;
    }, ({ textLook }) => textLook.told, { joins: true });
  const isTextFree = ({ textRuns }: ContentParts) => !textRuns.busy;
  const toClipboard = (way: 'copy' | 'cut') => () => {
    // Held, it is no longer the user's press by the time it is done, and Safari refuses a write begun then.
    let system: SystemTextWrite | undefined;
    after(({ clipboard }) => clipboard[way](system), ({ clipboard }) => clipboard.canCopy, {
      begin: () => {
        system = clipboard.beginText();
      },
      letGo: () => system?.reject(new Error('The copy was let go.')),
    });
  };
  return {
    textRuns: {
      ...textRuns,
      open: () => after(({ textRuns }) => textRuns.open(), isTextFree),
      toggle: (face: Parameters<ContentParts['textRuns']['toggle']>[0]) => after(({ textRuns }) => textRuns.toggle(face), ({ textRuns }) => !textRuns.busy && textRuns.lookRead),
      remove: () => after(({ textRuns }) => textRuns.remove(), isTextFree),
    },
    paragraphs: { ...paragraphs, open: () => after(({ paragraphs }) => paragraphs.open(), ({ paragraphs }) => paragraphs.paragraphRead) },
    images: {
      ...images,
      resize: (rect: PageRect) => {
        const was = images.image?.rect;
        if (was) after(({ images }) => images.image && images.resize(resizedAs(was, rect, images.image.rect)), ({ images }) => !images.busy);
      },
      remove: () => after(({ images }) => images.remove(), ({ images }) => !images.busy),
      replace: (open: () => void) => after(({ images }) => images.replace(open), ({ images }) => !images.busy && (images.replaceable || images.replaceRefusal !== null)),
    },
    paths: {
      ...paths,
      resize: (rect: PageRect) => {
        const was = paths.path?.rect;
        if (was) after(({ paths }) => paths.path && paths.resize(resizedAs(was, rect, paths.path.rect)), ({ paths }) => !paths.busy);
      },
      remove: () => after(({ paths }) => paths.remove(), ({ paths }) => !paths.busy),
    },
    clipboard: {
      ...clipboard,
      copy: toClipboard('copy'),
      cut: toClipboard('cut'),
      paste: () => after(({ clipboard }) => clipboard.paste(), ({ clipboard }) => clipboard.canPaste),
    },
    duplicate: { ...duplicate, duplicateByButton: () => after(({ duplicate }) => duplicate.duplicateByButton(), ({ duplicate }) => duplicate.canDuplicate) },
    textLook: {
      ...textLook,
      step: (...step: Parameters<ContentParts['textLook']['step']>) => ofLook((look) => look.step(...step)),
      align: (...to: Parameters<ContentParts['textLook']['align']>) => ofLook((look) => look.align(...to)),
      choose: (...color: Parameters<ContentParts['textLook']['choose']>) => ofLook((look) => look.choose(...color)),
    },
    crop: {
      ...crop,
      start: startCrop,
      beside: {
        ...crop.beside,
        start: () => {
          startCrop();
          focusPages();
        },
      },
    },
  };
}
