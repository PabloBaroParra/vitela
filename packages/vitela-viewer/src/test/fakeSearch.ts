// A search for tests that draw its controls without an engine.

import { IDLE } from '../features/search/searchState';
import type { Search } from '../features/search/useSearch';

export function fakeSearch(overrides: Partial<Search> = {}): Search {
  const nothing = () => {};
  return {
    state: IDLE,
    typed: '',
    type: nothing,
    matchCase: false,
    changeMatchCase: nothing,
    submit: nothing,
    start: nothing,
    next: nothing,
    previous: nothing,
    leave: nothing,
    clear: nothing,
    ...overrides,
  };
}
