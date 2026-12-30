# English strings for the Linux GTK shell. This file is the reference:
# es.ftl must define exactly the same message ids (a unit test enforces it).

## Home: header

home-search-placeholder = Search recent files and tools
home-open-file = Open PDF…
home-open-file-tooltip = Open a PDF

## Home: welcome and drop zone

home-welcome-title = Welcome to Vitela
home-welcome-subtitle = Your fast, private PDF workspace.
home-start-task = Start a new task
home-drop-prompt = Drag and drop a PDF here
home-drop-hint = or click anywhere in this area to open one
home-select-file = Select file
home-drop-not-local = Only local files can be dropped here.
home-drop-not-pdf = Only PDF files can be opened from the Home screen.

## Home: recent documents

home-recent-title = Recent
home-recent-today = Today
home-recent-yesterday = Yesterday
home-recent-earlier = Earlier
home-recent-empty = No recent documents yet. Open a PDF and it will show up here.
home-recent-no-match = No recent document matches that search.
# $name (String) - the document's file name.
home-recent-open-card = Open { $name }
home-recent-remove = Remove from Recent
# $name (String) - the document's file name.
home-recent-remove-failed = Could not remove { $name } from Recent.
# $time (String) - the time of day, already formatted (e.g. 10:45).
home-recent-opened-today = Opened today, { $time }
# $time (String) - the time of day, already formatted (e.g. 10:45).
home-recent-opened-yesterday = Opened yesterday, { $time }
# $date (String) - day and abbreviated month, already formatted (e.g. 7 Nov).
home-recent-opened-on = Opened { $date }
# $count (Number) - pages in the document.
home-recent-page-count =
    { $count ->
        [one] { $count } page
       *[other] { $count } pages
    }

## Home: tool grid

home-tools-title = Tools
home-tool-unavailable = Not available yet
home-tool-edit = Edit
home-tool-edit-description = Retype text and replace images
home-tool-annotate = Annotate
home-tool-annotate-description = Highlight, draw, and add notes
home-tool-sign = Sign
home-tool-sign-description = Sign with a certificate, card, or token
home-tool-organize = Organize
home-tool-organize-description = Reorder and delete pages
home-tool-compress = Compress
home-tool-compress-description = Write a smaller copy of the file
home-tool-protect = Protect
home-tool-protect-description = Require a password to open the document

## Home: quick actions

home-quick-actions-title = Quick actions
home-quick-new-blank = New blank PDF
home-quick-open = Open PDF…
home-quick-sample = Open the sample

## Home: keyboard shortcuts

home-shortcuts-title = Keyboard shortcuts
home-shortcut-open = Open PDF…
home-shortcut-new = New
home-shortcut-save = Save
home-shortcut-find = Find
home-shortcut-print = Print

## Home: version footer

# $version (String) - the release version, or home-version-dev.
home-version = Vitela { $version }
home-version-dev = dev

## Mode bar (top of the window)

mode-bar-sections = Vitela sections
mode-home = Home
mode-edit = Edit
mode-annotate = Annotate
mode-organize = Organize
mode-sign = Sign
mode-protect = Protect

## Editor: toolbar groups (accessible names)

editor-group-document = Document
editor-group-output = Output
editor-group-history = History
editor-group-position = Position
editor-group-zoom = Zoom
editor-group-fit = Fit
editor-group-panels = Panels
editor-group-find = Find

## Editor: document commands, navigation and search

editor-open = Open PDF…
editor-open-short = Open
editor-sample = Open sample
editor-sample-plain = Vitela sample
# Keep the sample passwords unchanged: users enter them to open the files.
editor-sample-aes128 = AES-128 sample (user-aes-pass)
editor-sample-rc4128 = RC4-128 sample (user-rc4-pass)
editor-save = Save
editor-save-as = Save as…
editor-print = Print
editor-export = Export images
editor-export-tooltip = Export pages as images
editor-undo = Undo
editor-redo = Redo
editor-page-position-tooltip = Current page / total pages
editor-zoom-out = Zoom out
editor-zoom-in = Zoom in
editor-fit-width = Fit width
editor-fit-page = Fit page
# The toolbar's page number field: type a page number and press Enter.
editor-go-to-page = Go to page
# The menu behind the zoom percentage: Fit width, Fit page and fixed sizes.
editor-zoom-level = Zoom level
view-show-annotations = Show annotations
view-annotations-hidden = Annotations hidden. { $keys } shows them again.
view-annotations-shown = Annotations shown.
editor-pages = Pages
# The scrolling area that shows the open document, as a screen reader names it.
editor-document-pages = Document pages
# One page on the canvas, as a screen reader names it when it takes the focus.
canvas-page-name = Page { $page } of { $total }
editor-tools = Tools
editor-find = Find in document
editor-search-document = Search document
editor-find-previous = Previous match
editor-find-next = Next match
editor-find-match-case = Match case
editor-find-hint = Press Enter to search.
editor-idle-status = Choose a PDF file to view.
# Debug builds only: they offer the built-in sample.
editor-idle-status-sample = Choose a PDF file to view, or open the built-in sample.
editor-tools-panel = Tools and properties

## Toasts: the notification that reports an outcome over the window

toast-dismiss = Dismiss

## Search: status messages

search-enter-text = Enter text to find.
search-open-first = Open a PDF before searching.
# $query (String) - the user's search text, kept verbatim.
search-running = Searching for "{ $query }"...
search-no-matches = No matches for "{ $query }".
# $error (String) - technical detail from the renderer, kept verbatim.
search-failed = Could not search: { $error }
# $index, $total (Number) - one-based match index and total matches.
search-match = Match { $index } of { $total } for "{ $query }".
# $page, $pages (Number) - pages searched so far, and in the document.
search-match-progress = Match { $index } of { $total } so far for "{ $query }" (searched { $page } of { $pages } pages)...
search-count = { $index } of { $total }
search-count-none = No matches
search-count-searching = Searching… { $page } of { $pages } pages
search-count-progress = { $index } of { $total } (searched { $page } of { $pages } pages)
search-stopped = Stopped searching for "{ $query }" after { $page } of { $pages } pages.

## Tools panel: page headings

tools-annotations = Annotations

## Document properties: labels and edit results

metadata-heading = Document properties
metadata-pages = Pages
metadata-title = Title
metadata-author = Author
metadata-subject = Subject
metadata-keywords = Keywords
metadata-creator = Creator
metadata-producer = Producer
metadata-created = Created
metadata-modified = Modified
# Display hint only: the accepted date/time format stays YYYY-MM-DD HH:MM:SS.
metadata-date-placeholder = YYYY-MM-DD HH:MM:SS
metadata-open-first = Open a PDF before editing its properties.
metadata-unchanged = No change to record.
metadata-updated = Document properties updated. Changes are pending save.
metadata-invalid-date = Invalid date, reverted: { $error }

## Document properties: date validation (field names are localized arguments)

metadata-year = year
metadata-month = month
metadata-day = day
metadata-hour = hour
metadata-minute = minute
metadata-second = second
metadata-date-missing = expected YYYY-MM-DD, missing { $field }
metadata-date-not-number = expected YYYY-MM-DD, "{ $field }" is not a number
metadata-date-extra = expected YYYY-MM-DD, found extra "-"-separated parts
metadata-year-overflow = year { $year } does not fit
metadata-time-missing = expected HH:MM or HH:MM:SS, missing { $field }
metadata-time-not-number = expected HH:MM or HH:MM:SS, "{ $field }" is not a number
metadata-time-extra = expected HH:MM or HH:MM:SS, found extra ":"-separated parts
metadata-component-range = { $field } { $value } is out of range ({ $min }-{ $max })

## Edit PDF: panel controls, tooltips and gesture hints

edit-heading = Edit PDF
edit-description = Change the text, images and shapes already on the page.
edit-card-text = Text
edit-card-images = Images
edit-card-shapes = Shapes
edit-card-pages = Pages
edit-inspector-page = Page { $page }
edit-inspector-text = Text · Page { $page }
edit-inspector-image = Image · Page { $page }
edit-inspector-shape = Shape · Page { $page }
edit-inspector-group = Selection · Page { $page }
edit-inspector-x = X
edit-inspector-y = Y
edit-inspector-width = W
edit-inspector-height = H
edit-inspector-x-name = X position from the page's left edge, in { $unit }
edit-inspector-y-name = Y position from the page's top edge, in { $unit }
edit-inspector-width-name = Width, in { $unit }
edit-inspector-height-name = Height, in { $unit }
edit-inspector-lock = Keep proportions
edit-inspector-lock-oblique = The sides of this image do not run along the page's, so it always keeps its proportions. Any others would distort it.
edit-inspector-invalid = That value would leave the selection off the page or too small. The field was put back.
edit-inspector-align = Align
edit-inspector-align-left = Align left edges
edit-inspector-align-center = Align horizontal centers
edit-inspector-align-right = Align right edges
edit-inspector-align-top = Align top edges
edit-inspector-align-middle = Align vertical middles
edit-inspector-align-bottom = Align bottom edges
edit-inspector-aligned = Selection aligned.
edit-inspector-already-aligned = The selection is already aligned that way.
edit-inspector-center = Center on page
edit-inspector-center-horizontal = Center horizontally on page
edit-inspector-center-vertical = Center vertically on page
edit-inspector-already-centered = The selection is already centered that way.
edit-inspector-distribute = Distribute
edit-inspector-distribute-horizontal = Distribute horizontally with equal gaps
edit-inspector-distribute-vertical = Distribute vertically with equal gaps
edit-inspector-distributed = Selection distributed.
edit-inspector-already-distributed = The selection is already evenly spaced that way.
edit-inspector-match = Match size
edit-inspector-match-width = Match width: make images and shapes as wide as the widest one (text is left as it is, and an image at an odd angle keeps its proportions)
edit-inspector-match-height = Match height: make images and shapes as tall as the tallest one (text is left as it is, and an image at an odd angle keeps its proportions)
edit-inspector-matched = Sizes matched.
edit-inspector-already-matched = The images and shapes already have that size.
edit-inspector-match-too-small = The largest item is under the smallest size an item can take, so nothing was resized.
# The selection's right-click menu in Edit PDF (issue #922). Submenu
# entries under Align, Center on page, Distribute and Match size.
edit-menu-align-left = Left
edit-menu-align-center = Center
edit-menu-align-right = Right
edit-menu-align-top = Top
edit-menu-align-middle = Middle
edit-menu-align-bottom = Bottom
edit-menu-center-horizontal = Horizontally
edit-menu-center-vertical = Vertically
edit-menu-distribute-horizontal = Horizontal spacing
edit-menu-distribute-vertical = Vertical spacing
edit-menu-match-width = Width
edit-menu-match-height = Height
edit-menu-align-needs = Aligning needs two or more items on one page.
edit-menu-center-needs = Only a selection on one page can be centered.
edit-menu-distribute-needs = Spacing evenly needs three or more items on one page.
edit-menu-match-grouped = Items in a group keep their size. Ungroup them to match sizes.
edit-menu-match-needs = Matching sizes needs two or more images or shapes.
edit-menu-match-side-needs = Fewer than two images or shapes in the selection have that side to match.
edit-menu-selection-gone = The selection changed before the menu entry ran, so nothing was done.
edit-menu-replace-image = Replace image…
edit-menu-extract-image = Extract image…
edit-menu-extract-image-unsaved = This image has unsaved edits. Save the document before extracting it.
edit-menu-extract-image-inline = This image is stored inside the page's content and cannot be extracted yet.
edit-menu-extract-image-unsupported = This image is stored in an encoding that cannot be extracted yet.
edit-menu-extract-image-not-found = The image could not be read from the page: { $reason }
group-title = Group
group-group = Group
group-ungroup = Ungroup
group-grouped =
    { $count ->
        [one] Grouped { $count } item. Groups last while the document is open.
       *[other] Grouped { $count } items. Groups last while the document is open.
    }
