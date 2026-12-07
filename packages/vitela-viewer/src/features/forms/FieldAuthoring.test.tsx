import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { FormField } from '@vitela/core';
import { NAME } from '../../test/formFields';
import type { FieldAuthoringProps } from './FieldAuthoring';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { FormsPanel } from './FormsPanel';
import type { ArmedField } from './useFormAuthoring';

afterEach(cleanup);

const PLACED: FormField = { ...NAME, id: 9, name: 'Text_1', existing: false, value: '', maxLength: null };

function authoringProps(overrides: Partial<FieldAuthoringProps> = {}): FieldAuthoringProps {
  return {
    refusal: null,
    allowed: true,
    armed: null,
    name: '',
    setName: vi.fn(),
    placeError: null,
    errors: new Map(),
    arm: vi.fn(),
    armMove: vi.fn(),
    disarm: vi.fn(),
    resize: vi.fn(async () => true),
    rename: vi.fn(async () => true),
    remove: vi.fn(async () => true),
    ...overrides,
  };
}

function panel(authoring: FieldAuthoringProps, fields: readonly FormField[] = [NAME, PLACED]) {
  const onClose = vi.fn();
  const onFocusField = vi.fn();
  const view = render(
    <FormsPanel
      id="forms"
      state={{ status: 'ready', fields }}
      allowed
      errors={new Map()}
      onFill={vi.fn(async () => true)}
      onFocusField={onFocusField}
      onBlurField={vi.fn()}
      onRetry={vi.fn()}
      onClose={onClose}
      authoring={authoring}
    />,
  );
  return { ...view, onClose, onFocusField };
}

