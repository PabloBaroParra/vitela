import { afterEach, describe, expect, it, vi } from 'vitest';
import { watchDialogs } from './dialogs';

const changes = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  document.body.replaceChildren();
});

describe('watchDialogs', () => {
  it('says whether a modal dialog is open on the page', () => {
    const dialogs = watchDialogs(document);
    expect(dialogs.open()).toBe(false);
    const dialog = document.createElement('dialog');
    dialog.setAttribute('open', '');
    document.body.append(dialog);
    expect(dialogs.open()).toBe(true);
  });

  it('tells a listener when a dialog opens and when it closes', async () => {
    const dialogs = watchDialogs(document);
    const listener = vi.fn();
    const stop = dialogs.subscribe(listener);
    const dialog = document.createElement('dialog');
    document.body.append(dialog);
    await changes();
    listener.mockClear();

    dialog.setAttribute('open', '');
    await changes();
    expect(listener).toHaveBeenCalled();
    listener.mockClear();

    dialog.remove();
    await changes();
    expect(listener).toHaveBeenCalled();
    listener.mockClear();

    stop();
    document.body.append(dialog);
    await changes();
    expect(listener).not.toHaveBeenCalled();
  });

  it('counts an aria-modal element as a dialog', async () => {
    const dialogs = watchDialogs(document);
    const listener = vi.fn();
    dialogs.subscribe(listener);
    const modal = document.createElement('div');
    document.body.append(modal);
    modal.setAttribute('aria-modal', 'true');
    await changes();
    expect(listener).toHaveBeenCalled();
    expect(dialogs.open()).toBe(true);
  });
});