group-ungrouped = Ungrouped.
group-needs-items = Grouping needs two or more items on one page.
group-already = These items are already one group.
group-nothing-grouped = Nothing in the selection is grouped.
group-locked = The selection includes a locked object. Unlock it first.
lock-title = Lock
lock-toggle = Lock or unlock
lock-lock = Lock
lock-unlock = Unlock
lock-locked =
    { $count ->
        [one] Locked { $count } item. Locks last while the document is open.
       *[other] Locked { $count } items. Locks last while the document is open.
    }
lock-unlocked =
    { $count ->
        [one] Unlocked { $count } item.
       *[other] Unlocked { $count } items.
    }
lock-refused = This object is locked. Unlock it to change it.
lock-refused-several = The selection includes a locked object. Unlock it to change it.
lock-refused-line = The line under or through this text is locked. Select that line and unlock it.
lock-selection-changed = The selection has changed. Select it again.
mirror-title = Mirror
mirror-button-horizontal = Horizontally
mirror-button-vertical = Vertically
mirror-horizontal = Mirror horizontally
mirror-vertical = Mirror vertically
mirror-done-horizontal = Mirrored horizontally.
mirror-done-vertical = Mirrored vertically.
mirror-text = Text cannot be mirrored. Select only images and shapes.
mirror-drawn-again = The selection includes something the page draws in more than one place, so it cannot be mirrored.
mirror-collapses = The position of the selection cannot be read, so it cannot be mirrored.
mirror-one-page = Only a selection on one page can be mirrored.
rotate-angle = Angle
rotate-angle-name = Angle of the image, in degrees clockwise
rotate-by = Rotate by
rotate-by-name = Degrees to rotate the selection by, clockwise
rotate-invalid = That is not an angle. Type degrees, such as 45 or -12.5. The field was put back.
rotate-left = Rotate 90° left
rotate-right = Rotate 90° right
rotate-done = Rotated.
rotate-text = Text cannot be rotated. Select only images and shapes.
rotate-drawn-again = The selection includes something the page draws in more than one place, so it cannot be rotated.
rotate-collapses = The position of the selection cannot be read, so it cannot be rotated.
rotate-unmeasured = The exact outline of the selection cannot be read, so it can only be rotated by multiples of 90°.
rotate-one-page = Only a selection on one page can be rotated.
# $unit (String) - the unit symbol, such as mm.
crop-title = Crop ({ $unit })
crop-left = Left
crop-top = Top
crop-right = Right
crop-bottom = Bottom
crop-left-name = Hidden on the left of the image, in { $unit }
crop-top-name = Hidden at the top of the image, in { $unit }
crop-right-name = Hidden on the right of the image, in { $unit }
crop-bottom-name = Hidden at the bottom of the image, in { $unit }
crop-reset = Reset crop
crop-none = This image is not cropped.
crop-note = The hidden part stays in the file, and others can bring it back. Do not crop to remove private information.
crop-done = Image cropped.
crop-reset-done = The whole image is visible again.
crop-invalid = Type how much to hide, as 0 or more. The field was put back.
crop-too-much = That would hide the whole image, or almost all of it. The field was put back.
crop-inline = This image is stored inside the page's content and cannot be cropped.
crop-in-form = This image is part of a group of drawings that the file may use in more than one place, so it cannot be cropped.
crop-unmeasured = The position of this image cannot be read, so it cannot be cropped.
restack-one-page = Only a selection on one page can change order.
restack-order = Order
restack-forward = Bring forward
restack-backward = Send backward
restack-to-front = Bring to front
restack-to-back = Send to back
restack-done-forward = Brought forward.
restack-done-backward = Sent backward.
restack-done-to-front = Brought to front.
restack-done-to-back = Sent to back.
restack-nothing-above = Nothing above it overlaps it.
restack-nothing-below = Nothing below it overlaps it.
restack-already-front = It is already in front.
restack-already-back = It is already at the back.
restack-in-form = Items drawn inside a form object cannot change order yet.
restack-marked-content = Items inside tagged (marked) content cannot change order yet.
restack-text-clip = Items clipped by text cannot change order.
restack-spacing-operator = This text is drawn in a way that cannot change order yet.
restack-file-annotation = Annotations that came with the file keep the file's order.
restack-not-painted = Replies and review states have no place in the order of their own.
edit-extract-image-title = Extract image
edit-extract-image-accept = Extract
edit-extract-image-filter-png = PNG image
edit-extract-image-filter-jpeg = JPEG image
edit-extract-image-file-name = { $document }-page{ $page }-image.{ $extension }
edit-extract-image-did = Image extracted to { $file }.
edit-extract-image-did-whole = Whole image extracted to { $file }, including the part hidden by the crop.
edit-extract-image-failed = Could not write { $file }: { $error }
edit-mode = Edit content
edit-mode-tooltip = Turn on content editing, then click text on the page to select it
edit-insert-text = Insert text
edit-insert-text-tooltip = Click the page to place a new text box
edit-delete-text = Delete text
edit-delete-text-tooltip = Remove the selected text, or the text being retyped, from the page
edit-style-bold = Bold
edit-style-bold-tooltip = Make the selected text, or the text being retyped, bold
edit-style-italic = Italic
edit-style-italic-tooltip = Make the selected text, or the text being retyped, italic
edit-style-underline = Underline
edit-style-underline-tooltip = Underline the selected text, or the text being retyped
edit-style-bold-fixed = This text's font is bold and the page has no regular version of it, so it cannot be made regular
edit-style-italic-fixed = This text's font is italic and the page has no upright version of it, so it cannot be made upright
edit-style-unavailable = The style of this text cannot be read — save the document before restyling it.
edit-style-select-whole-run = The selection splits text that is styled as one piece. Select all of that piece to restyle it.
edit-style-commit-edit-first = The text was changed. Commit the edit first, then select the part to restyle.
edit-text-restyled = Text style changed.
edit-format-copy = Copy format
edit-format-copy-tooltip = Copy the format of the selected text, then click a text to give it that format
edit-format-paste = Paste format
edit-format-copied = Format copied. Select a text and press { $keys } to give it that format.
edit-format-armed = Format copied — click a text to give it that format.
edit-format-done = Format applied.
edit-format-same = The text already has that format.
edit-format-none = No format has been copied yet. Select a text and press { $keys } to copy its format.
edit-format-no-text = Select a text first.
edit-format-editing = Finish retyping the text to copy its format.
edit-format-mixed = The selected texts have no format in common.
edit-format-size-out-of-range = Text can be from 1 to 1000 points, and the copied size is not.
edit-format-letters-out-of-range = The copied letter spacing is too wide or too tight for text of this size.
edit-text-look-font = Font
edit-text-look-size = Size
edit-text-look-letters = Letter spacing
edit-text-look-color = Color
edit-text-look-alignment = Alignment
edit-text-look-spacing = Line spacing
edit-text-look-left = Left
edit-text-look-center = Center
edit-text-look-right = Right
edit-text-look-justified = Justified
edit-text-look-align-left = Align the lines to the left
edit-text-look-align-center = Center the lines
edit-text-look-align-right = Align the lines to the right
edit-text-look-align-justified = Justify the lines, from edge to edge but for the last one
edit-text-look-spacing-name = Line spacing of the selected paragraph, in points
edit-text-look-mixed = Mixed
edit-text-look-unknown = Unknown
# $caption (String) - the name of the row, such as edit-text-look-font; $value (String) - what it says.
edit-text-look-reading = { $caption }: { $value }
edit-text-look-size-name = Size of the selected text, in points
edit-text-look-size-name-mixed = Size of the selected text, in points: mixed
edit-text-look-letters-name = Letter spacing of the selected text, in points
edit-text-look-letters-name-mixed = Letter spacing of the selected text, in points: mixed
# $color (String) - its #RRGGBB value, edit-text-look-mixed or edit-text-look-unknown.
edit-text-look-color-name = Color of the selected text: { $color }
edit-text-look-color-title = Choose text color
edit-text-look-done = Text changed.
edit-text-look-editing = Finish retyping the text to change how it looks.
edit-text-look-size-invalid = Text size is a number of points from 1 to 1000. The field was put back.
edit-text-look-invisible = This text is invisible, like the text behind a scanned page, so its look cannot be changed.
edit-text-look-clips = This text cuts out what is drawn after it, so its look cannot be changed.
edit-text-look-outline = Only the outline of this text is drawn, so its fill color cannot be changed.
edit-text-look-drawn-glyphs = This text's font draws its own letters, so its look cannot be changed.
edit-text-look-drawn-again = This text is part of content the page draws more than once, so its look cannot be changed in one place only.
edit-text-look-no-size = This text is drawn with no size at all, so its size cannot be changed.
edit-text-look-borrowed-color = The color of this text is set outside the content it is part of, so it cannot be changed.
edit-text-look-not-a-paragraph = Only the lines of one whole paragraph, with all of its text selected, can be moved.
edit-text-look-shared-line = A line of this paragraph has other text next to it, so its lines cannot be moved.
edit-text-look-painted-twice = This text is drawn twice in almost the same place, so its lines cannot be moved without leaving one copy behind.
edit-text-look-in-the-way = Other text is between the lines of this paragraph, or where they would go, so they cannot be moved.
edit-text-look-text-beside = There is text beside lines of this paragraph, as in columns or a table, so its line spacing cannot be changed.
edit-text-look-not-level = This text is not level on the page as it is shown, so its lines cannot be moved.
edit-text-look-in-form = This text is part of content the page draws as one piece, so its lines cannot be moved.
edit-text-look-clipped = The lines of this text might not stay inside the page, or inside the area of it where they are shown, so they cannot be moved.
edit-text-look-spacing-invalid = Line spacing is a number of points from 0.9 to 2.4 times the text size. The field was put back.
edit-text-look-letters-invalid = Letter spacing is a number of points from -0.2 to 1 times the text size. The field was put back.
edit-text-look-no-spaces = The spaces between the words of this text cannot be widened, so it cannot be justified.
edit-text-look-gaps-too-wide = A line of this paragraph is too short to fill the width without very wide gaps, so it cannot be justified.
edit-text-look-words-put-apart = The spaces between the words of this justified text cannot be narrowed, so it can only stay justified.
edit-text-look-letters-missing = Some letters of this text cannot be written in that font, so its font cannot be changed.
edit-insert-image = Insert image
edit-insert-image-tooltip = Click the page to insert a picture
edit-replace-image = Replace image
edit-replace-image-tooltip = Swap the selected image for a file on disk
edit-delete-image = Delete image
edit-delete-image-tooltip = Remove the selected image from the page
edit-delete-shape = Delete shape
edit-delete-shape-tooltip = Remove the selected line, border or box from the page
edit-quick-actions = Quick actions
selection-markup-color = Markup color { $color }
selection-more = More
selection-find-in-document = Find in document
edit-quick-retype = Edit text
edit-quick-retype-tooltip = Retype the selected text in place
edit-quick-replace = Replace
edit-quick-cut = Cut
edit-quick-cut-tooltip = Cut the selection to the clipboard
edit-quick-copy = Copy
edit-quick-copy-tooltip = Copy the selection to the clipboard
edit-quick-delete = Delete
edit-quick-delete-tooltip = Remove the selection from the page
edit-watermark = Add watermark
edit-watermark-tooltip = Stamp the same text across the pages you choose
edit-watermark-hint = A watermark is painted into the pages themselves and is one undo step.
edit-no-document = Open a PDF to edit the text and images on its pages.
edit-no-text-selected = Click text to select it; double-click to retype it in place, or drag it to move it.
edit-text-selected = Text selected — drag to move it, press Delete to remove it, double-click or F2 to retype it.
edit-text-editing = Retyping text — press Enter to keep it or Esc to cancel, or delete it.
edit-paragraph-editing = Retyping a paragraph — Enter starts a new line, Ctrl+Enter or clicking away keeps it, Esc cancels.
edit-no-image-selected = Click an image on the page to select it.
edit-image-selected = Image selected — replace or delete it.
edit-image-pending = This image has an unsaved edit — save the document before replacing it.
edit-image-replaced-unsaved = The selection includes an image that was replaced and not yet saved — save the document before changing it.
edit-no-shape-selected = Click a line, border or shaded box on the page to select it.
edit-shape-selected = Shape selected — drag it, drag a corner to resize it, or press Delete.