describe('FormsPanel authoring', () => {
  it('offers a name and the four kinds, and arms the one chosen', () => {
    const authoring = authoringProps();
    const { getByRole, getByLabelText } = panel(authoring, []);
    expect(getByRole('region', { name: 'Add field' })).toBeTruthy();
    fireEvent.change(getByLabelText('New field name (optional)'), { target: { value: 'Signatory' } });
    expect(authoring.setName).toHaveBeenCalledWith('Signatory');
    const kinds = getByRole('group', { name: 'Field kind' });
    expect([...kinds.querySelectorAll('button')].map((button) => button.textContent)).toEqual([
      'Text field',
      'Checkbox',
      'Radio group',
      'Dropdown',
    ]);
    fireEvent.click(getByRole('button', { name: 'Radio group' }));
    expect(authoring.arm).toHaveBeenCalledWith('radio');
  });

  it('shows the armed kind pressed with how to place it, and Escape lets it go before closing', () => {
    const armed: ArmedField = { mode: 'place', kind: 'dropdown' };
    const authoring = authoringProps({ armed });
    const { getByRole, getByText, onClose } = panel(authoring);
    expect(getByRole('button', { name: 'Dropdown' }).getAttribute('aria-pressed')).toBe('true');
    expect(getByText('Click a page to place the dropdown. Escape cancels.')).toBeTruthy();
    fireEvent.keyDown(getByRole('complementary', { name: 'Form fields' }), { key: 'Escape' });
    expect(authoring.disarm).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("says why the document refuses authoring, in the core's words, and offers nothing", () => {
    const authoring = authoringProps({ refusal: 'this document does not permit creating or modifying its form fields', allowed: false });
    const { getByText, queryByRole } = panel(authoring);
    expect(getByText('Fields cannot be added or changed: this document does not permit creating or modifying its form fields.')).toBeTruthy();
    expect(queryByRole('group', { name: 'Field kind' })).toBeNull();
    expect(queryByRole('group', { name: 'Edit Text_1' })).toBeNull();
  });

  it('gives only a field placed this session its name, size, Move and Delete', () => {
    const { getByRole, queryByRole } = panel(authoringProps());
    expect(getByRole('group', { name: 'Edit Text_1' })).toBeTruthy();
    expect(queryByRole('group', { name: 'Edit full_name' })).toBeNull();
  });

  it('renames when the name is left, resizes both sides together, and arms Move and Delete', async () => {
    const authoring = authoringProps();
    const { getByRole, getByLabelText, onFocusField } = panel(authoring);
    const group = getByRole('group', { name: 'Edit Text_1' });
    const name = getByLabelText('Name') as HTMLInputElement;
    expect(name.value).toBe('Text_1');
    fireEvent.focus(name);
    expect(onFocusField).toHaveBeenCalledWith(PLACED, PLACED.rect);
    fireEvent.change(name, { target: { value: 'Signatory' } });
    await act(async () => {
      fireEvent.blur(name);
    });
    expect(authoring.rename).toHaveBeenCalledWith(PLACED, 'Signatory');

    const width = getByLabelText('Width (pt)') as HTMLInputElement;
    const height = getByLabelText('Height (pt)') as HTMLInputElement;
    expect([width.value, height.value]).toEqual(['200', '20']);
    fireEvent.change(width, { target: { value: '240' } });
    fireEvent.change(height, { target: { value: '30.5' } });
    await act(async () => {
      fireEvent.click(getByRole('button', { name: 'Resize' }));
    });
    expect(authoring.resize).toHaveBeenCalledWith(PLACED, { width: 240, height: 30.5 });

    fireEvent.click(getByRole('button', { name: 'Move' }));
    expect(authoring.armMove).toHaveBeenCalledWith(PLACED);
    fireEvent.click(getByRole('button', { name: 'Delete' }));
    expect(authoring.remove).toHaveBeenCalledWith(PLACED);
    expect(group).toBeTruthy();
  });

  it('refuses a size that is not two positive numbers without asking the core', () => {
    const authoring = authoringProps();
    const { getByRole, getByLabelText } = panel(authoring);
    fireEvent.change(getByLabelText('Width (pt)'), { target: { value: '0' } });
    fireEvent.click(getByRole('button', { name: 'Resize' }));
    expect(getByRole('alert').textContent).toBe('Enter a width and a height in points, both greater than 0.');
    expect(authoring.resize).not.toHaveBeenCalled();
  });

  it("shows the core's refusal next to the field, and how to move it while Move is armed", () => {
    const authoring = authoringProps({
      armed: { mode: 'move', fieldId: 9, pageIndex: 0 },
      errors: new Map([[9, 'invalid field value: "plan" is already used by another field']]),
    });
    const { getByRole, getByText, getByLabelText } = panel(authoring);
    expect(getByRole('button', { name: 'Move' }).getAttribute('aria-pressed')).toBe('true');
    expect(getByText("Click page 1 where the field's top-left corner goes. Escape cancels.")).toBeTruthy();
    expect(getByRole('alert').textContent).toMatch(/already used/);
    expect(getByLabelText('Name').getAttribute('aria-invalid')).toBe('true');
  });
});

describe('FormsPanel authoring in Spanish', () => {
  it('says Add field, the kinds and how to place and move them in Spanish', () => {
    const authoring = authoringProps({ armed: { mode: 'place', kind: 'checkbox' } });
    const { getByRole, getByText, getByLabelText } = render(
      <LocaleProvider locale="es">
        <FormsPanel
          id="forms"
          state={{ status: 'ready', fields: [PLACED] }}
          allowed
          errors={new Map()}
          onFill={vi.fn(async () => true)}
          onFocusField={vi.fn()}
          onBlurField={vi.fn()}
          onRetry={vi.fn()}
          onClose={vi.fn()}
          authoring={authoring}
        />
      </LocaleProvider>,
    );
    expect(getByRole('region', { name: 'Añadir campo' })).toBeTruthy();
    expect(getByLabelText('Nombre del nuevo campo (opcional)')).toBeTruthy();
    const kinds = getByRole('group', { name: 'Tipo de campo' });
    expect([...kinds.querySelectorAll('button')].map((button) => button.textContent)).toEqual([
      'Campo de texto',
      'Casilla de verificación',
      'Grupo de opciones',
      'Lista desplegable',
    ]);
    expect(getByText('Haz clic en una página para colocar la casilla de verificación. Esc cancela.')).toBeTruthy();
    const controls = getByRole('group', { name: 'Editar Text_1' });
    expect(controls.textContent).toContain('Ancho (pt)');
    expect(getByRole('button', { name: 'Mover' })).toBeTruthy();
    expect(getByRole('button', { name: 'Eliminar' })).toBeTruthy();
    expect(getByRole('button', { name: 'Redimensionar' })).toBeTruthy();
  });
});
