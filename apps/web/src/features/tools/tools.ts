// The tool registry: every PDF tool Vitela has, in the order the home page
// lists them. One entry per tool is the single source of truth for the home
// grid, the tool routes and the hosting rewrites (public/_redirects).
//
// `web` says whether this build can do the job. Porting a tool to the web is
// flipping its `web` to true once the engine supports it.
//
// Icons are the shared shell icons in assets/icons (drawn by @vitela/viewer's
// `Icon`); tones follow the desktop shells' per-tool tints.
//
// Names, descriptions and category labels are message keys
// (i18n/messages/tools.ts), translated where they are shown.

import type { DocumentScreen, IconName } from '@vitela/viewer';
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
  | 'pdf-to-image';

export type ToolCategory = 'view' | 'organize' | 'optimize' | 'edit' | 'security' | 'convert';

/** Named hues for the icon tile; each maps to `--tone-<name>-bg/fg` tokens. */
export type ToolTone = 'blue' | 'green' | 'amber' | 'rose' | 'violet' | 'teal';

export interface Tool {
  readonly id: ToolId;
  /** Where the tool lives, e.g. `/edit`. Needs a rewrite in public/_redirects. */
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
  /** The screen an opened document starts on; the viewer when absent. */
  readonly screen?: DocumentScreen;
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
  },
  {
    id: 'merge',
    path: '/merge',
    name: 'tools.mergeName',
    description: 'tools.mergeDescription',
    category: 'organize',
    tone: 'green',
    icon: 'files',
    web: false,
  },
  {
    id: 'split',
    path: '/split',
    name: 'tools.splitName',
    description: 'tools.splitDescription',
    category: 'organize',
    tone: 'green',
    icon: 'split-pages',
    web: false,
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
    screen: 'organize',
  },
  {
    id: 'rotate',
    path: '/rotate',
    name: 'tools.rotateName',
    description: 'tools.rotateDescription',
    category: 'organize',
    tone: 'green',
    icon: 'rotate-right',
    web: false,
  },
  {
    id: 'compress',
    path: '/compress',
    name: 'tools.compressName',
    description: 'tools.compressDescription',
    category: 'optimize',
    tone: 'amber',
    icon: 'compress',
    web: false,
  },
  {
    id: 'edit',
    path: '/edit',
    name: 'tools.editName',
    description: 'tools.editDescription',
    category: 'edit',
    tone: 'violet',
    icon: 'edit',
    web: false,
  },
  {
    id: 'annotate',
    path: '/annotate',
    name: 'tools.annotateName',
    description: 'tools.annotateDescription',
    category: 'edit',
    tone: 'teal',
    icon: 'annotate',
    web: false,
  },
  {
    id: 'forms',
    path: '/forms',
    name: 'tools.formsName',
    description: 'tools.formsDescription',
    category: 'edit',
    tone: 'rose',
    icon: 'text',
    web: false,
  },
  {
    id: 'watermark',
    path: '/watermark',
    name: 'tools.watermarkName',
    description: 'tools.watermarkDescription',
    category: 'edit',
    tone: 'amber',
    icon: 'sample',
    web: false,
  },
  {
    id: 'sign',
    path: '/sign',
    name: 'tools.signName',
    description: 'tools.signDescription',
    category: 'security',
    tone: 'rose',
    icon: 'sign',
    web: false,
  },
  {
    id: 'protect',
    path: '/protect',
    name: 'tools.protectName',
    description: 'tools.protectDescription',
    category: 'security',
    tone: 'blue',
    icon: 'protect',
    web: false,
  },
  {
    id: 'pdf-to-image',
    path: '/pdf-to-image',
    name: 'tools.pdfToImageName',
    description: 'tools.pdfToImageDescription',
    category: 'convert',
    tone: 'amber',
    icon: 'export-images',
    web: false,
  },
];

/** The web viewer, where unavailable tools point people instead. */
export const VIEWER_PATH = '/view';