## Edit PDF: mode activation messages

edit-mode-armed = Edit content armed — click text to select it, double-click to retype it.
edit-mode-disarmed = Edit content disarmed.
edit-insert-text-armed = Insert text armed — click the page to place a new text box.
edit-insert-image-armed = Insert image armed — click the page to insert a picture.

## Signing: certificate section, choosers and unlock prompts
# Adapter and module error details arrive untranslated as { $error }.

sign-heading = Signing
sign-choose-pfx = Choose signing certificate (.pfx)…
sign-use-token = Use card or token…
sign-use-nss = Use a certificate from this computer…
sign-signed-indicator = ✓ This document is digitally signed.
sign-open = Open
sign-cancel = Cancel
sign-unlock = Unlock
sign-not-local-file = The selected location is not a local file.
sign-not-local-folder = The selected location is not a local folder.
sign-pfx-filter = PKCS#12 certificates
sign-pfx-chooser-title = Choose signing certificate
sign-pfx-password-title = Certificate password required
sign-pfx-reading = Reading certificate file...
sign-pfx-no-identities = This certificate file has no usable signing identities.
sign-pfx-waiting = Waiting for the certificate password.
sign-pfx-wrong-password = The password is incorrect, or the file is not a valid PKCS#12 certificate.
sign-pfx-read-failed = Could not read the certificate file: { $error }
sign-certificate-cancelled = Certificate selection cancelled.
sign-found-identities =
    { $count ->
        [one] Found { $count } signing identity: { $names }
       *[other] Found { $count } signing identities: { $names }
    }
sign-pkcs11-filter = PKCS#11 modules
sign-pkcs11-chooser-title = Choose PKCS#11 module
sign-pkcs11-pin-title = Card or token PIN required
sign-pkcs11-reading = Reading card or token...
sign-pkcs11-waiting = Waiting for the token PIN.
sign-pkcs11-no-identities = No signing identities were found. Check the PIN and that the card or token holds a certificate.
sign-pkcs11-load-failed = Could not load the PKCS#11 module: { $error }
sign-pkcs11-cancelled = Card or token selection cancelled.
sign-nss-filter = NSS modules
sign-nss-module-chooser-title = Choose the NSS certificate module (libsoftokn3.so)
sign-nss-profile-chooser-title = Choose the certificate database folder
sign-nss-password-title = Certificate database password
sign-nss-password-hint = Leave this blank if your certificates have no password set.
sign-nss-reading = Reading certificate database...
sign-nss-waiting = Waiting for the certificate database password.
sign-nss-no-identities = No signing certificates were found. Check the password and that this computer has certificates imported.
sign-nss-load-failed = Could not load the certificate database: { $error }
sign-nss-invalid-path = The certificate database path { $path } cannot be used.

## Signing: identity picker, refusals and writing the signed PDF

sign-picker-title = Choose a signing identity
sign-picker-prompt = Sign this document with:
sign-picker-sign = Sign
sign-picker-none-chosen = Choose a signing identity.
sign-cancelled = Signing cancelled.
sign-chooser-title = Save signed PDF
sign-busy = Signing PDF...
sign-done = PDF signed and reopened.
sign-failed = Could not sign PDF: { $error }
sign-no-document = Open a PDF before signing.
sign-unsaved-changes = Save your changes before signing this document.
sign-not-signable = This document cannot be signed.

## Drawn signature: entry, pad, saved-signature offer and placement

signature-draw = Draw signature…
signature-draw-tooltip = Draw your signature with the mouse, then click a page to place it as an image
signature-pad-title = Draw your signature
signature-remember = Remember on this computer
signature-clear = Clear
signature-cancel = Cancel
signature-use = Use
signature-offer-title = Your signature
signature-offer-preview = Your saved signature
signature-offer-unshowable = This saved signature can no longer be shown.
signature-draw-new = Draw new
signature-delete = Delete
signature-no-document = Open a PDF before drawing a signature.
signature-unrenderable = The signature could not be turned into an image.
signature-not-remembered = Your signature could not be remembered. Click a page to place it.
signature-forgotten = Your saved signature was deleted from this computer.
signature-armed = Click a page to place your signature.
signature-disarmed = Signature disarmed.
signature-stale = That signature was drawn for another document. Draw it again to place it.

## Organize: header, view switch and hints

organize-heading = Organize pages
organize-import-progress-name = PDF import progress
organize-cancel-import = Cancel
organize-undo = Undo
organize-redo = Redo
organize-add-pdfs = Add PDFs
organize-extract = Extract
organize-extract-tooltip = Save chosen pages as a new PDF
organize-split = Split
organize-split-tooltip = Cut this PDF into several new PDFs
organize-save = Save
organize-view-documents = Documents
organize-view-pages = Pages
organize-documents-hint = Drag a document to move all of its pages.
organize-pages-hint = Drag a page to reorder it.

## Organize: page and document cards (accessible names and tooltips)

# $name (String) - the file name of the source PDF.
# $part (Number) - which run of that file's pages this card is.
organize-block-title-part = { $name } — Part { $part }
# $first (Number) - one-based position of the block's only page.
organize-block-meta-one = 1 page · { $first }
# $count, $first, $last (Number) - block size and one-based first/last position.
organize-block-meta = { $count } pages · { $first }–{ $last }
# $title, $meta (String) - the card's two lines; $position, $total (Number).
organize-block-name = { $title }, { $meta }, document { $position } of { $total }
organize-block-move-up = Move up: { $name }
organize-block-move-down = Move down: { $name }
organize-block-rotate-left = Rotate left: { $name }
organize-block-rotate-right = Rotate right: { $name }
organize-block-delete = Delete { $name }
organize-blank-pages = Blank pages
organize-blank-page = Blank page
organize-imported-pdf = Imported PDF
organize-page-rotate-left = Rotate page left
organize-page-rotate-right = Rotate page right
organize-page-move-earlier = Move page earlier
organize-page-move-later = Move page later
organize-page-delete = Delete page

## Organize: page operation results and refusals

organize-no-document = Open a PDF before organizing its pages.
organize-invalid-position = Invalid page position.
organize-page-gone = Page no longer exists.
organize-pages-gone = Those pages no longer exist.
organize-move-page-failed = Could not move the page.
organize-move-document-failed = Could not move the document.
organize-delete-page-failed = Could not delete the page.
organize-delete-document-failed = Could not delete the document.
organize-rotate-page-failed = Could not rotate the page.
organize-rotate-document-failed = Could not rotate the document.
# $from, $to (Number) - one-based page positions.
organize-moved-page = Moved page { $from } to position { $to }.
# $count (Number) - pages moved; $to (Number) - one-based destination.
organize-moved-pages =
    { $count ->
        [one] Moved { $count } page to position { $to }.
       *[other] Moved { $count } pages to position { $to }.
    }
# $page (Number) - one-based page position.
organize-deleted-page = Deleted page { $page }.
organize-deleted-pages =
    { $count ->
        [one] Deleted { $count } page.
       *[other] Deleted { $count } pages.
    }
organize-rotated-page-left = Rotated page { $page } left.
organize-rotated-page-right = Rotated page { $page } right.
organize-rotated-pages-left =
    { $count ->
        [one] Rotated { $count } page left.
       *[other] Rotated { $count } pages left.
    }
organize-rotated-pages-right =
    { $count ->
        [one] Rotated { $count } page right.
       *[other] Rotated { $count } pages right.
    }

