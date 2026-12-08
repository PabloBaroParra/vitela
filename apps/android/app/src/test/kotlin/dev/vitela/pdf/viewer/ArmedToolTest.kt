package dev.vitela.pdf.viewer

import dev.vitela.pdf.R
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.ContentImage
import dev.vitela.pdf.core.FormField
import dev.vitela.pdf.core.FormFieldKind
import dev.vitela.pdf.core.FormFieldValue
import dev.vitela.pdf.core.NewFormField
import dev.vitela.pdf.resources.StringResources
import dev.vitela.pdf.text.UiText
import dev.vitela.pdf.text.english
import dev.vitela.pdf.text.spanish
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the next page gesture is armed to do, and the banner that says so. */
class ArmedToolTest {
    private val reader = ViewerState(pageCount = 2, annotationEditingAllowed = true)
    private val image = ContentImage(30, 1, AnnotationRect(10.0, 20.0, 30.0, 30.0), "Im1")

    private fun title(state: ViewerState) = armedBanner(state)!!.title.english()
    private fun hint(state: ViewerState) = armedBanner(state)!!.hint.english()

    @Test
    fun nothingArmedShowsNoBanner() {
        assertNull(armedSource(reader))
        assertNull(armedBanner(reader))
        assertNull("Edit content alone only waits for a tap on what is there", armedBanner(reader.copy(contentEdit = ContentEditState())))
        assertNull("an open form panel arms nothing by itself", armedBanner(reader.copy(formFields = FormFieldsState())))
    }

    @Test
    fun everyAnnotationToolButThePointerNamesItselfAndSaysWhatToDo() {
        val titles = AnnotationTool.entries.filter { it != AnnotationTool.Pointer }.associateWith { title(reader.copy(activeAnnotationTool = it)) }

        assertEquals(
            mapOf(
                AnnotationTool.Highlight to "Highlight", AnnotationTool.Underline to "Underline", AnnotationTool.Strikeout to "Strikeout",
                AnnotationTool.Ink to "Draw", AnnotationTool.Shape to "Shape", AnnotationTool.TextNote to "Note",
                AnnotationTool.Stamp to "Stamp", AnnotationTool.FreeText to "Text box",
            ),
            titles,
        )
        AnnotationTool.entries.filter { it != AnnotationTool.Pointer }.forEach { tool ->
            assertEquals(ArmedSource.AnnotationTool, armedSource(reader.copy(activeAnnotationTool = tool)))
            assertTrue(tool.name, hint(reader.copy(activeAnnotationTool = tool)).isNotBlank())
        }
    }

    @Test
    fun aToolThatStaysArmedSaysSoAndAOneShotDoesNot() {
        AnnotationTool.entries.filter { it != AnnotationTool.Pointer }.forEach { tool ->
            assertEquals(tool.name, staysArmed(tool), hint(reader.copy(activeAnnotationTool = tool)).contains("until you cancel"))
        }
    }

    @Test
    fun aSignatureWaitingForItsTapIsNotCalledAStamp() {
        val state = reader.copy(activeAnnotationTool = AnnotationTool.Stamp, armedStampIsSignature = true)

        assertEquals("Signature", title(state))
        assertEquals("Tap a page to place your signature.", hint(state))
        assertEquals("Tap a page to place the image stamp.", hint(state.copy(armedStampIsSignature = false)))
    }

    @Test
    fun anArmedContentInsertNamesWhatItAdds() {
        fun adding(addition: ContentAddition) = reader.copy(contentEdit = ContentEditState(adding = addition))

        assertEquals(ArmedSource.ContentInsert, armedSource(adding(ContentAddition.Text)))
        assertEquals("Add text", title(adding(ContentAddition.Text)))
        assertEquals("Add image", title(adding(ContentAddition.Image(byteArrayOf(1)))))
        assertEquals("Paste content", title(adding(ContentAddition.Paste)))
        assertEquals("Tap the page where its top-left corner should go.", hint(adding(ContentAddition.Paste)))
    }

