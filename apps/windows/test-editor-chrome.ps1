param([switch]$TestComputerSigning)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
. (Join-Path $PSScriptRoot 'Tests\UiTestLanguage.ps1')
$processes = @(Get-Process Pdf.Windows -ErrorAction SilentlyContinue)
if ($processes.Count -ne 1) { throw 'Start exactly one Pdf.Windows instance with the built-in sample open.' }
$window = [System.Windows.Automation.AutomationElement]::FromHandle($processes[0].MainWindowHandle)
Assert-VitelaSpeaksEnglish $window

function Find-Element([string]$Id) {
    return $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::AutomationIdProperty, $Id))
}

$returnButton = Find-Element 'ReturnToDocumentButton'
if ($null -ne $returnButton -and -not $returnButton.Current.IsOffscreen) {
    $returnButton.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 500
}
$title = Find-Element 'DocumentTitle'
if ($null -eq $title -or $title.Current.IsOffscreen -or $title.Current.Name -ne 'Vitela sample.pdf') {
    throw 'This smoke test requires the built-in sample, not a user document.'
}

foreach ($entry in @(
    @('OpenButton', "Open PDF$([char]0x2026)"), @('OpenSampleButton', 'Open sample'),
    @('SaveButton', "Save as$([char]0x2026)"), @('PrintButton', 'Print'), @('ExportImagesButton', 'Export images'),
    @('UndoButton', 'Undo'), @('RedoButton', 'Redo'),
    @('PageField', 'Go to page'),
    @('ZoomOutButton', 'Zoom out'), @('ZoomMenuButton', 'Zoom level'), @('ZoomInButton', 'Zoom in'),
    @('FitWidthButton', 'Fit width'), @('FitPageButton', 'Fit page'),
    @('PagesPanelButton', 'Pages'), @('ToolsPanelButton', 'Tools'),
    @('FindDocumentButton', 'Find in document'))) {
    $element = Find-Element $entry[0]
    if ($null -eq $element -or $element.Current.IsOffscreen -or $element.Current.Name -ne $entry[1]) {
        throw "Missing or inaccessible toolbar command: $($entry[0])"
    }
}
if ((Find-Element 'UndoButton').Current.IsEnabled -or (Find-Element 'RedoButton').Current.IsEnabled) {
    throw 'History commands must be disabled for an unchanged sample.'
}
'PASS Compact toolbar accessible names, visibility and empty-history gates'

function Read-Text([string]$Id) {
    (Find-Element $Id).GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern).DocumentRange.GetText(-1)
}
# Linux's editor_toolbar.rs readouts: a page number field beside "of total", and a bare percentage.
$pageNumber = (Find-Element 'PageField').GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value
if ($pageNumber -notmatch '^\d+$') { throw "Page field must hold a page number: $pageNumber" }
if ((Read-Text 'PageTotal') -notmatch '^of \d+$') { throw "Page total must read 'of N': $(Read-Text 'PageTotal')" }
if ((Read-Text 'ZoomLevel') -notmatch '^\d+%$') { throw "Zoom indicator must read 'N%': $(Read-Text 'ZoomLevel')" }
'PASS Page and zoom indicators use the Linux readout'

# The mode bar picks the tools page; Protect is a plain button and never the checked tab.
$modes = @('Home', 'Edit', 'Annotate', 'Organize', 'Sign')
foreach ($id in @($modes | ForEach-Object { "Mode_$_" }) + 'Mode_Protect') {
    $tab = Find-Element $id
    if ($null -eq $tab -or $tab.Current.IsOffscreen -or -not $tab.Current.IsEnabled) { throw "Missing mode-bar tab: $id" }
}
$protectToggle = $null
if ((Find-Element 'Mode_Protect').TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$protectToggle)) {
    throw 'Protect must be a plain button, not a toggle tab.'
}
foreach ($id in @('ToolsTabStrip', 'ToolsPage_Comments')) {
    if ($null -ne (Find-Element $id)) { throw "The tools panel must have no tab strip or Comments page: $id" }
}
foreach ($key in @('Annotate', 'Edit', 'Sign')) {
    $tab = Find-Element "Mode_$key"
    # Repeat the current-mode click: it must never leave every tab unchecked.
    for ($click = 0; $click -lt 2; $click++) {
        $tab.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
        Start-Sleep -Milliseconds 300
        foreach ($other in $modes) {
            $pattern = (Find-Element "Mode_$other").GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
            $expected = if ($other -eq $key) { [System.Windows.Automation.ToggleState]::On }
                else { [System.Windows.Automation.ToggleState]::Off }
            if ($pattern.Current.ToggleState -ne $expected) { throw "Mode-bar selection disagrees at $key / $other" }
        }
        # At the foot of Annotate, so it may sit below the panel's fold: present, not necessarily on screen.
        $comments = Find-Element 'CommentsHeading'
        if ($key -eq 'Annotate') {
            if ($null -eq $comments) { throw 'Annotate must show the Comments section.' }
        } elseif ($null -ne $comments) {
            throw 'Comments section leaked into another tools page.'
        }
    }
}
(Find-Element 'Mode_Annotate').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
'PASS Mode-bar tabs, current-mode reassertion and Comments under Annotate'