## Organize: adding PDFs (chooser, progress, passwords and results)

organize-import-filter = PDF files
organize-import-chooser-title = Add PDFs
organize-import-accept = Add
organize-import-cancelled = PDF import cancelled.
organize-import-changed = PDF import cancelled because the document changed.
organize-import-not-local = Every selected PDF must be a local file.
organize-import-checking = Checking selected PDFs...
# $completed, $total (Number) - PDFs prepared so far, out of the selection.
organize-import-progress = { $completed } of { $total } PDFs
organize-import-worker-stopped = PDF import worker stopped unexpectedly.
organize-import-unnamed = Selected PDF
# $name (String) - file name; $error (String) - technical detail, kept verbatim.
organize-import-failed = Could not import { $name }: { $error }
organize-import-no-copying = Could not import { $name }: the PDF does not permit copying its pages.
organize-import-no-pages = Could not import { $name }: the PDF has no pages.
organize-import-too-many-pages = The selected PDFs have too many pages.
organize-import-source-ids-exhausted = Imported PDF id space is exhausted.
organize-import-page-ids-exhausted = Page id space is exhausted.
organize-import-password-title = Password required
organize-import-password-prompt = Enter the password for { $name }.
organize-import-password-wrong = The password is incorrect. Try again.
organize-import-password-cancel = Cancel import
organize-import-unlock = Unlock
organize-import-password-waiting = Waiting for the password for { $name }.
organize-import-warning-title = Some document-level information will stay behind
organize-import-warning-cancel = Cancel
organize-import-anyway = Import anyway
organize-import-apply-failed = Could not add the selected PDFs.
# $count (Number) - pages imported. English keeps "pages" for every count.
organize-imported-pages = Imported { $count } pages.

## Write chains: shared by every write (destination chooser, replace guard,
## signature warning). File-system details arrive untranslated as { $error }.

write-no-save-backing = This document has no save backing.
write-pdf-filter = PDF files
write-accept = Save
write-not-local-file = The selected location is not a local file.
write-check-failed = Could not check whether { $path } already exists: { $error }
write-replace-title = Replace existing PDF?
write-replace-cancel = Cancel
write-replace = Replace
# A save onto the document's own symbolic link writes the file the link
# points at. { $target } is that file's full path; { $link } is the link's
# file name.
write-replace-through-link-title = Replace “{ $target }”, which “{ $link }” points to?
write-link-target-not-replaceable = “{ $link }” points to { $target }, which cannot be replaced. Choose another name.
write-link-target-open-elsewhere = “{ $link }” points to { $target }, which is open in another tab. Close that tab first, or choose another name.
write-link-target-folder-unavailable = “{ $link }” points to { $target }, in a folder that does not exist or cannot be written to. Choose another name.
# The save went to recreate the missing file a link points to, and a file
# appeared at { $target } before it was written. Nothing was replaced.
write-link-target-appeared = “{ $link }” points to { $target }, which now exists: another program created it while saving. Nothing was overwritten and your changes are not saved yet. Save again to decide whether to replace it.
# The save went to recreate the missing file { $target }, but its folder has
# no hard links (as on some network or FAT drives). Without them the save
# cannot make sure it creates a new file instead of replacing one that
# appeared there meanwhile, so it wrote nothing.
write-link-target-create-unsupported = “{ $link }” points to { $target }, which is missing, and its folder cannot create it without risking replacing a file that appears there meanwhile. Nothing was written. Choose another name.
write-signature-title = Saving will break this document's signature
write-signature-detail =
    This document is signed. Saving rewrites the file, so the signature will no longer match what it covers.

    It is not removed: the saved file still carries the signature, and PDF readers will report it as invalid rather than missing.

    To keep a copy that still verifies, cancel and save to a different file.
write-signature-cancel = Cancel
write-signature-proceed = Save anyway

## Save: refusals and progress

save-no-document = Open a PDF before saving.
save-not-editable = This document cannot be saved as an editable PDF.
save-chooser-title = Save PDF
save-cancelled = Save cancelled.
save-busy = Saving PDF...
save-done = PDF saved and reopened.
save-failed = Could not save PDF: { $error }
save-wait-for-job = Wait for the current operation on this document to finish before saving.

## Preview refresh after an edit

preview-refreshing = Refreshing preview...
preview-failed = Could not refresh preview: { $error }

## Protect: password dialog, hints and progress

protect-no-document = Open a PDF before protecting it.
protect-not-protectable = This document cannot be protected.
protect-dialog-title = Protect with a password
protect-open-label = Password to open the document
protect-permissions-label = Permissions password
protect-permissions-tooltip = Governs what readers may do with the document once it is open, and lifts those restrictions for whoever holds it. It must not be the same as the open password.
protect-cancel = Cancel
protect-accept = Protect
protect-open-missing = Enter the password the document will ask for when it is opened.
protect-permissions-missing = Enter the permissions password.
protect-same-passwords = The two passwords must be different. If they were the same, everyone who can open the document could also change what it permits.
protect-chooser-title = Save protected PDF
protect-cancelled = Protection cancelled.
protect-busy = Protecting PDF...
protect-done = PDF protected, saved and reopened.
protect-failed = Could not protect PDF: { $error }

## Compress: refusals, dialog, presets and sizes
# The destination chooser, its replace prompt and the signature warning are
# shared with Save and stay English for now.

compress-no-document = Open a PDF before compressing it.
compress-not-editable = This document cannot be saved as an editable PDF.
compress-dialog-title = Compress PDF
# $size (String) - the file's size, already formatted (compress-size-*).
compress-current-size = This file is { $size } on disk.
compress-preset-lossless = Lossless
compress-preset-lossless-description = Repack the file only. Every page renders exactly as it does now.
compress-preset-balanced = Balanced
# Keep "150 DPI": a test pins the number against the preset.
compress-preset-balanced-description = Also bring images down to 150 DPI. Visibly unchanged on screen, materially smaller on disk.
compress-preset-small = Small
# Keep "96 DPI": a test pins the number against the preset.
compress-preset-small-description = Also bring images down to 96 DPI. For when the file has to fit through something and the pixels matter less than that.
compress-cancel = Cancel
compress-accept = Compress
compress-writing = Writing the compressed PDF...
# $whole, $tenth (String) - integer and first decimal digit of the size in MB.
compress-size-megabytes = { $whole }.{ $tenth } MB
# $size (String) - the size in kB, already rounded.
compress-size-kilobytes = { $size } kB
# $count (Number) - the size in bytes, under 1000.
compress-size-bytes =
    { $count ->
        [one] { $count } byte
       *[other] { $count } bytes
    }

## Compress: results

# $reasons (String) - the core's refusal sentences, kept verbatim.
compress-refusals = Not everything could be done: { $reasons }.
# $before, $after (String) - formatted sizes; $percent (Number) - whole percent saved.
compress-reduced = { $before } uncompressed → { $after } compressed ({ $percent }% smaller). Choose where to write it.
# $size (String) - formatted size.
compress-no-gain = Nothing to gain: this document compresses to the same { $size } an uncompressed save writes, so no file was written.
# $path (String) - destination path; $before, $after (String); $percent (Number).
compress-written = Compressed PDF written to { $path } ({ $before } → { $after }, { $percent }% smaller).
compress-chooser-title = Save compressed PDF
compress-cancelled = Compression cancelled.
compress-busy = Compressing PDF...
compress-done = PDF compressed.
# $error (String) - technical detail, kept verbatim.
compress-failed = Could not compress PDF: { $error }

## Split: refusals, dialog, folder and results
# Cut-list parsing errors come from the core and stay English.

split-no-document = Open a PDF before splitting it.
split-no-pages = This document has no pages to split.
split-one-page = A document of one page cannot be split.
split-not-editable = This document cannot be split as an editable PDF.
split-document-changed = The document changed while the cuts were being chosen. Try again.
split-dialog-title = Split PDF
split-cuts-label = Split after page
# $total (Number) - pages in the document, always two or more.
split-range-hint = This document has { $total } pages. Each cut starts a new file.
split-cancel = Cancel
split-accept = Split
split-not-local-folder = The selected location is not a local folder.
# $name (String) - part file name; $error (String) - technical detail, kept verbatim.
split-check-failed = Could not check whether { $name } already exists: { $error }
# $count (Number) - part files that already exist in the folder.
split-replace-title =
    { $count ->
        [one] Replace { $count } existing PDF?
       *[other] Replace { $count } existing PDFs?
    }
# $total (Number) - files the split writes; $count (Number) - those that already exist.
split-replace-detail = Splitting into this folder writes { $total } files named after the document, and { $count } of them already exist there.
split-replace = Replace
# $name (String) - part file name; $error (String) - technical detail, kept verbatim.
split-part-failed = { $name } could not be written: { $error }
# $count (Number) - files written, always two or more; $folder (String) - folder path.
split-summary = Split into { $count } PDFs in { $folder }.
split-signed-note = The original document is signed, so the signature in each part no longer verifies.
split-chooser-title = Split PDF into folder
split-cancelled = Split cancelled.
split-busy = Splitting PDF...
split-done = PDF split.
# $error (String) - technical detail, kept verbatim.
split-failed = Could not split PDF: { $error }

## Extract: refusals, dialog and results
# Page-range parsing errors come from the core and stay English.

extract-no-document = Open a PDF before extracting pages from it.
extract-no-pages = This document has no pages to extract.
extract-not-editable = This document cannot be extracted from as an editable PDF.
extract-document-changed = The document changed while the destination was being chosen. Try again.
# Keep "1-3,7" as typed: it is an example of the accepted page-range syntax.
extract-empty-selection = Type which pages to extract, for example 1-3,7.
extract-dialog-title = Extract pages
extract-pages-label = Pages to extract
# $count (Number) - pages in the document.
extract-range-hint =
    { $count ->
        [one] This document has { $count } page.
       *[other] This document has { $count } pages.
    }
extract-cancel = Cancel
extract-accept = Extract
# $count (Number) - pages extracted; $path (String) - destination path.
extract-summary =
    { $count ->
        [one] Extracted { $count } page to { $path }.
       *[other] Extracted { $count } pages to { $path }.
    }
extract-signed-note = The original document is signed, so the extracted PDF's signature no longer verifies.
extract-chooser-title = Save extracted PDF
extract-cancelled = Extraction cancelled.
extract-busy = Extracting pages...
extract-done = Pages extracted.
# $error (String) - technical detail, kept verbatim.
extract-failed = Could not extract pages: { $error }

## Flatten annotations into a copy (#916)

