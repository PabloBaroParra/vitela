# Store listing texts

The text the maintainer pastes into Google Play Console and Microsoft Partner
Center. The stores do not read these files; they are the source of truth for
what we paste, so a wording change starts here.

```
listings/
  play/<locale>.md      Google Play main store listing, one file per language
  windows/<locale>.md   Microsoft Store listing, one file per language
```

Every field is a fenced `text` block, so it can be copied as is. The HTML
comment above each block gives its length in characters against the store's
limit. Update the count whenever you edit a block.

## Locales

| Store | Locales |
| ----- | ------- |
| Google Play | `en-US`, `es-ES`, `es-419`, `pt-BR`, `fr-FR`, `de-DE`, `it-IT` |
| Microsoft Store | `en-US`, `es-ES`, `es-MX`, `pt-BR`, `fr-FR`, `de-DE`, `it-IT` |

## Field limits

**Google Play** (Main store listing)

| Field | Limit |
| ----- | ----- |
| App name | 30 characters |
| Short description | 80 characters |
| Full description | 4000 characters |

**Microsoft Store** (Store listing, per language)

| Field | Limit |
| ----- | ----- |
| Description | 10000 characters |
| What's new in this version | 1500 characters (left as a placeholder; write it per release) |
| Product features | up to 20 entries, 200 characters each |
| Short description | 1000 characters |
| Search terms | up to 7 terms, 30 characters each |

## Interface languages

The app itself is only in **English and Spanish** (Android, Windows, Linux and
web all ship those two). So:

- `en-US` uses the English screenshots (`docs/store/*/screenshots/en/`), and the
  Spanish locales (`es-ES`, `es-419`, `es-MX`) use the Spanish ones
  (`docs/store/*/screenshots/es/`).
- `pt-BR`, `fr-FR`, `de-DE` and `it-IT` reuse the English screenshots. Their
  descriptions say plainly that the interface is in English and Spanish and not
  yet in that language. Do not remove that sentence or imply the UI is
  translated until it is.

## Content rules

- Describe only what the shipped app does. Play texts follow the Android
  column of the platform table in the root [README](../../../README.md) and
  [apps/android/README.md](../../../apps/android/README.md); Microsoft Store
  texts follow the Windows column and
  [apps/windows/README.md](../../../apps/windows/README.md). Capabilities still
  marked `🚧` for a shell (for example editing page content) are left out.
- Lead with what sets Vitela apart: works offline, no account, zero telemetry,
  open source under MIT OR Apache-2.0.
- Plain, concrete wording. No superlatives ("best", "fastest") and no claims we
  cannot back up.
- Translations should read as if written in that language, not word for word.