    @Test
    fun anArmedContentMoveNamesWhatItMovesAndItsPage() {
        val state = reader.copy(contentEdit = ContentEditState(moving = ContentTarget.Image(image)))

        assertEquals(ArmedSource.ContentMove, armedSource(state))
        assertEquals("Move image", title(state))
        assertEquals("Drag it, or tap page 2 where it should go.", hint(state))
    }

    @Test
    fun anArmedFormFieldNamesTheFieldItPlacesOrMoves() {
        val field = FormField(7, 1, "Name", FormFieldKind.Checkbox, FormFieldValue.Checked(false), AnnotationRect(0.0, 0.0, 10.0, 10.0))
        val placing = reader.copy(formFields = FormFieldsState(authoringAllowed = true, armed = FormFieldTap.Place(NewFormField.Checkbox)))
        val moving = reader.copy(formFields = FormFieldsState(fields = listOf(field), authoringAllowed = true, armed = FormFieldTap.Move(7, 1)))

        assertEquals(ArmedSource.FormField, armedSource(placing))
        assertEquals("Checkbox", title(placing))
        assertEquals("Tap a page to place a checkbox.", hint(placing))
        assertEquals("Move field", title(moving))
        assertEquals("Tap page 2 where Name should go.", hint(moving))
    }

    @Test
    fun theBannerNamesWhatAPageTapWillActuallyDo() {
        val everything = reader.copy(
            activeAnnotationTool = AnnotationTool.Stamp,
            contentEdit = ContentEditState(adding = ContentAddition.Text),
            formFields = FormFieldsState(authoringAllowed = true, armed = FormFieldTap.Place(NewFormField.Text)),
        )

        assertEquals("an armed field claims the tap first", ArmedSource.FormField, armedSource(everything))
        assertEquals(ArmedSource.ContentInsert, armedSource(everything.copy(formFields = null)))
        assertNull("Edit content claims every tap, so a stamp left armed under it is not what a tap does", armedSource(everything.copy(formFields = null, contentEdit = ContentEditState())))
        assertEquals(ArmedSource.AnnotationTool, armedSource(everything.copy(formFields = null, contentEdit = null)))
    }

    @Test
    fun thePageGridHidesTheBanner() {
        assertNull(armedBanner(reader.copy(activeAnnotationTool = AnnotationTool.Ink, organize = OrganizeState())))
    }

    @Test
    fun everyBannerIsWordedInSpanishToo() {
        val states = AnnotationTool.entries.filter { it != AnnotationTool.Pointer }.map { reader.copy(activeAnnotationTool = it) } +
            reader.copy(activeAnnotationTool = AnnotationTool.Stamp, armedStampIsSignature = true) +
            reader.copy(contentEdit = ContentEditState(moving = ContentTarget.Image(image)))
        states.forEach { state ->
            val banner = armedBanner(state)!!
            assertNotEquals(banner.title.english(), banner.title.spanish())
            assertNotEquals(banner.hint.english(), banner.hint.spanish())
        }
    }

    /** The banner gives a hint two lines beside Cancel; a longer one is cut off on a phone. */
    @Test
    fun everyHintFitsItsTwoLinesInBothLanguages() {
        val farPage = ContentImage(30, 998, AnnotationRect(10.0, 20.0, 30.0, 30.0), "Im1")
        val field = FormField(7, 998, "Name", FormFieldKind.Checkbox, FormFieldValue.Checked(false), AnnotationRect(0.0, 0.0, 10.0, 10.0))
        val states = AnnotationTool.entries.filter { it != AnnotationTool.Pointer }.map { reader.copy(activeAnnotationTool = it) } +
            reader.copy(activeAnnotationTool = AnnotationTool.Stamp, armedStampIsSignature = true) +
            listOf(ContentAddition.Text, ContentAddition.Image(byteArrayOf(1)), ContentAddition.Paste).map { reader.copy(contentEdit = ContentEditState(adding = it)) } +
            reader.copy(contentEdit = ContentEditState(moving = ContentTarget.Image(farPage))) +
            NewFormField.entries.map { reader.copy(formFields = FormFieldsState(authoringAllowed = true, armed = FormFieldTap.Place(it))) } +
            reader.copy(formFields = FormFieldsState(fields = listOf(field), authoringAllowed = true, armed = FormFieldTap.Move(7, 998)))

        assertEquals(18, states.size)
        states.forEach { state ->
            val hint = armedBanner(state)!!.hint
            listOf(hint.english(), hint.spanish()).forEach { assertTrue("${it.length} characters: $it", it.length <= ARMED_HINT_MAX_CHARS) }
        }
    }