flatten-no-document = Open a PDF before flattening its annotations.
flatten-not-editable = This document cannot be flattened as an editable PDF.
# $stem (String) - the document's file name without its extension.
flatten-file-name = { $stem }-flattened
# $count (Number) - annotations flattened; $path (String) - destination path.
flatten-summary =
    { $count ->
        [one] Flattened { $count } annotation into { $path }.
       *[other] Flattened { $count } annotations into { $path }.
    }
# $path (String) - destination path.
flatten-summary-none = There were no annotations to flatten. The copy was written to { $path }.
# $count (Number) - annotations kept because nothing could draw them.
flatten-kept-without-appearance =
    { $count ->
        [one] { $count } annotation without an appearance was kept.
       *[other] { $count } annotations without an appearance were kept.
    }
flatten-signed-note = The original document is signed, so the flattened PDF's signature no longer verifies.
flatten-chooser-title = Save flattened PDF
flatten-cancelled = Flattening cancelled.
flatten-busy = Flattening annotations...
flatten-done = Annotations flattened.
# $error (String) - technical detail, kept verbatim.
flatten-failed = Could not flatten annotations: { $error }

## Opening documents: chooser, progress, results and page navigation

open-chooser-title = Open PDF
open-accept = Open
open-not-local-file = The selected location is not a local file.
open-window-unavailable = The application window is unavailable.
open-blank-failed = Could not create a blank PDF.
open-busy = Opening PDF...
# $error (String) - technical detail from the renderer, kept verbatim.
open-failed = Could not open PDF: { $error }
open-no-pages = The PDF contains no pages.
# $page (Number) - one-based page number.
open-go-to-page = Go to page { $page }
# Document names shown on Organize's document card and used as the stem of
# exported and split file names, when the document has no file name of its own.
open-name-fallback = Opened PDF
open-name-sample = Sample document
open-name-untitled = Untitled document

## Unsaved-changes prompt (before closing a tab or the window)

open-unsaved-title = Unsaved changes
open-unsaved-detail-closing = The open document has changes that are not saved. Closing Vitela will discard them.
open-unsaved-cancel = Cancel
open-unsaved-discard = Discard
open-unsaved-save = Save
open-unsaved-kept = Kept the unsaved changes.

## Crash recovery: offered on startup when a previous session closed
## unexpectedly with unsaved changes

recovery-title = Recover unsaved changes?
# $name (String) - the document's name; $time (String) - when the copy was
# saved, already formatted for the user's locale.
recovery-detail = Vitela closed unexpectedly while “{ $name }” had unsaved changes. A copy saved at { $time } can be restored.
recovery-discard = Discard
recovery-restore = Restore
recovery-restored = Recovered the unsaved changes. Save the document to keep them.
recovery-kept = The recovered copy was kept for the next start.
recovery-unreadable = The recovered copy could not be opened and was discarded.
recovery-restore-failed = The recovered copy could not be opened right now. It was kept for the next start.
recovery-autosave-unavailable = Autosave is unavailable: unsaved changes cannot be written to the recovery folder. Save your work to keep it.

## Opening documents: password prompt for an encrypted PDF

open-password-title = Password required
open-password-cancel = Cancel
open-password-open = Open
open-password-busy = Opening password-protected PDF...
open-password-waiting = Waiting for the document password.
open-password-wrong = The password is incorrect. Try again.
open-password-cancelled = Password entry cancelled.

## Export images: refusals, dialog, folder and results
# Page-range parsing errors come from the core and stay English.

export-no-document = Open a PDF before exporting it.
export-no-pages = The PDF has no pages to export.
export-document-no-pages = This document has no pages to export.
export-dialog-title = Export pages as images
export-pages-label = Pages
export-all-pages = All pages
export-current-page = Current page
export-custom-pages = Pages
export-format-label = Format
export-resolution-label = Resolution (DPI)
export-cancel = Cancel
export-accept = Export
# $page (Number) - one-based page number; $dpi (Number) - chosen resolution.
export-page-too-large = Page { $page } is too large to render at { $dpi } DPI. Choose a lower resolution.
export-cancelled = Export cancelled.
export-chooser-title = Export images into folder
export-not-local-folder = The selected location is not a local folder.
# $count (Number) - pages being exported.
export-busy =
    { $count ->
        [one] Exporting { $count } page…
       *[other] Exporting { $count } pages…
    }
export-unfinished = The export did not finish.
# $count (Number) - pages written; $folder (String) - folder path.
export-summary =
    { $count ->
        [one] Exported { $count } page to { $folder }.
       *[other] Exported { $count } pages to { $folder }.
    }
# $error (String) - technical detail, kept verbatim.
export-prepare-failed = Could not prepare the document for export: { $error }
# $page (Number) - one-based page number; $error (String) - technical detail, kept verbatim.
export-page-failed = Page { $page } could not be exported: { $error }
# $name (String) - image file name; $error (String) - technical detail, kept verbatim.
export-write-failed = Could not write { $name }: { $error }

## Add watermark: refusals and dialog
# Page-range parsing errors come from the core and stay English.

watermark-no-document = Open a PDF before adding a watermark.
watermark-cancelled = Watermark cancelled.
watermark-dialog-title = Add watermark
watermark-kind-label = Stamp
watermark-kind-text = Text
watermark-kind-picture = Picture
watermark-text-label = Text
# Pre-filled in the text entry and stamped into the PDF as typed.
watermark-default-text = DRAFT
watermark-size-label = Size (pt)
watermark-choose-picture = Choose picture…
watermark-no-picture = No picture chosen
watermark-picture-label = Picture (PNG or JPEG)
watermark-scale-label = Size (% of page)
watermark-pages-label = Pages
watermark-all-pages = All pages
watermark-current-page = Current page
watermark-custom-pages = Pages
watermark-opacity-label = Opacity (%)
watermark-angle-label = Angle (degrees)
watermark-position-label = Position
watermark-over = Over the page content
watermark-under = Behind the page content
watermark-cancel = Cancel
watermark-accept = Add watermark
watermark-chooser-title = Choose watermark picture
watermark-chooser-accept = Choose
watermark-not-local-file = The selected location is not a local file.
# $path (String) - file path; $error (String) - technical detail, kept verbatim.
watermark-read-failed = Could not read { $path }: { $error }

## Add watermark: validation and results

watermark-no-pages = This document has no pages to stamp.
watermark-text-required = Type the text to stamp on the pages.
watermark-picture-required = Choose a PNG or JPEG picture to stamp on the pages.
# $page (Number) - one-based page number.
watermark-no-such-page = This document has no page { $page }.
# $character (String) - the first character the stamp font cannot show.
watermark-font-gap = The watermark font cannot show “{ $character }”. Use Latin letters, digits and punctuation.
watermark-invalid-picture = That file could not be read as a PNG or JPEG picture. Choose another one.
watermark-not-recordable = This watermark cannot be added to these pages.
# $count (Number) - pages stamped.
watermark-summary =
    { $count ->
        [one] Watermark added to { $count } page.
       *[other] Watermark added to { $count } pages.
    }

## Shared refusals: document permissions and editable-model availability

refusal-text-forbidden = This document does not permit copying or extracting its text.
refusal-text-unreadable = This document's permissions could not be read, so its text cannot be extracted.
refusal-annotation-forbidden = This document does not permit annotation changes.
refusal-annotation-model-unavailable = This document could not be prepared for annotation changes.
refusal-content-forbidden = This document does not permit content changes.
refusal-content-model-unavailable = This document could not be prepared for content changes.
refusal-assembly-forbidden = This document does not permit adding, removing or reordering its pages.
refusal-assembly-unreadable = This document's permissions could not be read, so its pages cannot be changed.
refusal-print-forbidden = This document does not permit printing.
refusal-rewrite-needs-passwords = Changing this encrypted document's pages rewrites the whole file, which needs both its user and owner passwords. Reopen it with both to continue.
refusal-rewrite-unsupported-encryption = This document's encryption cannot yet be reproduced when the file is rewritten, so its pages cannot be changed.
refusal-page-no-longer-present = That page is no longer part of the document.

## Annotate: tool buttons and controls

annotate-tool-highlight = Highlight
annotate-tool-underline = Underline
annotate-tool-strikeout = Strikeout
annotate-tool-ink = Ink
annotate-tool-note = Note
annotate-tool-text-box = Text box
annotate-tool-shape = Shape
annotate-tool-stamp = Stamp
annotate-previous = Previous annotation
annotate-nudge = Nudge
annotate-grow = Grow
annotate-recent-colors = Recent colors
annotate-recent-colors-tooltip = Apply a color you used recently to the selected annotation
annotate-stroke-width = Stroke width
annotate-opacity = Opacity
annotate-dash = Line style
annotate-dash-solid = Solid
annotate-dash-dashed = Dashed
annotate-dash-dotted = Dotted
annotate-drawing-style-tooltip = For the next ink or shape you draw
annotate-smooth = Smooth strokes
annotate-smooth-tooltip = Smooth and simplify each ink stroke when you finish drawing it, keeping it within about 1.5 pt of what you drew
annotate-edit-text = Edit text
annotate-delete = Delete
annotate-keep-tool = Keep tool selected
annotate-keep-tool-tooltip = Keep the annotation tool armed after each placement, until you pick another tool, click it again, or press Escape
annotate-color-title = Choose annotation color

## Annotate: the selected annotation's Appearance card

annotate-appearance-title = Appearance
annotate-appearance-color = Color
annotate-appearance-text-color = Text color
# $caption (String) - annotate-appearance-color or annotate-appearance-text-color; $color (String) - its #RRGGBB value.
annotate-appearance-color-name = { $caption }: { $color }
annotate-appearance-font = Font
annotate-appearance-size = Size
annotate-appearance-opacity-name = Opacity, in percent
annotate-appearance-width-name = Stroke width, in points
annotate-appearance-size-name = Text size, in points
annotate-appearance-opacity-invalid = Opacity is a whole number from 1 to 100. The field was put back.
annotate-appearance-width-invalid = Stroke width is a whole number of points from 1 to 255. The field was put back.
annotate-appearance-size-invalid = Text size is a number of points from 4 to 400. The field was put back.
annotate-appearance-text-no-room = The text would not fit in its box, and the box cannot grow enough where it is. Make it larger or move it first. Nothing was changed.

## Annotate: the annotation's right-click menu

