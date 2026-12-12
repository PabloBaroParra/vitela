import { getConfig } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

describe('test setup', () => {
  it('gives findBy*/waitFor room for a loaded CI runner', () => {
    expect(getConfig().asyncUtilTimeout).toBe(5000);
  });
});