(Find-Element 'Mode_Edit').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep -Milliseconds 300
# The Edit mode arms Edit content, as the GTK bar's does; turn it off for the checks below.
$editContent = (Find-Element 'ContentEditButton').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
if ($editContent.Current.ToggleState -ne [System.Windows.Automation.ToggleState]::On) { throw 'The Edit mode must arm Edit content.' }
$editContent.Toggle()
Start-Sleep -Milliseconds 150
foreach ($entry in @(@('EditPanelHeading', 'Edit PDF'), @('EditTextCardHeading', 'Text'), @('EditImagesCardHeading', 'Images'),
    @('ContentEditButton', 'Edit content'), @('InsertTextButton', 'Insert text'), @('DeleteTextButton', 'Delete text'),
    @('InsertImageButton', 'Insert image'), @('ReplaceImageButton', 'Replace image'), @('DeleteImageButton', 'Delete image'))) {
    $element = Find-Element $entry[0]
    if ($null -eq $element -or $element.Current.IsOffscreen -or $element.Current.Name -ne $entry[1]) {
        throw "Missing Edit page heading/card/command: $($entry[0])"
    }
}
$notice = Find-Element 'EditAvailability'
if ($null -ne $notice -and -not $notice.Current.IsOffscreen) { throw 'Editable sample must not show an availability notice.' }
$mode = Find-Element 'ContentEditButton'
if ((Find-Element 'DeleteTextButton').Current.IsEnabled) { throw 'Delete text must require an open inline target.' }
if ((Find-Element 'EditTextCardHint').Current.Name -ne 'Click text to select it; double-click to retype it in place.') { throw 'Missing text selection guidance.' }
if (-not $mode.Current.IsEnabled) { throw 'Content editing must be available for the sample.' }
$mode.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep -Milliseconds 150
if ($mode.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -ne [System.Windows.Automation.ToggleState]::On) {
    throw 'Edit content did not arm.'
}
if ((Find-Element 'DeleteTextButton').Current.IsEnabled) { throw 'Arming Edit content alone must not enable Delete text.' }
$mode.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep -Milliseconds 150
'PASS Edit PDF heading, Text/Images cards, accessible commands, availability and mode toggle'

function Get-Toggle([string]$id) {
    (Find-Element $id).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState
}
$on = [System.Windows.Automation.ToggleState]::On
$off = [System.Windows.Automation.ToggleState]::Off
if ((Find-Element 'DeleteImageButton').Current.IsEnabled -or (Find-Element 'ReplaceImageButton').Current.IsEnabled) {
    throw 'Delete and Replace image must require an image selected on the page.'
}
if ((Find-Element 'EditImagesCardHint').Current.Name -ne 'Click an image on the page to select it.') { throw 'Missing image selection guidance.' }
(Find-Element 'InsertTextButton').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep -Milliseconds 150
if ((Get-Toggle 'InsertTextButton') -ne $on -or (Get-Toggle 'ContentEditButton') -ne $on) { throw 'Insert text must arm itself and Edit content.' }
(Find-Element 'InsertImageButton').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep -Milliseconds 150
if ((Get-Toggle 'InsertImageButton') -ne $on -or (Get-Toggle 'InsertTextButton') -ne $off) { throw 'Insert text and Insert image must be mutually exclusive.' }
$mode.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep -Milliseconds 150
if ((Get-Toggle 'ContentEditButton') -ne $off -or (Get-Toggle 'InsertImageButton') -ne $off) { throw 'Leaving Edit content must disarm the insert kind.' }
(Find-Element 'Mode_Annotate').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
'PASS Insert text/image arm by click, imply Edit content, exclude each other; image commands follow the selection'

foreach ($id in @('PreviousAnnotationButton', 'NudgeButton', 'GrowButton', 'AnnotationColorButton', 'DeleteAnnotationButton')) {
    $command = Find-Element $id
    if ($null -eq $command -or $command.Current.IsOffscreen -or $command.Current.IsEnabled) {
        throw "Annotation selection action is missing or enabled without a selection: $id"
    }
}
if ((Find-Element 'AnnotationColorButton').Current.Name -ne 'Restyle') { throw 'Annotation color must be labelled Restyle.' }
$annotationTools = @('HighlightButton', 'UnderlineButton', 'StrikeoutButton', 'InkButton', 'NoteButton', 'ShapeButton', 'StampButton')
foreach ($armed in @('HighlightButton', 'UnderlineButton')) {
    (Find-Element $armed).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    Start-Sleep -Milliseconds 150
    foreach ($id in $annotationTools) {
        $tool = Find-Element $id
        if ($null -eq $tool -or $tool.Current.IsOffscreen -or -not $tool.Current.IsEnabled) { throw "Annotation tool unavailable: $id" }
        $expected = if ($id -eq $armed) { [System.Windows.Automation.ToggleState]::On }
            else { [System.Windows.Automation.ToggleState]::Off }
        if ($tool.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -ne $expected) {
            throw "More than one annotation tool is armed: $armed / $id"
        }
    }
}
(Find-Element 'UnderlineButton').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
'PASS Annotation selection gates, Restyle label and mutually exclusive tools'