annotate-menu-edit = Edit
annotate-menu-recolor = Recolor
annotate-menu-other-color = Other color…
annotate-menu-duplicate = Duplicate
annotate-color-yellow = Yellow
annotate-color-green = Green
annotate-color-blue = Blue
annotate-color-pink = Pink
annotate-color-red = Red
annotate-menu-no-text = This annotation has no text to edit.
annotate-menu-file-text = This comment came with the file, and its text can't be changed here.
annotate-menu-no-color = This annotation's color can't be changed.
annotate-menu-no-thread = Only notes and commented highlights take replies.
annotate-menu-lock-comments-only = Only comments can be locked.

## Annotate: status messages and refusals

# $tool (String) - the localized tool name (annotate-tool-*).
annotate-tool-armed = { $tool } armed — drag on a page to place it.
annotate-tool-disarmed = { $tool } disarmed.
annotate-markup-applied = { $tool } applied to the selected text. Changes are pending save.
annotate-added = { $tool } added. Changes are pending save.
annotate-not-markup = { $tool } does not mark up text.
# $error (String) - technical detail from the image decoder, kept verbatim.
annotate-image-unusable = Could not use the image: { $error }
annotate-stamp-added = Image stamp added. Changes are pending save.
annotate-undone = Edit undone.
annotate-redone = Edit redone.
annotate-undone-pending = Edit undone. Changes are pending save.
annotate-redone-pending = Edit redone. Changes are pending save.
annotate-edited = Annotation edited. Changes are pending save.
annotate-deleted = Annotation deleted. Changes are pending save.
annotate-comment-locked = This comment is locked. Unlock it to delete it.
annotate-comment-certified = This document's certification does not allow changing its comments.
annotate-comment-locked-change = This comment is locked. Unlock it to change it.
annotate-unsupported = Vitela can't make this change to this annotation.
annotate-duplicated = Annotation duplicated. Changes are pending save.
# $id (Number) - the annotation's internal number.
annotate-selected = Selected annotation { $id }.
annotate-moved = Annotation moved. Changes are pending save.
annotate-resized = Annotation resized. Changes are pending save.
annotate-color-stale = Color selection is no longer current.
annotate-restyled = Annotation restyled. Changes are pending save.
annotate-ink-needs-drag = Drag to draw an ink annotation.
annotate-note-needs-text = Type the note's text before adding it.
annotate-no-document = Open a PDF before editing annotations.
annotate-selection-gone = The selected annotation no longer exists.
annotate-select-first = Select an annotation first.
annotate-drag-unsupported = That annotation cannot be changed this way.

## Annotate: note and text box dialogs

annotate-note-canceled = Note placement canceled.
annotate-note-no-dialog = Could not open the note dialog.
# $page (Number) - one-based page number.
annotate-note-title = Add note — page { $page }
annotate-note-text = Note text
annotate-dialog-cancel = Cancel
annotate-dialog-add = Add
annotate-dialog-save = Save
annotate-dialog-text = Text
annotate-note-added = Text note added. Changes are pending save.
annotate-text-box-add-canceled = Text box placement canceled.
annotate-text-box-edit-canceled = Text box edit canceled.
annotate-text-box-needs-text = Type the text box's text before adding it.
annotate-text-box-too-small = That text box is too small.
annotate-text-box-select-first = Select a text box first.
annotate-text-box-document-changed = The document changed while the dialog was open; nothing was added.
annotate-text-box-no-dialog = Could not open the text box dialog.
annotate-text-box-unchanged = Text unchanged.
# $character (String) - the first character the text box font cannot show.
annotate-text-box-encoding-gap = The character '{ $character }' can't be used in a text box: it is drawn in Helvetica, which only covers Western European text. Remove it and try again.
# $page (Number) - one-based page number.
annotate-text-box-add-title = Add text box — page { $page }
annotate-text-box-edit-title = Edit text box
annotate-text-box-added = Text box added. Changes are pending save.
annotate-text-box-edited = Text box edited. Changes are pending save.

## Edit PDF: content edit results and refusals

edit-no-window = The application window is unavailable.
edit-text-deleted = Text deleted.
edit-text-moved-unsaved = This text was moved and not yet saved — save and reopen before retyping it.
edit-text-edit-unavailable = This text is part of an unsaved edit that is no longer available — save and reopen before editing it again.
edit-text-updated = Text updated.
edit-text-inserted = Text inserted.
edit-insertion-not-deletable = This text hasn't been saved yet — undo the insertion to remove it.
edit-cancelled = Edit cancelled.
edit-text-retyped-unsaved = This text has an unsaved edit — save the document before moving it.
edit-save-first = There is already an unsaved edit here. Save the document before changing it again.
edit-save-first-other-edits = It can't be done before saving because this document also has unsaved annotation, form or page changes.
edit-save-first-imported = It can't be done before saving because pages were added from another PDF.
edit-save-first-encrypted = It can't be done before saving because this document is password-protected.
edit-save-first-signed = It can't be done before saving because this document is digitally signed.
edit-no-text-there = There is no text there to edit.
edit-open-to-edit = Open a PDF to edit its content.
edit-open-to-copy = Open a PDF to copy its content.
edit-text-moved = Text moved.
edit-image-moved = Image moved.
edit-image-resized = Image resized.
edit-image-deleted = Image deleted.
edit-replace-image-title = Replace image
edit-replace-image-accept = Replace
edit-not-local-file = The selected location is not a local file.
# $path (String) - file path; $error (String) - technical detail, kept verbatim.
edit-read-failed = Could not read { $path }: { $error }
edit-image-replaced = Image replaced.
edit-image-files = Image files
edit-insert-image-title = Insert image
edit-insert-image-accept = Insert
# $error (String) - technical detail from the image decoder, kept verbatim.
edit-image-unusable = Could not use the image: { $error }
edit-image-inserted = Image inserted.
edit-shape-moved = Shape moved.
edit-shape-resized = Shape resized.
edit-shape-deleted = Shape deleted.

## Edit PDF: multi-select and content clipboard

# $count (Number) - selected items.
edit-multi-selected =
    { $count ->
        [one] { $count } item selected — drag to move, Delete removes, Esc clears.
       *[other] { $count } items selected — drag to move, Delete removes, Esc clears.
    }
edit-multi-nothing = Nothing there to select.
edit-multi-moved = Selection moved.
edit-multi-deleted = Selection deleted.
edit-multi-cleared = Selection cleared.
# $count (Number) - items placed on the content clipboard.
edit-clipboard-copied =
    { $count ->
        [one] Copied { $count } item.
       *[other] Copied { $count } items.
    }
edit-clipboard-cut =
    { $count ->
        [one] Cut { $count } item.
       *[other] Cut { $count } items.
    }
edit-clipboard-paste-off-page = Content can only be pasted onto a page of the document.
edit-clipboard-pasted = Pasted.
# $count (Number) - items the duplicate copied.
edit-clipboard-duplicated =
    { $count ->
        [one] Duplicated { $count } item. Changes are pending save.
       *[other] Duplicated { $count } items. Changes are pending save.
    }

## Edit PDF: the selection repeated on other pages

edit-menu-repeat = Repeat on other pages…
edit-menu-repeat-needs = This document has no other page to repeat on.
edit-repeat-title = Repeat on other pages
edit-repeat-pages = Pages that get a copy
edit-repeat-all = All other pages
edit-repeat-odd = Odd pages
edit-repeat-even = Even pages
edit-repeat-range = Pages
edit-repeat-cancel = Cancel
edit-repeat-accept = Repeat
edit-repeat-cancelled = Nothing was repeated.
# $count (Number) - pages that get a copy with the choice made so far.
edit-repeat-count =
    { $count ->
        [one] { $count } page will get a copy.
       *[other] { $count } pages will get a copy.
    }
edit-repeat-no-other = That leaves no page other than the one the selection is on.
edit-repeat-range-empty = Type which pages get a copy, for example 1-3,7.
edit-repeat-range-open = A range needs a page number on both sides, for example 1-3.
# $text (String) - what was typed where a page number belongs.
edit-repeat-range-number = “{ $text }” is not a page number.
# $from (Number), $to (Number) - the two ends as typed.
edit-repeat-range-order = The range { $from }-{ $to } goes backwards.
# $page (Number) - the page typed. $count (Number) - pages in the document.
edit-repeat-range-past =
    { $count ->
        [one] This document has { $count } page, so page { $page } does not exist.
       *[other] This document has { $count } pages, so page { $page } does not exist.
    }
# $page (Number) - the first page that cannot take a copy, in these four.
edit-repeat-outside = The copy would not fit on page { $page }, so nothing was repeated. Leave that page out or move the selection.
edit-repeat-turned = Page { $page } is turned differently from this one, so nothing was repeated. Leave that page out or turn it to match.
edit-repeat-unsaved = Page { $page } was added and is not saved yet, so nothing was repeated. Save the document first or leave that page out.
edit-repeat-unreadable = The content of page { $page } could not be read, so nothing was repeated. Leave that page out.
edit-repeat-changed = The document changed while this was open, so nothing was repeated. Close this and try again.
# $count (Number) - pages that got a copy.
edit-repeat-did =
    { $count ->
        [one] Repeated on { $count } page. Changes are pending save.
       *[other] Repeated on { $count } pages. Changes are pending save.
    }

## Forms: toolbar, field kinds and fill panel

forms-kind-text = Text field
forms-kind-checkbox = Checkbox
forms-kind-radio-group = Radio group
forms-kind-dropdown = Dropdown
forms-edit-mode = Edit forms
forms-color = Color
forms-delete-field = Delete field
forms-fill-placeholder = Open a PDF with form fields to fill them in, or place one in Edit forms mode.
forms-heading-fields = Form fields
forms-heading-style = Field style
forms-heading-fill = Fill fields
forms-none-choice = (none)
forms-unsupported-field = Unsupported field
forms-field-updated = Form field updated.

## Forms: edit mode and field results

forms-value-set = Field value set. Changes are pending save.
forms-renamed = Field renamed. Changes are pending save.
forms-selection-gone = The selected form field no longer exists.
forms-mode-armed = Edit forms armed — pick a field type to place, or click an existing field to select it.
forms-mode-disarmed = Edit forms disarmed.
# $kind (String) - the localized field kind (forms-kind-*).
forms-kind-armed = { $kind } armed — drag on the page to place it.
forms-mode-armed-select = Edit forms armed — click an existing field to select it.
forms-no-document = Open a PDF before editing form fields.
forms-deleted = Field deleted. Save to keep the change, or undo to bring it back.
forms-added = { $kind } added. Changes are pending save.
forms-moved = Field moved. Changes are pending save.
forms-resized = Field resized. Changes are pending save.
forms-restyled = Field restyled. Changes are pending save.
forms-color-title = Choose field color
forms-color-stale = Color selection is no longer current.

