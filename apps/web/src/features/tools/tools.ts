// The tool registry: every PDF tool Vitela has, in the order the home page
// lists them. One entry per tool is the single source of truth for the home
// grid, the tool routes and the static pages and sitemap the build writes
// for them (src/features/seo).
//
// `web` says whether this build can do the job (every tool now: each one is
// in one of the editor's modes, `mode`, where its route lands; Images to PDF
// makes its document first, and it opens in that mode). A tool that
// is in the apps only would say false, and its route explains that instead.
//
// Icons are the shared shell icons in assets/icons (drawn by @vitela/viewer's
// `Icon`); tones follow the desktop shells' per-tool tints.
//
// Names, descriptions and category labels are message keys
// (i18n/messages/tools.ts), translated where they are shown.

import type { EditorMode, IconName } from '@vitela/viewer';
import type { en as toolMessages } from '../../i18n/messages/tools';

/** Keys of the tools messages: the registry holds keys, the UI translates. */
type ToolMessageKey = keyof typeof toolMessages;
export type ToolNameKey = Extract<ToolMessageKey, `tools.${string}Name`>;
export type ToolDescriptionKey = Extract<ToolMessageKey, `tools.${string}Description`>;
export type ToolCategoryKey = Extract<ToolMessageKey, `tools.category${string}`>;

export type ToolId =
  | 'view'
  | 'merge'
  | 'split'
  | 'organize'
  | 'rotate'
  | 'compress'
  | 'edit'
  | 'annotate'
  | 'forms'
  | 'watermark'
  | 'sign'
  | 'protect'
  | 'unlock'
  | 'pdf-to-image'
  | 'images-to-pdf';

export type ToolCategory = 'view' | 'organize' | 'optimize' | 'edit' | 'security' | 'convert';

/** Named hues for the icon tile; each maps to `--tone-<name>-bg/fg` tokens. */
export type ToolTone = 'blue' | 'green' | 'amber' | 'rose' | 'violet' | 'teal';

export interface Tool {
  readonly id: ToolId;
  /** Where the tool lives, e.g. `/edit` (and `/es/edit`, `/en/edit`). The build writes its static pages. */
  readonly path: string;
  /** Message key of the tool's name. */
  readonly name: ToolNameKey;
  /** Message key of one plain sentence. */
  readonly description: ToolDescriptionKey;
  readonly category: ToolCategory;
  readonly tone: ToolTone;
  /** The shared shell icon (assets/icons) the tool is drawn with. */
  readonly icon: IconName;
  /** True when this web build can do it; false while it is app-only. */
  readonly web: boolean;
  /** The editor mode the tool is in: its route opens there, and so does a document opened on it. */
  readonly mode: EditorMode;
}

/** Filter order on the home page. */
export const CATEGORIES: readonly { readonly id: ToolCategory; readonly label: ToolCategoryKey }[] = [
  { id: 'view', label: 'tools.categoryView' },
  { id: 'organize', label: 'tools.categoryOrganize' },
  { id: 'optimize', label: 'tools.categoryOptimize' },
  { id: 'edit', label: 'tools.categoryEdit' },
  { id: 'security', label: 'tools.categorySecurity' },
  { id: 'convert', label: 'tools.categoryConvert' },
];

export const TOOLS: readonly Tool[] = [
  {
    id: 'view',
    path: '/view',
    name: 'tools.viewName',
    description: 'tools.viewDescription',
    category: 'view',
    tone: 'violet',
    icon: 'files',
    web: true,
    mode: 'annotate',
  },
  {
    id: 'merge',
    path: '/merge',
    name: 'tools.mergeName',
    description: 'tools.mergeDescription',
    category: 'organize',
    tone: 'green',
    icon: 'files',
    web: true,
    mode: 'organize',
  },
  {
    id: 'split',
    path: '/split',
    name: 'tools.splitName',
    description: 'tools.splitDescription',
    category: 'organize',
    tone: 'green',
    icon: 'split-pages',
    web: true,
    mode: 'organize',
  },
  {
    id: 'organize',
    path: '/organize',
    name: 'tools.organizeName',
    description: 'tools.organizeDescription',
    category: 'organize',
    tone: 'green',
    icon: 'organize',
    web: true,
    mode: 'organize',
  },
  {
    id: 'rotate',
    path: '/rotate',
    name: 'tools.rotateName',
    description: 'tools.rotateDescription',
    category: 'organize',
    tone: 'green',
    icon: 'rotate-right',
    web: true,
    mode: 'organize',
  },
  {
    id: 'compress',
    path: '/compress',
    name: 'tools.compressName',
    description: 'tools.compressDescription',
    category: 'optimize',
    tone: 'amber',
    icon: 'compress',
    web: true,
    mode: 'protect',
  },
  {
    id: 'edit',
    path: '/edit',
    name: 'tools.editName',
    description: 'tools.editDescription',
    category: 'edit',
    tone: 'violet',
    icon: 'edit',
    web: true,
    mode: 'edit',
  },
  {
    id: 'annotate',
    path: '/annotate',
    name: 'tools.annotateName',
    description: 'tools.annotateDescription',
    category: 'edit',
    tone: 'teal',
    icon: 'annotate',
    web: true,
    mode: 'annotate',
  },
  {
    id: 'forms',
    path: '/forms',
    name: 'tools.formsName',
    description: 'tools.formsDescription',
    category: 'edit',
    tone: 'rose',
    icon: 'text',
    web: true,
    mode: 'sign',
  },
  {
    id: 'watermark',
    path: '/watermark',
    name: 'tools.watermarkName',
    description: 'tools.watermarkDescription',
    category: 'edit',
    tone: 'amber',
    icon: 'sample',
    web: true,
    mode: 'protect',
  },
  {
    id: 'sign',
    path: '/sign',
    name: 'tools.signName',
    description: 'tools.signDescription',
    category: 'security',
    tone: 'rose',
    icon: 'sign',
    web: true,
    mode: 'sign',
  },
  {
    id: 'protect',
    path: '/protect',
    name: 'tools.protectName',
    description: 'tools.protectDescription',
    category: 'security',
    tone: 'blue',
    icon: 'protect',
    web: true,
    mode: 'protect',
  },
  {
    // Lands in the Protect mode, whose tools hold "Remove password".
    id: 'unlock',
    path: '/unlock',
    name: 'tools.unlockName',
    description: 'tools.unlockDescription',
    category: 'security',
    tone: 'teal',
    icon: 'protect',
    web: true,
    mode: 'protect',
  },
  {
    id: 'pdf-to-image',
    path: '/pdf-to-image',
    name: 'tools.pdfToImageName',
    description: 'tools.pdfToImageDescription',
    category: 'convert',
    tone: 'amber',
    icon: 'export-images',
    web: true,
    mode: 'protect',
  },
  {
    // Needs no open document: its page takes images (features/imagesToPdf),
    // and the PDF it makes opens in Organize, as a merge does.
    id: 'images-to-pdf',
    path: '/images-to-pdf',
    name: 'tools.imagesToPdfName',
    description: 'tools.imagesToPdfDescription',
    category: 'convert',
    tone: 'teal',
    icon: 'image',
    web: true,
    mode: 'organize',
  },
];

/** The web viewer, where unavailable tools point people instead. */
export const VIEWER_PATH = '/view';
