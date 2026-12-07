package dev.vitela.pdf.viewer

import dev.vitela.pdf.R
import dev.vitela.pdf.core.AnnotationColor
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.FormField
import dev.vitela.pdf.core.FormFieldKind
import dev.vitela.pdf.core.FormFieldValue
import dev.vitela.pdf.core.NewFormField
import dev.vitela.pdf.core.PageRotation
import dev.vitela.pdf.core.PageSize
import dev.vitela.pdf.text.english
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FormFieldsTest {
    private val field = FormField(1, 0, "Name", FormFieldKind.Checkbox, FormFieldValue.Checked(false), AnnotationRect(10.0, 20.0, 18.0, 18.0))

    @Test
    fun theNoticeWaitsForTheCoresList() {
        assertNull(formFieldsNotice(FormFieldsState()))
    }

    @Test
    fun aDocumentWithoutFieldsSaysSo() {
        assertEquals(FORM_NO_FIELDS, formFieldsNotice(FormFieldsState(loaded = true, fillAllowed = true)))
    }

    @Test
    fun aDocumentThatForbidsFillingSaysSo() {
        assertEquals(FORM_FILL_FORBIDDEN, formFieldsNotice(FormFieldsState(listOf(field), fillAllowed = false, loaded = true)))
    }

    @Test
    fun aFillableFormNeedsNoNotice() {
        assertNull(formFieldsNotice(FormFieldsState(listOf(field), fillAllowed = true, loaded = true)))
    }

    @Test
    fun aChoiceOutsideTheOptionsShowsAsNoChoice() {
        assertEquals("UY", choiceLabel(listOf("AR", "UY"), "UY").english())
        assertEquals(FORM_NO_CHOICE, choiceLabel(listOf("AR", "UY"), null))
        // Another tool may have written a value the options do not list.
        assertEquals(FORM_NO_CHOICE, choiceLabel(listOf("AR", "UY"), "CL"))
        assertEquals("(none)", FORM_NO_CHOICE.english())
    }

    @Test
    fun aColorAnotherToolWroteIsNamedCustom() {
        assertEquals(R.string.form_color_red, fieldColorLabel(AnnotationColor(220, 40, 40)))
        assertEquals(R.string.form_color_custom, fieldColorLabel(AnnotationColor(1, 2, 3)))
    }

    @Test
    fun clearingAnEditableDropdownChoosesNothing() {
        assertEquals(FormFieldValue.Choice(null), editableChoice(""))
        assertEquals(FormFieldValue.Choice("Other"), editableChoice("Other"))
    }

    @Test
    fun typedTextIsCappedAtTheFieldsLimit() {
        assertEquals("abc", cappedText("abcdef", 3))
        assertEquals("abcdef", cappedText("abcdef", null))
    }

    @Test
    fun aZeroLimitMeansNobodyMayType() {
        assertEquals(true, FormFieldKind.Text(multiline = false, maxLength = 0).readOnly)
        assertEquals(false, FormFieldKind.Text(multiline = false, maxLength = null).readOnly)
    }

    @Test
    fun aValueReplacesOnlyItsOwnField() {
        val other = field.copy(id = 2)
        val updated = listOf(field, other).withValue(2, FormFieldValue.Checked(true))
        assertEquals(listOf(field, other.copy(value = FormFieldValue.Checked(true))), updated)
    }

    private val letter = PageSize(612.0, 792.0)

    @Test
    fun aPlacedFieldHangsBelowAndRightOfTheTap() {
        // PDF space grows upward, so the box's bottom edge is the tap minus its height.
        assertEquals(AnnotationRect(100.0, 664.0, 144.0, 36.0), placedFieldRect(NewFormField.Text, AnnotationPoint(100.0, 700.0), letter))
        assertEquals(AnnotationRect(100.0, 682.0, 18.0, 18.0), placedFieldRect(NewFormField.Checkbox, AnnotationPoint(100.0, 700.0), letter))
        assertEquals(AnnotationRect(100.0, 652.0, 144.0, 48.0), placedFieldRect(NewFormField.RadioGroup, AnnotationPoint(100.0, 700.0), letter))
        assertEquals(AnnotationRect(100.0, 664.0, 144.0, 36.0), placedFieldRect(NewFormField.Dropdown, AnnotationPoint(100.0, 700.0), letter))
    }

    @Test
    fun aPlacedFieldNearAnEdgeStaysOnThePage() {
        assertEquals(AnnotationRect(468.0, 0.0, 144.0, 36.0), placedFieldRect(NewFormField.Text, AnnotationPoint(600.0, 10.0), letter))
    }

    @Test
    fun aFieldOnATurnedPageIsKeptOnItsUnrotatedPage() {
        // Drawn 792 wide, but the field lives in the unrotated 612 x 792 space the tap is read in.
        val turned = PageSize(792.0, 612.0, PageRotation.Clockwise90)
        assertEquals(AnnotationRect(468.0, 0.0, 144.0, 36.0), placedFieldRect(NewFormField.Text, AnnotationPoint(600.0, 10.0), turned))
        assertEquals(AnnotationRect(468.0, 756.0, 144.0, 36.0), movedFieldRect(AnnotationRect(10.0, 20.0, 144.0, 36.0), AnnotationPoint(700.0, 800.0), turned))
    }

    @Test
    fun aFieldTooBigForThePageShrinksToIt() {
        assertEquals(AnnotationRect(0.0, 0.0, 100.0, 30.0), placedFieldRect(NewFormField.Text, AnnotationPoint(50.0, 20.0), PageSize(100.0, 30.0)))
    }

    @Test
    fun aMovedFieldKeepsItsSizeAndPutsItsCornerAtTheTap() {
        val rect = AnnotationRect(10.0, 20.0, 144.0, 36.0)
        assertEquals(AnnotationRect(200.0, 364.0, 144.0, 36.0), movedFieldRect(rect, AnnotationPoint(200.0, 400.0), letter))
        assertEquals(AnnotationRect(468.0, 756.0, 144.0, 36.0), movedFieldRect(rect, AnnotationPoint(611.0, 800.0), letter))
    }

    @Test
    fun theArmedTapIsAnnouncedAboveTheRows() {
        val panel = FormFieldsState(listOf(field), fillAllowed = true, authoringAllowed = true, loaded = true)
        assertEquals("Tap a page to place a checkbox.", formFieldsNotice(panel.copy(armed = FormFieldTap.Place(NewFormField.Checkbox)))?.english())
        assertEquals("Tap page 1 where Name should go.", formFieldsNotice(panel.copy(armed = FormFieldTap.Move(1, 0)))?.english())
    }

    @Test
    fun anEmptyFormThatAcceptsNewFieldsSaysHowToAddOne() {
        assertEquals(FORM_NO_FIELDS_ADD, formFieldsNotice(FormFieldsState(loaded = true, fillAllowed = true, authoringAllowed = true)))
    }

    @Test
    fun aResizedFieldKeepsItsTopLeftCorner() {
        val rect = AnnotationRect(10.0, 20.0, 144.0, 36.0)
        assertEquals(AnnotationRect(10.0, 6.0, 200.0, 50.0), resizedFieldRect(rect, 200.0, 50.0, letter))
    }

    @Test
    fun aResizedFieldStaysWholeOnThePage() {
        val rect = AnnotationRect(500.0, 700.0, 100.0, 50.0)
        assertEquals(AnnotationRect(412.0, 700.0, 200.0, 50.0), resizedFieldRect(rect, 200.0, 50.0, letter))
        assertEquals(AnnotationRect(0.0, 0.0, 612.0, 792.0), resizedFieldRect(rect, 1000.0, 1000.0, letter))
    }

    @Test
    fun aSizeThatIsNotAPositiveNumberResizesNothing() {
        val rect = AnnotationRect(10.0, 20.0, 144.0, 36.0)
        listOf(0.0, -1.0, Double.NaN, Double.POSITIVE_INFINITY).forEach {
            assertNull(resizedFieldRect(rect, it, 36.0, letter))
            assertNull(resizedFieldRect(rect, 144.0, it, letter))
        }
    }

    @Test
    fun aSizeShowsAsFewDigitsAsItNeeds() {
        assertEquals("144", pointsText(144.0))
        assertEquals("12.5", pointsText(12.5))
        assertEquals("12.35", pointsText(12.3456))
    }

    @Test
    fun whatIsTypedIsReadAsPointsOrAsNothing() {
        assertEquals(12.5, typedPoints(" 12.5 "), 0.0)
        assertEquals(12.5, typedPoints("12,5"), 0.0)
        assertTrue(typedPoints("").isNaN())
        assertTrue(typedPoints("wide").isNaN())
    }

    private val name = FormField(1, 0, "Name", FormFieldKind.Text(multiline = false, maxLength = 20), FormFieldValue.Text("Ada"), AnnotationRect(10.0, 150.0, 60.0, 20.0))
    private val agree = FormField(2, 0, "Agree", FormFieldKind.Checkbox, FormFieldValue.Checked(false), AnnotationRect(10.0, 120.0, 12.0, 12.0))
    private val country = FormField(3, 1, "Country", FormFieldKind.Dropdown(listOf("AR", "UY"), editable = false), FormFieldValue.Choice(null), AnnotationRect(10.0, 150.0, 60.0, 20.0))
    private val size = FormField(
        4, 0, "Size", FormFieldKind.RadioGroup(listOf("S", "L"), listOf(AnnotationRect(10.0, 60.0, 12.0, 12.0), AnnotationRect(40.0, 60.0, 12.0, 12.0))),
        FormFieldValue.Choice(null), AnnotationRect(10.0, 60.0, 42.0, 12.0),
    )
    private val form = listOf(name, agree, country, size)

    @Test
    fun aTapFindsTheFieldUnderItOnThatPageOnly() {
        assertEquals(name, formFieldAt(form, 0, AnnotationPoint(30.0, 160.0)))
        assertEquals(country, formFieldAt(form, 1, AnnotationPoint(30.0, 160.0)))
        assertNull(formFieldAt(form, 0, AnnotationPoint(80.0, 10.0)))
    }

    @Test
    fun theSmallestFieldUnderTheTapWins() {
        // A checkbox drawn inside a text field's box: the checkbox is the one aimed at.
        val inside = agree.copy(rect = AnnotationRect(20.0, 155.0, 10.0, 10.0))

        assertEquals(inside, formFieldAt(listOf(name, inside), 0, AnnotationPoint(25.0, 160.0)))
    }

    @Test
    fun aRadioGroupIsHitOnItsButtonsNotBetweenThem() {
        assertEquals(size, formFieldAt(form, 0, AnnotationPoint(45.0, 65.0)))
        assertNull("the gap between the two buttons", formFieldAt(form, 0, AnnotationPoint(30.0, 65.0)))
    }

    @Test
    fun aRadioGroupWithoutButtonPositionsIsHitOnItsBox() {
        val unplaced = size.copy(kind = FormFieldKind.RadioGroup(listOf("S", "L")))

        assertEquals(unplaced, formFieldAt(listOf(unplaced), 0, AnnotationPoint(30.0, 65.0)))
    }

    @Test
    fun aTextFieldNobodyMayTypeIntoIsNotATarget() {
        val locked = name.copy(kind = FormFieldKind.Text(multiline = false, maxLength = 0))

        assertNull(formFieldAt(listOf(locked), 0, AnnotationPoint(30.0, 160.0)))
    }

    @Test
    fun onAQuarterTurnedPageTheFieldUnderTheFingerIsStillFound() {
        val turned = PageSize(200.0, 100.0, PageRotation.Clockwise90)
        val placement = PagePlacement(turned, scale = 2.0)
        val centre = placement.placePoint(AnnotationPoint(16.0, 126.0))

        assertEquals(agree, formFieldAt(form, 0, placement.pointToPdf(centre.x, centre.y)))
    }

    @Test
    fun aTappedCheckboxTogglesAndATappedRadioButtonIsChosen() {
        assertEquals(FieldTap.Fill(FormFieldValue.Checked(true)), fieldTap(agree, AnnotationPoint(15.0, 125.0), fillAllowed = true))
        assertEquals(FieldTap.Fill(FormFieldValue.Checked(false)), fieldTap(agree.copy(value = FormFieldValue.Checked(true)), AnnotationPoint(15.0, 125.0), fillAllowed = true))
        assertEquals(FieldTap.Fill(FormFieldValue.Choice("L")), fieldTap(size, AnnotationPoint(45.0, 65.0), fillAllowed = true))
    }

    @Test
    fun aFieldThatIsTypedOrPickedFromAListIsFocusedInThePanel() {
        assertEquals(FieldTap.Focus, fieldTap(name, AnnotationPoint(30.0, 160.0), fillAllowed = true))
        assertEquals(FieldTap.Focus, fieldTap(country, AnnotationPoint(30.0, 160.0), fillAllowed = true))
        assertEquals("no button position to choose by", FieldTap.Focus, fieldTap(size.copy(kind = FormFieldKind.RadioGroup(listOf("S", "L"))), AnnotationPoint(30.0, 65.0), fillAllowed = true))
    }

    @Test
    fun aDocumentThatForbidsFillingOnlyFocusesTheRow() {
        assertEquals(FieldTap.Focus, fieldTap(agree, AnnotationPoint(15.0, 125.0), fillAllowed = false))
    }
}