## Viewer: dropping and pasting files

drop-not-local = Only local PDF and image files can be dropped.
paste-open-first = Open a PDF before pasting an image.
paste-no-image = Clipboard does not contain a bitmap image.
drop-page-not-ready = The page is not ready for image placement.
drop-loading = Loading dropped file...
drop-unsupported = Dropped file is neither a PDF nor a supported image.
# $error (String) - technical detail from the file system, kept verbatim.
drop-read-failed = Could not read dropped file: { $error }
drop-images-one-at-a-time = Drop one image at a time to place it on a page.
drop-image-on-page = Drop an image directly onto an open PDF page.

## Viewer: printing

print-open-first = Open a PDF before printing.
print-preparing = Preparing to print…
# $error (String) - technical detail, kept verbatim.
print-prepare-failed = Could not prepare the document for printing: { $error }
print-prepare-stopped = Could not prepare the document for printing.
print-no-pages = The PDF has no pages to print.
print-failed = Printing failed.
# $error (String) - technical detail from GTK, kept verbatim.
print-error = Could not print: { $error }

## Viewer: page rendering status

# $first, $last, $total (Number) - one-based visible page range and page count.
render-showing-pages = Showing pages { $first }-{ $last } of { $total }.
editor-page-dimensions = Page size (width × height)
# $page, $total (Number) - one-based first page on screen and page count.
editor-footer-page = Page { $page } of { $total }
editor-footer-page-tooltip = First page on screen
editor-rulers = Rulers
editor-rulers-tooltip = Show horizontal and vertical page rulers
editor-guides-ruler-tooltip = Drag onto the page to add a guide
editor-guides-clear = Clear guides
editor-guides-clear-tooltip = Remove every ruler guide from this document
editor-grid = Grid
# $spacing (String) - grid spacing; $unit (String) - unit symbol such as mm or in.
editor-grid-enabled = Grid · { $spacing } { $unit }
editor-grid-show = Show page grid
editor-grid-snap = Snap to grid
editor-pointer-tooltip = Pointer position on the PDF page
# $x, $y (String) - pointer position; $unit (String) - unit symbol such as mm or in.
editor-pointer-coordinates = X: { $x } { $unit } · Y: { $y } { $unit }
editor-edge-snap = Snap to content edges
editor-effective-zoom = Effective zoom
# Footer save state of the active document, shown at all times.
save-state-saved = Saved
save-state-unsaved = Unsaved changes
save-state-saving = Saving…
# A document with no file behind it (a new blank document, a sample) and no changes.
save-state-not-saved-yet = Not saved yet
save-state-tooltip = Whether the document matches its file
editor-spacing-overlay = Show object spacing while dragging
# $unit (String) - unit symbol such as mm or in.
editor-grid-spacing = Spacing ({ $unit })
editor-page-center = Show page center lines
# $unit (String) - unit symbol such as mm or in.
editor-page-margin = Show margins ({ $unit })
editor-measure-distance = Drag to measure distance
editor-measure-area = Drag to measure rectangular area
editor-measure-polygon = Click polygon corners · Esc to clear
editor-measure-angle = Angle: point, vertex, point · Esc to clear
# $unit (String) - unit symbol such as mm or in.
editor-calibrate = Drag reference ({ $unit })
editor-unit = Units
editor-unit-mm = Millimetres (mm)
editor-unit-cm = Centimetres (cm)
editor-unit-in = Inches (in)
editor-unit-pt = Points (pt)
editor-scale-reset = Reset scale to 1:1
editor-scaled = scaled
editor-measure-crossing = Edges cross
# $page (Number) - one-based page number.
render-page-too-large = Page { $page } cannot be rendered safely at this size.
# $page, $total (Number) - one-based page and page count; $error (String) - renderer detail, kept verbatim.
render-page-failed = Could not render page { $page } of { $total }: { $error }
render-sharpen-failed = Could not sharpen page { $page } of { $total }: { $error }
# $page (Number) - one-based page; $returned, $requested (Number) - tile counts.
render-tile-mismatch = Page { $page } returned { $returned } tiles for { $requested } requested.

## Viewer: text selection

selection-copy-empty = Select some text before copying.
# $count (Number) - characters copied.
selection-copied =
    { $count ->
        [one] Copied { $count } character to the clipboard.
       *[other] Copied { $count } characters to the clipboard.
    }

## Command palette (B27)

palette-title = Command palette
palette-search-placeholder = Search commands…
palette-no-results = No command matches.
palette-nothing-to-undo = Nothing to undo.
palette-nothing-to-redo = Nothing to redo.
palette-rotate-all-right = Rotate all pages right
palette-rotate-all-left = Rotate all pages left

## Command palette search synonyms (B27 T-231): space-separated words a
## user might type for each command, matched alongside its label.

palette-mode-home-keywords = start welcome recent files
palette-mode-edit-keywords = change modify content text image retype
palette-mode-annotate-keywords = comment markup review notes
palette-mode-organize-keywords = pages reorder arrange delete move thumbnails
palette-mode-sign-keywords = signature certificate fill forms
palette-mode-protect-keywords = password encrypt lock security permissions
palette-file-open-keywords = load browse document
palette-file-new-keywords = create empty document
palette-file-save-keywords = keep write download
palette-file-save-as-keywords = copy rename duplicate another
palette-file-print-keywords = printer paper
palette-file-close-tab-keywords = tab file window
palette-edit-undo-keywords = revert back cancel
palette-edit-redo-keywords = repeat again
palette-edit-find-keywords = search look locate text
palette-annotate-highlight-keywords = marker mark color yellow
palette-annotate-underline-keywords = line under mark
palette-annotate-strikeout-keywords = strikethrough cross out line
palette-annotate-ink-keywords = draw pen pencil freehand
palette-annotate-note-keywords = comment sticky popup
palette-annotate-text-box-keywords = type write free text label
palette-annotate-shape-keywords = rectangle square circle ellipse line arrow
palette-annotate-stamp-keywords = approved seal image
palette-forms-text-keywords = input form field
palette-forms-checkbox-keywords = tick check box form field
palette-forms-radio-group-keywords = option button choice form field
palette-forms-dropdown-keywords = list select combo choice form field
palette-document-export-images-keywords = png jpeg jpg picture convert
palette-document-export-comments-markdown-keywords = review notes report list md text
palette-document-export-comments-csv-keywords = review notes report list spreadsheet excel table
palette-document-flatten-annotations-keywords = flat burn bake markup final
palette-document-watermark-keywords = stamp logo overlay background
palette-document-compress-keywords = reduce shrink size smaller optimize
palette-pages-add-pdfs-keywords = merge combine import insert
palette-pages-extract-keywords = pages selection separate
palette-pages-split-keywords = pages separate divide cut
palette-pages-rotate-all-right-keywords = rotate turn clockwise orientation landscape portrait
palette-pages-rotate-all-left-keywords = rotate turn anticlockwise counterclockwise orientation landscape portrait
palette-sign-certificate-file-keywords = signature digital pfx p12
palette-sign-token-keywords = signature smart card digital
palette-sign-system-certificate-keywords = signature digital installed
palette-sign-draw-keywords = signature handwritten initials

## Document tabs: the strip, closing a tab and the switching refusals

tabs-strip = Open documents
tabs-close = Close document
tabs-close-tooltip = Close
# $name (String) - the document's file name.
tabs-close-named = Close { $name }
# $name (String) - the document's file name.
tabs-tab-unsaved = { $name }, unsaved changes
# $name (String) - the active document's file name.
tabs-window-title = { $name } — Vitela
# $name (String) - the active document's file name, which has unsaved changes.
tabs-window-title-unsaved = • { $name } — Vitela
# $name (String) - the document's file name.
tabs-closed = Closed { $name }.
tabs-busy = Wait for the current operation on this document to finish before switching or closing tabs.
tabs-dialog-open = Close the open dialog before switching or closing tabs.
tabs-finish-editing = Finish or cancel the text you are editing first.
tabs-gone = That tab is no longer open.
tabs-no-document = No document is open.
tabs-unsaved-detail-closing = This document has changes that are not saved. Closing it will discard them.
tabs-path-open-elsewhere = That file is open in another tab. Close that tab first, or choose another name.
# $name (String) - the document's file name.
tabs-opened-in-background = Opened { $name } in a new tab.
tabs-document-changed = The document this was for is no longer the active tab. Nothing was changed.
job-document-changed = The document changed while this was running, so its result was not used.
tabs-close-held = Vitela stayed open: a document is still being worked on. Close the window again once it finishes.
tabs-reload-skipped = The document was not reloaded because it changed while it was being read.
tabs-unsaved-detail-reloading = This document has changes that are not saved. Reading it again from disk will discard them.
tabs-path-being-written = That file is still being written. Open it again once the save has finished.

## Keyboard shortcuts window (F1), and the commands that gained a key with it

# Modifier key names, as printed on keyboards. Every shortcut shown — in a
# tooltip, the command palette and this window — is these in the order
# Ctrl, Alt, Shift, then the key, joined by "+" (e.g. "Ctrl+Shift+S").
# The shell adds the key to a tooltip through shortcut-tooltip below:
# never type a key into a tooltip message.
shortcut-modifier-ctrl = Ctrl
shortcut-modifier-alt = Alt
shortcut-modifier-shift = Shift
# The tooltip of a control that has a key. { $label } is the control's own
# tooltip message; { $keys } is its key as printed above, e.g. "Ctrl+Shift+S".
shortcut-tooltip = { $label } ({ $keys })

