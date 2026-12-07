// Switches between the screens of the open document. Presentational: a group
// of toggle buttons, the current one pressed.

import { useT } from '../i18n/LocaleContext';

interface ViewSwitchProps<View extends string> {
  readonly views: readonly { readonly value: View; readonly label: string }[];
  readonly current: View;
  readonly onChange: (view: View) => void;
  /** The group's accessible name. */
  readonly label?: string;
}

export function ViewSwitch<View extends string>({ views, current, onChange, label }: ViewSwitchProps<View>) {
  const t = useT();
  return (
    <div className="view-switch" role="group" aria-label={label ?? t('ui.screen')}>
      {views.map(({ value, label }) => (
        <button key={value} type="button" aria-pressed={value === current} onClick={() => onChange(value)}>
          {label}
        </button>
      ))}
    </div>
  );
}