    /** Every hint string of the banner's own, whether or not a tool uses it yet. */
    @Test
    fun noArmedHintResourceOutgrowsTheBanner() {
        listOf(StringResources.english, StringResources.spanish).forEach { resources ->
            val hints = resources.strings.filterKeys { it.startsWith("reader_armed_hint_") }
            assertEquals(7, hints.size)
            hints.forEach { (name, text) -> assertTrue("$name: ${text.length}", text.replace("%1\$s", "999").length <= ARMED_HINT_MAX_CHARS) }
        }
    }

    @Test
    fun markingAndDrawingToolsStayArmedAndPlacementsAreSpentByTheirTap() {
        assertEquals(
            setOf(AnnotationTool.Highlight, AnnotationTool.Underline, AnnotationTool.Strikeout, AnnotationTool.Ink, AnnotationTool.Shape),
            AnnotationTool.entries.filter(::staysArmed).toSet(),
        )
    }

    @Test
    fun tappingTheArmedToolsTileAgainPutsItDown() {
        assertEquals(AnnotationTool.Pointer, tileTool(armed = AnnotationTool.Ink, tapped = AnnotationTool.Ink))
        assertEquals(AnnotationTool.Highlight, tileTool(armed = AnnotationTool.Ink, tapped = AnnotationTool.Highlight))
        assertEquals(AnnotationTool.Ink, tileTool(armed = AnnotationTool.Pointer, tapped = AnnotationTool.Ink))
        assertEquals(AnnotationTool.Pointer, tileTool(armed = AnnotationTool.Pointer, tapped = AnnotationTool.Pointer))
    }

    @Test
    fun aDragShorterThanAMarkIsATap() {
        val at = AnnotationPoint(10.0, 20.0)
        assertFalse(isPlacementDrag(at, at))
        assertFalse(isPlacementDrag(at, AnnotationPoint(12.0, 18.5)))
        assertTrue(isPlacementDrag(at, AnnotationPoint(10.0, 24.0)))
        assertTrue(isPlacementDrag(at, AnnotationPoint(40.0, 20.0)))
    }

    @Test
    fun theStampAndSignatureTilesEachLightOnlyForTheirOwnImage() {
        val stamp = reader.copy(activeAnnotationTool = AnnotationTool.Stamp)
        val signature = stamp.copy(armedStampIsSignature = true)

        assertTrue(stampTileArmed(stamp) && !signatureTileArmed(stamp))
        assertTrue(signatureTileArmed(signature) && !stampTileArmed(signature))
        // The flag outlives the tool: it means nothing once the stamp is put down.
        assertFalse(signatureTileArmed(signature.copy(activeAnnotationTool = AnnotationTool.Pointer)))
        assertFalse(stampTileArmed(reader))
    }

    @Test
    fun cancelReachesTheHandlerOfWhateverIsArmed() {
        val ran = mutableListOf<ArmedSource>()
        val actions = ArmedCancelActions(
            onFormField = { ran += ArmedSource.FormField }, onContentMove = { ran += ArmedSource.ContentMove },
            onContentInsert = { ran += ArmedSource.ContentInsert }, onAnnotationTool = { ran += ArmedSource.AnnotationTool },
        )

        ArmedSource.entries.forEach(actions::run)

        assertEquals(ArmedSource.entries, ran)
    }

    @Test
    fun theCancelButtonIsWorded() {
        assertEquals("Cancel", StringResources.english.text(R.string.reader_armed_cancel))
        assertEquals("Cancelar", StringResources.spanish.text(R.string.reader_armed_cancel))
        assertFalse(UiText.Resource(R.string.reader_armed_cancel).spanish().isBlank())
    }
}