shortcuts-group-file = File
shortcuts-group-edit = Edit
shortcuts-group-find = Find
shortcuts-group-view = View
shortcuts-group-navigate = Navigate
shortcuts-group-window = Window
shortcuts-quit = Quit
shortcuts-cut = Cut
shortcuts-copy = Copy
shortcuts-paste = Paste
shortcuts-delete = Delete the selection
shortcuts-duplicate = Duplicate the selection
shortcuts-retype = Retype the selected text
shortcuts-escape = Cancel the tool or clear the selection
shortcuts-zoom-reset = Actual size
shortcuts-toggle-pages = Show or hide the pages panel
shortcuts-toggle-tools = Show or hide the tools panel
shortcuts-show-annotations = Show or hide annotations
shortcuts-fullscreen = Full screen
shortcuts-page-down = Scroll down one screen
shortcuts-page-up = Scroll up one screen
shortcuts-first-page = Go to the first page
shortcuts-last-page = Go to the last page
shortcuts-scroll-up = Scroll up
shortcuts-scroll-down = Scroll down
shortcuts-scroll-left = Scroll left
shortcuts-scroll-right = Scroll right
shortcuts-next-page = Go to the next page
shortcuts-previous-page = Go to the previous page
shortcuts-pan = Drag the page
# Keys as the user reads them: the Space key held while dragging with the mouse.
shortcuts-pan-keys = Space + drag
shortcuts-nudge = Move the selection by 1 pt
# Keys as the user reads them: any arrow key, while an object is selected on the page.
shortcuts-nudge-keys = Arrow keys
shortcuts-nudge-far = Move the selection by 10 pt
# Keys as the user reads them: Shift held with any arrow key.
shortcuts-nudge-far-keys = Shift + arrow keys
shortcuts-drag-duplicate = Drop a copy of the selection where the drag ends
# Keys as the user reads them: the Control key held while dragging a selected object with the mouse.
shortcuts-drag-duplicate-keys = Ctrl + drag
drag-cancelled = Drag cancelled.
nudge-off-page = The selection cannot leave the page.
shortcuts-next-tab = Next document
shortcuts-move-page-earlier = Move the page earlier in Organize
shortcuts-move-page-later = Move the page later in Organize
shortcuts-previous-tab = Previous document
tabs-no-other-document = No other document is open.
palette-file-next-tab-keywords = tab switch forward
palette-file-previous-tab-keywords = tab switch back
palette-file-quit-keywords = exit close window leave
palette-edit-find-next-keywords = search again forward result
palette-edit-find-previous-keywords = search back prior
palette-view-zoom-in-keywords = bigger enlarge magnify closer
palette-view-zoom-out-keywords = decrease away farther minus
palette-view-actual-size-keywords = zoom 100 reset real original
palette-view-fit-width-keywords = zoom wide window
palette-view-fit-page-keywords = zoom whole entire window
palette-view-full-screen-keywords = fullscreen maximize window
# No "page" here: the labels already say it, and the palette's "page" search
# must stay narrow. No "left" either: its "f" made "pdf" match the panel.
palette-view-go-to-page-keywords = jump goto number navigate
palette-view-pages-panel-keywords = sidebar navigator rail
palette-view-tools-panel-keywords = sidebar properties
palette-view-annotations-keywords = hide markup comments highlights clean view
palette-help-shortcuts-keywords = keys hotkeys help accelerators
# Right-click menus (context_menu): a tab's, a block card's in Organize and a
# page's on the canvas. A page card's and an annotation's reuse the labels of
# the buttons they stand for.
tabs-menu-close = Close
tabs-menu-close-others = Close other tabs
tabs-menu-close-right = Close tabs to the right
tabs-menu-reveal = Reveal in file manager
tabs-menu-copy-path = Copy file path
tabs-menu-no-other-tabs = No other tabs are open.
tabs-menu-no-tabs-right = No tabs are open to the right of this one.
tabs-menu-no-file = This document has not been saved to a file yet.
tabs-menu-file-missing = The file is no longer on disk.
tabs-path-copied = Copied the path of { $name }.
tabs-revealed = Showed { $name } in the file manager.
tabs-folder-opened = Opened the folder holding { $name }.
tabs-reveal-failed = Could not show { $name }: { $reason }
organize-menu-move-up = Move up
organize-menu-move-down = Move down
organize-menu-rotate-left = Rotate left
organize-menu-rotate-right = Rotate right
organize-menu-delete = Delete
page-menu-export-images = Export as images…
page-menu-organize = Organize pages
page-menu-add-note = Add note…
page-menu-edit-text = Edit text
page-menu-insert-text = Insert text
page-menu-insert-image = Insert image…
page-menu-paste-empty = The clipboard holds no picture to paste.
page-menu-insert-blank = Insert blank page
page-menu-insert-blank-before = Before this page
page-menu-insert-blank-after = After this page
page-menu-duplicate-page = Duplicate page
page-menu-extract-page = Extract page…
page-menu-delete-page = Delete page
page-menu-delete-last-page = A document needs at least one page.
page-menu-duplicate-unsaved = Save first: the copy is made from the saved page, without unsaved edits.
page-menu-duplicate-no-source = The document this page came from is no longer open.
page-menu-duplicate-refused = This page cannot be copied: { $reason }
page-menu-duplicate-failed = Could not duplicate the page.
page-menu-insert-blank-failed = Could not insert a blank page.
page-menu-page-ids-exhausted = This document cannot hold any more pages.
page-menu-inserted-blank-before = Inserted a blank page before page { $page }.
page-menu-inserted-blank-after = Inserted a blank page after page { $page }.
page-menu-duplicated-page = Duplicated page { $page }.

# Comments column (comments panel spec §3)
editor-comments = Comments
comments-column = Comments
comments-title = Comments ({ $count })
comments-position = Comment { $index } of { $count }
comments-previous = Previous comment
comments-next = Next comment
comments-search = Search comments
comments-search-count = { $shown } of { $count }
comments-search-empty = No comments match your search.
comments-filter = Filter
comments-filter-active = Filter ({ $count })
comments-filter-tooltip = Filter comments by author, page, color and type
comments-filter-active-label = Filter comments, { $count } active
comments-filter-clear = Clear filters
comments-filter-empty = No comments match the filters.
comments-filter-author = Author
comments-filter-no-author = No author
comments-filter-page = Page
comments-filter-page-number = Page { $page }
comments-page-heading =
    { $count ->
        [one] Page { $page } · 1 comment
       *[other] Page { $page } · { $count } comments
    }
comments-page-heading-label =
    { $count ->
        [one] Page { $page }, 1 comment. Go to page { $page }
       *[other] Page { $page }, { $count } comments. Go to page { $page }
    }
comments-page-heading-tooltip = Go to page { $page }
comments-filter-color = Color
comments-filter-color-swatch = Color { $color }
comments-filter-type = Type
comments-kind-note = Note
comments-kind-highlight = Highlight
comments-kind-underline = Underline
comments-kind-strikeout = Strikeout
comments-kind-ink = Ink
comments-kind-shape = Shape
comments-kind-free-text = Free text
comments-kind-stamp = Stamp
comments-kind-other = Other
comments-replies =
    { $count ->
        [one] { $count } reply
       *[other] { $count } replies
    }
comments-resolved = Resolved
comments-locked = Locked against accidental changes
comments-resolve = Resolve
comments-reopen = Reopen
comments-more = More actions
comments-edit = Edit
comments-copy = Copy text
comments-lock = Lock
comments-unlock = Unlock
comments-lock-tooltip = Protects the comment against accidental changes. Anyone can unlock it; it is not a signature.
comments-delete-thread = Delete thread
comments-reply = Reply
comments-save = Save
comments-cancel = Cancel
comments-read-only = Comments from an added PDF cannot be changed.
comments-gone = This comment no longer exists.
comments-did-resolve = Comment resolved.
comments-did-reopen = Comment reopened.
comments-did-reply = Reply added.
comments-did-edit = Comment edited.
comments-did-lock = Comment locked.
comments-did-unlock = Comment unlocked.
comments-did-delete = Comment thread deleted.
comments-did-copy = Comment text copied.
comments-bulk-delete-all = Delete all comments
comments-bulk-delete-shown = Delete shown comments
comments-bulk-delete = Delete
comments-bulk-confirm =
    { $count ->
        [one] Delete 1 comment?
       *[other] Delete { $count } comments?
    }
comments-bulk-confirm-detail = Their replies are deleted too. You can undo this.
comments-bulk-confirm-kept =
    { $count ->
        [one] 1 comment that cannot be deleted will be kept.
       *[other] { $count } comments that cannot be deleted will be kept.
    }
comments-bulk-did-delete =
    { $count ->
        [one] 1 comment deleted.
       *[other] { $count } comments deleted.
    }
comments-bulk-none = None of the shown comments can be deleted.
comments-bulk-kept-locked =
    { $count ->
        [one] 1 locked comment was not deleted.
       *[other] { $count } locked comments were not deleted.
    }
comments-bulk-kept-certified =
    { $count ->
        [one] 1 comment was kept: the document's certification does not allow changing it.
       *[other] { $count } comments were kept: the document's certification does not allow changing them.
    }
comments-bulk-kept-read-only =
    { $count ->
        [one] 1 comment from an added PDF was kept: it cannot be changed.
       *[other] { $count } comments from an added PDF were kept: they cannot be changed.
    }
comments-export = Export summary
comments-export-markdown = Markdown (.md)…
comments-export-csv = CSV spreadsheet (.csv)…
comments-export-palette-markdown = Export comment summary as Markdown
comments-export-palette-csv = Export comment summary as CSV
comments-flatten = Flatten annotations into a copy…
comments-flatten-palette = Flatten annotations into a copy
comments-export-scope-title = Export which comments?
comments-export-scope-detail = The search and filters show { $shown } of { $count } comments.
comments-export-scope-shown = Shown ({ $shown })
comments-export-scope-all = All ({ $count })
comments-export-chooser-title = Export comment summary
comments-export-accept = Export
comments-export-filter-markdown = Markdown
comments-export-filter-csv = CSV
comments-export-file-name = { $stem }-comments
comments-export-cancelled = Comment summary not exported.
comments-export-replace-title = Replace existing file?
comments-export-did =
    { $count ->
        [one] Summary of 1 comment saved to { $file }.
       *[other] Summary of { $count } comments saved to { $file }.
    }
comments-export-failed = Could not write { $file }: { $error }
comments-export-none = There are no comments to export.
comments-export-no-document = Open a document to export its comments.
comments-export-heading = Comments on { $document }
comments-export-count-all =
    { $count ->
        [one] 1 comment.
       *[other] { $count } comments.
    }
comments-export-count-shown = { $shown } of { $count } comments: the ones the search and filters show.
comments-export-open = Open
comments-export-no-text = (no text)
comments-export-color = Color: { $color }
comments-export-thread = Thread
comments-export-page = Page
comments-export-type = Type
comments-export-entry = Entry
comments-export-entry-comment = Comment
comments-export-entry-reply = Reply
comments-export-author = Author
comments-export-date = Date
comments-export-color-column = Color
comments-export-status = Status
comments-export-text = Text
comments-date-today = Today, { $time }
comments-date-yesterday = Yesterday
comments-date-day = { $day } { $month }
comments-date-day-year = { $day } { $month } { $year }
comments-month =
    { $month ->
        [1] Jan
        [2] Feb
        [3] Mar
        [4] Apr
        [5] May
        [6] Jun
        [7] Jul
        [8] Aug
        [9] Sep
        [10] Oct
        [11] Nov
       *[12] Dec
    }
