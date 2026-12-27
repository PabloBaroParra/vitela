import { describe, expect, it } from 'vitest';
import { pageSizeMm } from './pageSize';

describe('pageSizeMm', () => {
  it.each([
    ['A4', 595.276, 841.89, 210, 297],
    ['Letter', 612, 792, 216, 279],
    ['A4 on its side', 841.89, 595.276, 297, 210],
  ])('gives %s in whole millimetres', (_name, widthPt, heightPt, width, height) => {
    expect(pageSizeMm({ widthPt, heightPt })).toEqual({ width, height });
  });
});
