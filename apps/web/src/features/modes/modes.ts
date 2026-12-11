// The mode bar's modes (the desktop shells' mode_bar.rs): Home, then the
// editor's modes. Each is a path, so a mode is a URL: Back and Forward step
// between modes, a reload or a shared link lands on the same one. The
// editor modes' paths are the tool routes of the same name (/edit,
// /annotate, /organize, /sign, /protect); the other tool routes land on the
// mode their tool lives in (tools.ts `mode`).

import { DEFAULT_MODE, isTextField, type EditorMode, type IconName } from '@vitela/viewer';
import type { en as homeMessages } from '../../i18n/messages/home';
import { splitLocale, localizePath } from '../locale/localePath';
import type { Route } from '../tools/route';

export type AppMode = 'home' | EditorMode;

type HomeKey = keyof typeof homeMessages;

export interface ModeEntry {
  readonly id: AppMode;
  readonly path: string;
  readonly icon: IconName;
  readonly label: Extract<HomeKey, `home.mode${string}`>;
}

/** Bar order, as on desktop. Alt+Shift+1 to 6 go to them in this order. */
export const MODES: readonly ModeEntry[] = [
  { id: 'home', path: '/', icon: 'home', label: 'home.modeHome' },
  { id: 'edit', path: '/edit', icon: 'edit', label: 'home.modeEdit' },
  { id: 'annotate', path: '/annotate', icon: 'annotate', label: 'home.modeAnnotate' },
  { id: 'organize', path: '/organize', icon: 'organize', label: 'home.modeOrganize' },
  { id: 'sign', path: '/sign', icon: 'sign', label: 'home.modeSign' },
  { id: 'protect', path: '/protect', icon: 'protect', label: 'home.modeProtect' },
];

export function pathOfMode(mode: AppMode): string {
  return MODES.find((entry) => entry.id === mode)!.path;
}

/** The mode a route shows: its tool's, or Home (the home page, and any path that is not the app's). */
export function modeOfRoute(route: Route): AppMode {
  return route.kind === 'tool' ? route.tool.mode : 'home';
}

/** Where a document opened on `path` lands: the home page's land on the editor's landing mode, in the page's fixed language if it has one. */
export function documentPath(path: string): string {
  const { locale, path: bare } = splitLocale(path);
  if (bare !== '/' && bare !== '' && bare !== '/index.html') return path;
  return locale === null ? pathOfMode(DEFAULT_MODE) : localizePath(pathOfMode(DEFAULT_MODE), locale);
}

/**
 * The mode a key goes to: Alt+Shift+1…6, in bar order. Read by `code`, so a
 * keyboard whose Shift+digit is a symbol still works; no browser takes the
 * chord for itself. Not in a text field: there the chord types a character
 * (Option+Shift+2 is € on a Mac).
 */
export function modeForKey(
  event: Pick<KeyboardEvent, 'code' | 'altKey' | 'shiftKey' | 'ctrlKey' | 'metaKey'> & { readonly target?: EventTarget | null },
): AppMode | null {
  if (!event.altKey || !event.shiftKey || event.ctrlKey || event.metaKey) return null;
  if (isTextField(event.target ?? null)) return null;
  const match = /^(?:Digit|Numpad)([1-6])$/.exec(event.code);
  return match ? MODES[Number(match[1]) - 1]!.id : null;
}
