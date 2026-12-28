import { describe, expect, it } from 'vitest';
import { parseAngle, shownAngle } from './turnAngle';

describe('shownAngle', () => {
  // The Linux shell's table: one way of writing each angle, to two decimals.
  it.each([
    [0, '0'],
    [-0.001, '0'],
    [359.999, '0'],
    [30, '30'],
    [100, '100'],
    [-12.5, '-12.5'],
    [0.125, '0.13'],
    [180, '180'],
    [-180, '180'],
    [-179.999, '180'],
    [180.004, '180'],
    [270, '-90'],
    [-725, '-5'],
  ])('writes %d as %s', (degrees, text) => {
    expect(shownAngle(degrees, 'en')).toBe(text);
  });

  it('writes the reader’s decimal sign', () => {
    expect(shownAngle(-12.5, 'es')).toBe('-12,5');
  });
});

describe('parseAngle', () => {
  it.each([
    ['30', 30],
    [' -12,5 ', -12.5],
    ['−12.5', -12.5],
    ['+45°', 45],
    ['7.25 °', 7.25],
    ['.5', 0.5],
    ['5,', 5],
    ['-725', -725],
  ])('reads %j', (text, degrees) => {
    expect(parseAngle(text)).toBe(degrees);
  });

  it.each(['', '-', '°', '.', 'abc', '1,000.5', '1.000.5', '1 2', '30°°', '1e3', 'Infinity', '9'.repeat(400)])('is none for %j', (text) => {
    expect(parseAngle(text)).toBeNull();
  });
});
