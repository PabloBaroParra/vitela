import { renderHook } from '@testing-library/react';
import { expect, it } from 'vitest';
import { useOutlivingSteps } from './outlivingSteps';

it('makes a save wait for the pastes of the document on screen only', async () => {
  let settled: () => Promise<unknown> = async () => {};
  const waitForEdits = (each: () => Promise<unknown>) => {
    settled = each;
    return () => {};
  };
  const { result, rerender } = renderHook(({ handle }) => useOutlivingSteps(waitForEdits, handle, () => null), { initialProps: { handle: 1 } });
  let land: () => void = () => {};
  result.current.add(1, new Promise((resolve) => (land = () => resolve(null))));
  let saved = 0;
  void settled().then(() => saved++);
  await new Promise((resolve) => setTimeout(resolve, 5));
  expect(saved).toBe(0);
  // Another document was opened: the first one's paste holds nothing up.
  rerender({ handle: 2 });
  await settled();
  land();
  await new Promise((resolve) => setTimeout(resolve, 5));
  expect(saved).toBe(1);
});
