import { act, cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { useRecentColors, type RecentColors } from '../annotations/recentColors';
import { useSessionSignature } from '../annotations/signatureStore';
import { useAnnotationVisibility, type AnnotationVisibility } from '../annotations/visibilityStore';
import { useSessionClip, type ClipStore } from '../content/clipStore';
import type { SignatureStore } from '../annotations/signatureStore';
import { EditorSession } from './EditorSession';

afterEach(cleanup);

describe('EditorSession', () => {
  it('gives every editor inside one clip and one last signature', () => {
    const seen: { clips: ClipStore; signatures: SignatureStore }[] = [];
    function Editor({ index }: { readonly index: number }) {
      seen[index] = { clips: useSessionClip(), signatures: useSessionSignature() };
      return null;
    }
    render(
      <EditorSession>
        <Editor index={0} />
        <Editor index={1} />
      </EditorSession>,
    );
    const clip = { pdf: new Uint8Array([1]), from: 0 } as unknown as NonNullable<ClipStore['clip']>;
    act(() => seen[0]!.clips.keep(clip));
    act(() => seen[0]!.signatures.keep(new Uint8Array([2])));
    expect(seen[1]!.clips.clip).toBe(clip);
    expect(seen[1]!.signatures.signature).toEqual(new Uint8Array([2]));
  });

  it('shows or hides annotations in every editor inside', () => {
    const seen: AnnotationVisibility[] = [];
    function Editor({ index }: { readonly index: number }) {
      seen[index] = useAnnotationVisibility();
      return null;
    }
    render(
      <>
        <EditorSession>
          <Editor index={0} />
          <Editor index={1} />
        </EditorSession>
        <Editor index={2} />
      </>,
    );
    act(() => seen[0]!.setShown(false));
    expect(seen.map(({ shown }) => shown)).toEqual([false, false, true]);
  });

  it('offers a colour chosen in one editor in every editor inside', () => {
    const seen: RecentColors[] = [];
    function Editor({ index }: { readonly index: number }) {
      seen[index] = useRecentColors();
      return null;
    }
    render(
      <>
        <EditorSession>
          <Editor index={0} />
          <Editor index={1} />
        </EditorSession>
        <Editor index={2} />
      </>,
    );
    const teal = { r: 18, g: 171, b: 52 };
    act(() => seen[0]!.remember(teal));
    expect(seen.map(({ colors }) => colors)).toEqual([[teal], [teal], []]);
  });

  it('leaves editors outside it a session each', () => {
    const seen: ClipStore[] = [];
    function Editor({ index }: { readonly index: number }) {
      seen[index] = useSessionClip();
      return null;
    }
    render(
      <>
        <Editor index={0} />
        <Editor index={1} />
      </>,
    );
    act(() => seen[0]!.keep({} as NonNullable<ClipStore['clip']>));
    expect(seen[1]!.clip).toBeNull();
  });
});
