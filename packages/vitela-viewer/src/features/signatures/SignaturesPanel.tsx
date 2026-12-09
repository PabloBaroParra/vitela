// The digital signatures of the document (T-279): who signed, when, why and
// where, whether each signature still holds and whether its signer is
// trusted — each verdict as a symbol and words, never colour alone — and the
// user's trusted certificates below. Read-only as to the document: going to
// a signature's page, trusting a signer and managing the trust list are all
// it does. Presentational.

import { useId, type ChangeEvent } from 'react';
import type { DocumentSignature, SignatureStatus, SignerIdentity } from '@vitela/core';
import { useLocale, useT } from '../../i18n/LocaleContext';
import { focusing } from '../annotations/focusing';
import type { TrustFeedback, TrustListState } from './trustList';
import type { TrustedCertificate } from './trustStore';
import type { SignaturesState } from './useSignatures';

/** What the panel shows of the trust list and what it can do to it. */
export interface TrustListView {
  readonly state: TrustListState;
  /** What became of this panel's last change to the list. */
  readonly feedback: TrustFeedback;
  readonly busy: boolean;
  readonly onImport: (files: readonly File[]) => void;
  readonly onRemove: (id: string) => void;
  readonly onTrust: (der: Uint8Array) => void;
  readonly onRetry: () => void;
}

interface SignaturesPanelProps {
  readonly id: string;
  readonly state: SignaturesState;
  /** The signers were checked against the trust list, not against none while it loads. */
  readonly identityKnown: boolean;
  /** The session has edits the check did not see. */
  readonly pendingEdits: boolean;
  readonly trust: TrustListView;
  readonly onGo: (pageIndex: number) => void;
  readonly onRetry: () => void;
  readonly onClose: () => void;
}

export function SignaturesPanel({ id, state, identityKnown, pendingEdits, trust, onGo, onRetry, onClose }: SignaturesPanelProps) {
  const t = useT();
  return (
    <aside
      id={id}
      className="comments-panel signatures-panel"
      aria-label={t('signatures.panel')}
      tabIndex={-1}
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || event.defaultPrevented) return;
        event.preventDefault();
        onClose();
      }}
    >
      <div className="comments-panel__head">
        <h2 className="comments-panel__title">{t('signatures.panel')}</h2>
        <button type="button" aria-label={t('signatures.close')} onClick={onClose}>
          ×
        </button>
      </div>
      {state.status === 'loading' && (
        <p className="comments-panel__note" role="status">
          {t('signatures.loading')}
        </p>
      )}
      {state.status === 'failed' && (
        <div className="comments-panel__note">
          <p className="comments-panel__error" role="alert">
            {t('signatures.failed', { reason: state.message })}
          </p>
          <button type="button" onClick={focusing(onRetry)}>
            {t('signatures.retry')}
          </button>
        </div>
      )}
      {state.status === 'ready' && state.read.signatures.length === 0 && (
        <p className="comments-panel__note">{t('signatures.none')}</p>
      )}
      {state.status === 'ready' && state.read.signatures.length > 0 && (
        <>
          {pendingEdits && <p className="signatures-panel__pending">{t('signatures.pendingEdits')}</p>}
          <ul className="comments-panel__list">
            {state.read.signatures.map((signature, index) => (
              // Field names can be empty or repeated in a damaged file; the
              // order is the core's and fixed per answer.
              <SignatureRow
                key={`${index}:${signature.fieldName}`}
                signature={signature}
                identityKnown={identityKnown}
                trustFailed={trust.state.status === 'failed'}
                trustBusy={trust.busy}
                onGo={onGo}
                onTrust={trust.onTrust}
              />
            ))}
          </ul>
          <p className="signatures-panel__offline">{t('signatures.offline')}</p>
        </>
      )}
      <TrustedCertificates trust={trust} />
    </aside>
  );
}

interface SignatureRowProps {
  readonly signature: DocumentSignature;
  readonly identityKnown: boolean;
  /** The trust list could not be read: the signer was checked against none. */
  readonly trustFailed: boolean;
  readonly trustBusy: boolean;
  readonly onGo: (pageIndex: number) => void;
  readonly onTrust: (der: Uint8Array) => void;
}

