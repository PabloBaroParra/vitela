// The drawn signature in the viewer (T-269): what the signature pad's Use,
// "Use last signature" and Cancel do. Container logic only; whether the pad
// is open is the caller's (the workspace opens it from Tools), and every
// answer closes it (`onDone`).
//
// A signature is an image stamp: its PNG (`signaturePng`) goes in as a
// picked file through the Image tool's own path (`arm`, the drawing tools'
// `pickImage`), so the same checks, the same "latest choice wins" arming and
// the same placement (the core keeps the image's proportions) apply, and a
// click on a page stamps it. The PNG is kept on the session's store for
// "Use last signature".

import { useCallback, useState } from 'react';
import { signaturePng, type Stroke } from './signature';
import { useSessionSignature } from './signatureStore';

/** The pad's ink width, in pad pixels. */
export const SIGNATURE_STROKE_WIDTH = 8;

/** The name the signature's PNG goes in under. */
const SIGNATURE_FILE = 'signature.png';

export function useSignature(arm: (file: File) => void, onDone: () => void) {
  const { signature, keep } = useSessionSignature();
  const [busy, setBusy] = useState(false);

  const stamp = useCallback(
    (png: Uint8Array) => arm(new File([png as BlobPart], SIGNATURE_FILE, { type: 'image/png' })),
    [arm],
  );

  const accept = useCallback(
    async (strokes: readonly Stroke[]) => {
      setBusy(true);
      try {
        const png = await signaturePng(strokes, SIGNATURE_STROKE_WIDTH);
        if (!png) return;
        keep(png);
        stamp(png);
      } finally {
        setBusy(false);
        onDone();
      }
    },
    [keep, stamp, onDone],
  );

  const reuse = useCallback(() => {
    if (!signature) return;
    onDone();
    stamp(signature);
  }, [signature, stamp, onDone]);

  return { busy, hasLast: !!signature, accept, reuse, cancel: onDone };
}
