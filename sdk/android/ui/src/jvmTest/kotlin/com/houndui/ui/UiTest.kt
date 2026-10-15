package com.houndui.ui

import androidx.compose.foundation.layout.width
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.houndui.core.Answer
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

private val raw = File(System.getProperty("houndui.raw"))

private fun answers(dir: String) =
    raw.resolve(dir).listFiles { f -> f.name.startsWith("ours__") && f.name.endsWith(".txt") }!!.sortedBy { it.name }.map { it.name to it.readText() }

private fun answer(text: String, packs: List<String> = emptyList()) = Answer(packs).apply { push(text); finish() }

class UiTest {
    /** Every bench answer streams into the view and lays out, at phone and desktop widths. */
    @OptIn(ExperimentalComposeUiApi::class)
    @Test
    fun everyAnswerRendersWhileStreaming() {
        val all = answers("nemotron-v03") + answers("nemotron-device-v02")
        assertTrue(all.size >= 30)
        for ((name, text) in all) for (width in listOf(360, 760)) {
            val a = Answer(listOf("device"))
            val scene = ImageComposeScene(width * 2, 1600, Density(2f)) { AnswerView(a, Modifier.width(width.dp)) }
            text.chunked(64).forEach { a.push(it); scene.render() }
            a.finish()
            scene.render()
            assertTrue(scene.calculateContentSize().height > 100, "$name at $width")
            scene.close()
            a.close()
        }
    }

    @Test
    fun columnsPlanMatchesTheHtml() {
        fun plan(body: String) = columnsPlan(answer("<Columns>\n$body</Columns>\n").root.children[0].children)
        val stat = "<Stat label=\"A\" value=\"1\" />\n"
        assertEquals(3 to false, plan(stat.repeat(3)))
        assertEquals(5 to false, plan(stat.repeat(5)))
        assertEquals(3 to false, plan(stat.repeat(6)))
        val card = "<Card title=\"T\">\nText.\n</Card>\n"
        assertEquals(2 to true, plan(card + card))
        val wide = "<Card title=\"T\">\n| a | b | c | d |\n|---|---|---|---|\n| 1 | 2 | 3 | 4 |\n</Card>\n"
        assertEquals(1 to true, plan(wide + card))
    }

    @Test
    fun chartNumbers() {
        assertEquals(3500.0, chartNumber("$3.5k"))
        assertEquals(12.0, chartNumber("12%"))
        assertEquals(-4.0, chartNumber("-4"))
        assertEquals(1240.0, chartNumber("1,240"))
        assertEquals(2_100_000.0, chartNumber("2.1M"))
        assertNull(chartNumber("n/a"))
        assertNull(chartNumber(""))
    }

    @Test
    fun fieldNamesAndOptions() {
        val a = answer("<Form name=\"f\">\n<Input name=\"email\" label=\"Email\" />\n<Input label=\"Estimated Duration (hrs)\" />\n<Input label=\"  Café & Bar  \" />\n</Form>\n")
        assertEquals(listOf("email", "estimated-duration-hrs", "caf-bar"), a.root.children[0].children.map(::fieldName))
        assertEquals(listOf("a", "b", "c"), options(" a | b ||c "))
        assertEquals(emptyList(), options(null))
    }

    @Test
    fun submitCarriesTypedValues() {
        val a = answer("<Form name=\"rsvp\">\n<Input label=\"Name\" />\n<Switch label=\"Vegetarian\" />\n<Button>Send</Button>\n</Form>\n")
        val form = FormState(a.root.children[0])
        form.values["name"] = FieldValue.Text("Ada")
        form.values["vegetarian"] = FieldValue.Bool(true)
        assertEquals(Action.Submit(a.root.children[0].id, "rsvp", "Send", mapOf("name" to FieldValue.Text("Ada"), "vegetarian" to FieldValue.Bool(true))), form.submit("Send"))
    }

    @Test
    fun datesFromThePicker() {
        assertEquals("1970-01-01", isoDate(0))
        assertEquals("2026-10-15", isoDate(1_792_022_400_000))
        assertEquals("2024-02-29", isoDate(1_709_164_800_000))
        assertEquals("1969-12-31", isoDate(-86_400_000))
    }

    @Test
    fun placesAndMapLinks() {
        val a = answer("<Map title=\"Stops\">\n| Place | Lat | Lng |\n|---|---|---|\n| Belém | 38.69 | -9.21 |\n| Nowhere | 999 | 0 |\n</Map>\n<Map>\n| Place | Address |\n|---|---|\n| Cafe | 1 Main St |\n</Map>\n", listOf("device"))
        val p = places(a.root.children[0])
        assertEquals(38.69, p[0].lat)
        assertNull(p[1].lat, "out-of-range coordinates are dropped")
        assertTrue(mapLink(p[0]).startsWith("https://www.openstreetmap.org/?mlat=38.69&mlon=-9.21"))
        val q = places(a.root.children[1])
        assertEquals("1 Main St", q[0].address)
        assertEquals("https://www.openstreetmap.org/search?query=Cafe%2C%201%20Main%20St", mapLink(q[0]))
    }

    @Test
    fun onlySafeLinksOpen() {
        assertTrue(safeHref("https://example.com"))
        assertTrue(safeHref("mailto:a@b.c"))
        assertTrue(!safeHref("javascript:alert(1)"))
        assertTrue(!safeHref("file:///etc/passwd"))
    }
}