const STATUS_SYMBOL: Record<SignatureStatus, string> = {
  valid: '✓',
  modifiedAfter: '!',
  invalid: '✕',
  unsupported: '?',
};

const IDENTITY_SYMBOL: Record<SignerIdentity, string> = {
  trusted: '✓',
  notTrusted: '–',
  expired: '!',
  signingTimeInFuture: '!',
  rejected: '✕',
  unknown: '?',
};

/** Shown for an intact signature's signer until the trust list is known. */
const CHECKING_SYMBOL = '…';
/** Shown for an intact signature's signer when the trust list could not be read. */
const UNCHECKED_SYMBOL = '?';

/** How the identity line reads: the core's verdict, or why there is none yet. */
function identityLine(signature: DocumentSignature, checking: boolean, unchecked: boolean) {
  if (checking) return { tone: 'checking', symbol: CHECKING_SYMBOL, key: 'signatures.identity.checking' } as const;
  if (unchecked) return { tone: 'unknown', symbol: UNCHECKED_SYMBOL, key: 'signatures.identity.trustListFailed' } as const;
  const { identity } = signature;
  // With no claimed signing time the core held the certificate against now.
  const key = identity === 'expired' && signature.signedAt === null ? 'signatures.identity.expiredNow' : (`signatures.identity.${identity}` as const);
  return { tone: identity, symbol: IDENTITY_SYMBOL[identity], key } as const;
}

function SignatureRow({ signature, identityKnown, trustFailed, trustBusy, onGo, onTrust }: SignatureRowProps) {
  const t = useT();
  const format = useDateFormat();
  const name = signature.signerName ?? t('signatures.unknownSigner');
  const { pageIndex, signerCertificate } = signature;
  const intact = signature.status === 'valid' || signature.status === 'modifiedAfter';
  const checking = intact && !identityKnown;
  // Checked against no certificate because the list could not be read: the
  // core's verdict would say "not trusted" of a signer the user may trust.
  const unchecked = intact && identityKnown && trustFailed;
  const canTrust = intact && identityKnown && !trustFailed && signature.identity === 'notTrusted' && signerCertificate !== null;
  const line = identityLine(signature, checking, unchecked);
  const details = (
    <>
      <span className="signature-row__signer">{name}</span>
      {signature.signedAt !== null && (
        <span className="comment-row__byline">{t('signatures.signedAt', { date: format(signature.signedAt) })}</span>
      )}
      {signature.signedAt !== null && signature.signedAtSource !== null && (
        <span className="comment-row__byline">{t(`signatures.signedAtSource.${signature.signedAtSource}`)}</span>
      )}
      {signature.reason && <span className="comment-row__byline">{t('signatures.reason', { reason: signature.reason })}</span>}
      {signature.location && (
        <span className="comment-row__byline">{t('signatures.location', { location: signature.location })}</span>
      )}
    </>
  );
  return (
    <li className="comment-row signature-row" data-status={signature.status} data-identity={signature.identity}>
      {pageIndex !== null ? (
        <button
          type="button"
          className="comment-row__go"
          aria-label={t('signatures.goLabel', { name, page: pageIndex + 1 })}
          onClick={focusing(() => onGo(pageIndex))}
        >
          {details}
        </button>
      ) : (
        <div className="comment-row__go">{details}</div>
      )}
      <p className="signature-row__verdict" data-tone={signature.status}>
        <span className="signature-row__symbol" aria-hidden="true">
          {STATUS_SYMBOL[signature.status]}
        </span>
        <span>{t(`signatures.status.${signature.status}`)}</span>
      </p>
      {signature.problem !== null && <p className="comment-row__byline">{t(`signatures.problem.${signature.problem}`)}</p>}
      {signature.unsupportedReason !== null && (
        <p className="comment-row__byline" lang="en">
          {signature.unsupportedReason}
        </p>
      )}
      <p className="signature-row__verdict" data-tone={line.tone}>
        <span className="signature-row__symbol" aria-hidden="true">
          {line.symbol}
        </span>
        <span>{t(line.key)}</span>
      </p>
      {!checking && !unchecked && signature.identityProblem !== null && (
        <p className="comment-row__byline">{t(`signatures.identityProblem.${signature.identityProblem}`)}</p>
      )}
      {canTrust && (
        <button
          type="button"
          className="comment-row__read"
          aria-disabled={trustBusy}
          onClick={focusing(() => {
            if (!trustBusy) onTrust(signerCertificate);
          })}
        >
          {t('signatures.trustSigner')}
        </button>
      )}
    </li>
  );
}

