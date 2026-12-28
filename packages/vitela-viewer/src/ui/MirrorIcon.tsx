/**
 * Two halves facing each other over a line: side by side, or one over the
 * other. The web's own: the shared shell icons have none for it.
 */
export function MirrorIcon({ way }: { readonly way: 'horizontal' | 'vertical' }) {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <g transform={way === 'horizontal' ? undefined : 'matrix(0 1 1 0 0 0)'}>
        <path d="M12 3.5v3M12 10.5v3M12 17.5v3" />
        <path d="M8.5 6.5v11H3z" fill="currentColor" />
        <path d="M15.5 6.5v11H21z" />
      </g>
    </svg>
  );
}