(Find-Element 'Mode_Sign').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
$certificate = Find-Element 'ChooseSigningCertificate'
if ($null -eq $certificate -or $certificate.Current.IsOffscreen -or -not $certificate.Current.IsEnabled -or
    $certificate.Current.Name -ne ('Choose signing certificate (.pfx)' + [char]0x2026)) { throw 'PFX signing command is missing or disabled for the sample.' }
foreach ($id in @('ChooseCardCertificate', 'ChooseComputerCertificate')) {
    $source = Find-Element $id
    if ($null -eq $source -or $source.Current.IsOffscreen -or -not $source.Current.IsEnabled) { throw "Signing source is missing or disabled: $id" }
}
$indicator = Find-Element 'SignedIndicator'
if ($null -ne $indicator -and -not $indicator.Current.IsOffscreen) { throw 'Unsigned sample must not claim a signature.' }
foreach ($sourceId in @('ChooseSigningCertificate', 'ChooseCardCertificate')) {
    $certificate = Find-Element $sourceId
    $certificate.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $picker = $null
    for ($attempt = 0; $attempt -lt 20 -and $null -eq $picker; $attempt++) {
        Start-Sleep -Milliseconds 250
        $picker = $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,
                [System.Windows.Automation.ControlType]::Window))
    }
    if ($null -eq $picker) { throw 'Signing certificate command did not open a native picker.' }
    $picker.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern).Close()
    for ($attempt = 0; $attempt -lt 40 -and -not $certificate.Current.IsEnabled; $attempt++) { Start-Sleep -Milliseconds 100 }
    if (-not $certificate.Current.IsEnabled -or (Find-Element 'DocumentTitle').Current.Name -ne 'Vitela sample.pdf' -or
        (Find-Element 'UndoButton').Current.IsEnabled -or (Find-Element 'RedoButton').Current.IsEnabled) {
        throw "$sourceId picker cancellation did not preserve the sample and command state."
    }
    foreach ($id in @('ChooseSigningCertificate', 'ChooseCardCertificate', 'ChooseComputerCertificate')) {
        if (-not (Find-Element $id).Current.IsEnabled) { throw "Signing source did not recover after cancellation: $id" }
    }
}
(Find-Element 'Mode_Annotate').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
'PASS Signing panel, source eligibility gates, unsigned indicator, native PFX/token module pickers and cancellation'

if ($TestComputerSigning) {
    # Opt-in: requires at least one usable certificate in CurrentUser/My; never signs with a user's key.
    (Find-Element 'Mode_Sign').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    (Find-Element 'ChooseComputerCertificate').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $cancel = $null
    for ($attempt = 0; $attempt -lt 100 -and $null -eq $cancel; $attempt++) {
        Start-Sleep -Milliseconds 100
        $cancel = Find-Element 'CloseButton'
    }
    if ($null -eq $cancel) { throw 'Computer signing requires a usable personal-store certificate and an identity dialog.' }
    $identity = $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty, 'Signing identity'))
    if ($null -eq $identity) { throw 'Computer source did not show the signing identity choices.' }
    foreach ($id in @('ChooseSigningCertificate', 'ChooseCardCertificate', 'ChooseComputerCertificate')) {
        if ((Find-Element $id).Current.IsEnabled) { throw "Signing source stayed enabled during identity selection: $id" }
    }
    $cancel.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    for ($attempt = 0; $attempt -lt 100 -and -not (Find-Element 'ChooseComputerCertificate').Current.IsEnabled; $attempt++) {
        Start-Sleep -Milliseconds 100
    }
    foreach ($id in @('ChooseSigningCertificate', 'ChooseCardCertificate', 'ChooseComputerCertificate')) {
        if (-not (Find-Element $id).Current.IsEnabled) { throw "Computer identity Cancel did not restore $id" }
    }
    if ((Find-Element 'DocumentTitle').Current.Name -ne 'Vitela sample.pdf' -or
        (Find-Element 'UndoButton').Current.IsEnabled -or (Find-Element 'RedoButton').Current.IsEnabled -or
        (Find-Element 'AnnotationStatus').Current.Name -ne 'Signing cancelled.') {
        throw 'Computer identity Cancel changed the sample, history or cancellation status.'
    }
    (Find-Element 'Mode_Annotate').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    'PASS Actual Windows personal-store discovery, identity selection gates and cancellation without private-key use'
}

$find = Find-Element 'FindDocumentButton'
$find.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
Start-Sleep -Milliseconds 500
$query = Find-Element 'SearchBox'
if ($null -eq $query -or $query.Current.IsOffscreen -or -not $query.Current.HasKeyboardFocus) {
    throw 'Find flyout did not open and focus Search document.'
}
foreach ($id in @('PreviousMatchButton', 'NextMatchButton')) {
    $match = Find-Element $id
    if ($null -eq $match -or $match.Current.IsOffscreen -or $match.Current.IsEnabled) {
        throw "No-result navigation is missing or incorrectly enabled: $id"
    }
}
'PASS Native Find flyout, focused query and no-result navigation gates'
