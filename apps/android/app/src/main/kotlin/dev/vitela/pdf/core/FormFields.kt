package dev.vitela.pdf.core

/**
 * One AcroForm field of the document, as the Form fields panel sees it.
 * [pageIndex] is the page's zero-based position in the current order; [rect]
 * is where the widget sits on it, in PDF points.
 */
data class FormField(
    val id: Long,
    val pageIndex: Int,
    val name: String,
    val kind: FormFieldKind,
    val value: FormFieldValue,
    val rect: AnnotationRect,
    val style: FieldTextStyle = FieldTextStyle(),
)

/** The three Standard-14 families a field's `/DA` can name: the core embeds no fonts in a field. */
enum class FieldFont { Helvetica, TimesRoman, Courier }

/** What a field's text looks like; the default is what the core gives a field the panel places. */
data class FieldTextStyle(
    val font: FieldFont = FieldFont.Helvetica,
    val sizePt: Double = 12.0,
    val color: AnnotationColor = AnnotationColor(0, 0, 0),
)

/** A field the panel can place. The core names it and gives it its first options and style. */
enum class NewFormField { Text, Checkbox, RadioGroup, Dropdown }

/** What a field can hold. Pushbuttons, listboxes and signatures never reach the shell. */
sealed interface FormFieldKind {
    /**
     * [maxLength] null means no limit. Zero means nobody may type into it: the
     * core reports a kind it does not model that way.
     */
    data class Text(val multiline: Boolean, val maxLength: Int?) : FormFieldKind
    data object Checkbox : FormFieldKind
    /**
     * [options] are the export values, one per button; [optionRects] where
     * each button sits on the page, in the same order — empty when the core
     * did not say, and then a tap on the field focuses its row instead.
     */
    data class RadioGroup(val options: List<String>, val optionRects: List<AnnotationRect> = emptyList()) : FormFieldKind
    /** An [editable] dropdown also accepts text outside [options]. */
    data class Dropdown(val options: List<String>, val editable: Boolean) : FormFieldKind
}

/** What a field holds. Which variant fits depends on its [FormFieldKind]; the core validates it. */
sealed interface FormFieldValue {
    data class Text(val text: String) : FormFieldValue
    data class Checked(val checked: Boolean) : FormFieldValue
    /** [option] null means nothing is chosen yet. */
    data class Choice(val option: String?) : FormFieldValue
}
