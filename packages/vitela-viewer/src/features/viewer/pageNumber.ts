// What the page field reads. Pure.

/**
 * The page index `text` names in a document of `pageCount` pages: the
 * one-based number the reader sees, spaces around it allowed. `null` for
 * anything that is not a page of this document (page_field.rs's `parse_page`).
 */
export function parsePage(text: string, pageCount: number): number | null {
  const typed = text.trim();
  if (!/^\+?\d+$/.test(typed)) return null;
  const number = Number(typed);
  return number >= 1 && number <= pageCount ? number - 1 : null;
}
