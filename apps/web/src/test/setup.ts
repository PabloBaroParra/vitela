import { configure } from '@testing-library/react';

// findBy* and waitFor give up after 1 s by default. A shared CI runner under
// load has taken 1031 ms to open a recent file in App.test.tsx, failing a run
// that was not broken (#755, and the web-deploy run after it). A passing wait
// still returns as soon as its element appears; only a real failure waits
// the full 5 s.
configure({ asyncUtilTimeout: 5000 });
