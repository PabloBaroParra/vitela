// Where the last drawn signature lives (T-269): on the session, like the
// content clipboard (`clipStore`), so "Use last signature" still offers it
// after the viewer remounts or another PDF is opened. In memory only: the app
// keeps no user data on disk, and a signature least of all — it goes when the
// tab does. The workspace holds it above its viewers; a viewer mounted
// without one keeps its own.

import { createContext, useContext, useMemo, useState } from 'react';

export interface SignatureStore {
  /** The last signature drawn this session, as the PNG its stamp was made from; `null` before the first. */
  readonly signature: Uint8Array | null;
  readonly keep: (png: Uint8Array) => void;
}

/** The session's signature store, provided by the workspace. */
export const SignatureContext = createContext<SignatureStore | null>(null);

/** A signature store of the caller's own. */
export function useSignatureStore(): SignatureStore {
  const [signature, keep] = useState<Uint8Array | null>(null);
  return useMemo(() => ({ signature, keep }), [signature]);
}

/** The session's signature store, or one of the viewer's own outside a workspace. */
export function useSessionSignature(): SignatureStore {
  const shared = useContext(SignatureContext);
  const own = useSignatureStore();
  return shared ?? own;
}