function TrustedCertificates({ trust }: { readonly trust: TrustListView }) {
  const t = useT();
  const format = useDateFormat();
  const inputId = useId();
  const { state, feedback } = trust;
  const pick = (event: ChangeEvent<HTMLInputElement>) => {
    const files = Array.from(event.currentTarget.files ?? []);
    event.currentTarget.value = '';
    if (files.length > 0) trust.onImport(files);
  };
  return (
    <section className="signatures-panel__trust" aria-labelledby={`${inputId}-title`}>
      <h3 id={`${inputId}-title`} className="comments-panel__page">
        {t('signatures.trustedTitle')}
      </h3>
      {state.status === 'loading' && <p className="comments-panel__note">{t('signatures.trustedLoading')}</p>}
      {state.status === 'failed' && (
        <div className="comments-panel__note">
          <p className="comments-panel__error" role="alert">
            {t('signatures.trustedFailed', { reason: state.message })}
          </p>
          <button type="button" onClick={focusing(trust.onRetry)}>
            {t('signatures.retry')}
          </button>
        </div>
      )}
      {state.status === 'ready' && state.certificates.length === 0 && (
        <p className="comments-panel__note">{t('signatures.trustedNone')}</p>
      )}
      {state.status === 'ready' && state.certificates.length > 0 && (
        <ul className="comments-panel__list">
          {state.certificates.map((certificate) => (
            <TrustedRow key={certificate.id} certificate={certificate} format={format} onRemove={trust.onRemove} busy={trust.busy} />
          ))}
        </ul>
      )}
      <TrustFeedbackNote feedback={feedback} />
      <label className="signatures-panel__import" htmlFor={inputId}>
        {t('signatures.import')}
      </label>
      <input
        id={inputId}
        type="file"
        multiple
        accept=".cer,.crt,.pem,.der,application/pkix-cert,application/x-x509-ca-cert,application/x-pem-file"
        disabled={trust.busy}
        onChange={pick}
      />
    </section>
  );
}

function TrustFeedbackNote({ feedback }: { readonly feedback: TrustFeedback }) {
  const t = useT();
  const alerts: string[] = [];
  switch (feedback.kind) {
    case 'failed':
      alerts.push(t('signatures.trustChangeFailed', { reason: feedback.message }));
      break;
    case 'unreadableSigner':
      alerts.push(t('signatures.trustRejected'));
      break;
    case 'imported':
      if (feedback.refused.length > 0) alerts.push(t('signatures.importRejected', { names: feedback.refused.join(', ') }));
      if (feedback.partly.length > 0) alerts.push(t('signatures.importPartly', { names: feedback.partly.join(', ') }));
      break;
    case 'none':
      break;
  }
  return alerts.map((alert) => (
    <p key={alert} className="comments-panel__error" role="alert">
      {alert}
    </p>
  ));
}

interface TrustedRowProps {
  readonly certificate: TrustedCertificate;
  readonly format: (ms: number) => string;
  readonly busy: boolean;
  readonly onRemove: (id: string) => void;
}

function TrustedRow({ certificate, format, busy, onRemove }: TrustedRowProps) {
  const t = useT();
  const name = certificate.commonName ?? certificate.subject;
  return (
    <li className="comment-row trusted-row">
      <span className="signature-row__signer" title={certificate.subject}>
        {name}
      </span>
      <span className="comment-row__byline">{t('signatures.trustedExpires', { date: format(certificate.notAfter) })}</span>
      <button
        type="button"
        className="comment-row__read"
        aria-label={t('signatures.removeLabel', { name })}
        aria-disabled={busy}
        onClick={focusing(() => {
          if (!busy) onRemove(certificate.id);
        })}
      >
        {t('signatures.remove')}
      </button>
    </li>
  );
}

/** A time as the user's language writes a date and time. */
function useDateFormat(): (ms: number) => string {
  const locale = useLocale();
  const formatter = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' });
  return (ms) => formatter.format(new Date(ms));
}
