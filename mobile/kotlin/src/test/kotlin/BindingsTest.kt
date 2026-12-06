import java.util.Base64
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import uniffi.civic_proof_mobile.CivicProofException
import uniffi.civic_proof_mobile.beginEnrollment
import uniffi.civic_proof_mobile.canonicalize
import uniffi.civic_proof_mobile.commentFingerprint
import uniffi.civic_proof_mobile.commentVector
import uniffi.civic_proof_mobile.finishEnrollment
import uniffi.civic_proof_mobile.sign
import uniffi.civic_proof_mobile.signedSegments
import uniffi.civic_proof_mobile.vectorMethod
import uniffi.civic_proof_mobile.vectorSimilarity
import uniffi.civic_proof_mobile.verify

/**
 * Calls the shared core from Kotlin, through the generated bindings, the way an
 * Android app would. The issuer is a stand-in program; nothing here uses a network.
 */
class BindingsTest {
    private val text = "I think Denmark needs a broader discussion about digital sovereignty."
    private val today = "2026-12-05"

    private fun parse(json: String): JsonObject = Json.parseToJsonElement(json).jsonObject

    private fun JsonObject.text(name: String): String = getValue(name).jsonPrimitive.content

    /** Sends an enrollment request to the stand-in issuer and returns `{ response, policy }`. */
    private fun askIssuer(request: String): JsonObject {
        val process = ProcessBuilder(System.getProperty("civicproof.issuer")).redirectError(ProcessBuilder.Redirect.INHERIT).start()
        process.outputStream.use { it.write(request.toByteArray()) }
        val answer = process.inputStream.readBytes().decodeToString()
        assertEquals(0, process.waitFor(), "the stand-in issuer failed")
        return parse(answer)
    }

    /** Gets a credential the way an app does: begin on the device, ask the issuer, finish on the device. */
    private fun enroll(): Pair<String, String> {
        val begun = parse(beginEnrollment())
        val answer = askIssuer(begun.getValue("request").toString())
        val policy = answer.getValue("policy").toString()
        val credential = finishEnrollment(begun.getValue("state").toString(), answer.getValue("response").toString(), policy)
        return credential to policy
    }

    @Test
    fun `a message is signed and checked from Kotlin`() {
        val (credential, policy) = enroll()

        val signed = parse(sign(text, credential, policy, today, null, false))
        val marker = signed.text("marker")
        val sealed = signed.text("sealed")
        assertTrue(marker.startsWith("[cp1:DK:"))
        assertEquals(canonicalize(text), signed.text("canonical_text"))

        val posted = "$text $marker"
        assertTrue(signedSegments(posted).contains(signed.text("lookup_id")))

        val check = { content: String -> parse(verify(content, marker, "found", sealed, policy, today, null, null)) }
        assertEquals("verified", check(text).text("status"))
        assertEquals("content_mismatch", check(text.replace("broader", "narrower")).text("reason"))
        assertEquals("unavailable", parse(verify(text, marker, "unreachable", null, policy, today, null, null)).text("status"))
    }

    @Test
    fun `a message bound to one platform keeps its tag there`() {
        val (credential, policy) = enroll()
        val tag = { context: String -> parse(sign(text, credential, policy, today, context, true)).getValue("proof").jsonObject.text("nym") }
        assertEquals(tag("meet.example"), tag("meet.example"))
        assertTrue(tag("meet.example") != tag("other.example"))
    }

    @Test
    fun `the vector made in Kotlin is the one every other implementation makes`() {
        assertEquals("civic-proof/lexical-256/v1", vectorMethod())
        val library = "I strongly oppose the plan to close the local library."
        assertEquals("84ef29158501c0f0", commentFingerprint(library))
        val vector = commentVector(library)
        assertEquals(256, vector.size)
        assertEquals("FgAAAAAAAAAAAAAAABYAAPAAAOrqAAAAAAAAAAAQAAAA", Base64.getEncoder().encodeToString(vector.take(33).toByteArray()))
        assertEquals("08c57f7d13c83b19", commentFingerprint("Rødgrød med fløde på rådhuset."))

        val a = commentVector("I strongly oppose the plan to close the local library. It serves our children and our elderly.")
        val b = commentVector("I firmly oppose the proposal to close the local library. It serves our kids and our elderly.")
        val c = commentVector("The new bicycle lanes on Havnegade are a great improvement for commuters.")
        assertTrue(vectorSimilarity(a, b) > 0.65)
        assertTrue(vectorSimilarity(a, c) < 0.25)
    }

    @Test
    fun `a mistake reaches Kotlin as an exception with a reason`() {
        val (credential, policy) = enroll()
        val wrongMonth = assertFailsWith<CivicProofException> { sign(text, credential, policy, "2027-01-05", null, false) }
        assertTrue(wrongMonth.message!!.isNotEmpty())
        assertFailsWith<CivicProofException> { sign(text, "{}", policy, today, null, false) }
        assertFailsWith<CivicProofException> { sign(text, credential, policy, today, null, true) }
    }
}
