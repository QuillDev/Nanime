package dev.nanime.android.shell

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ServerOriginTest {
    @Test
    fun normalizesTypedServerAddresses() {
        assertEquals("https://anime.example.com", ServerOrigin.parse(" anime.example.com/ ")?.value)
        assertEquals("https://anime.example.com", ServerOrigin.parse("HTTPS://Anime.Example.com:443")?.value)
        assertEquals("http://10.0.0.5:8096", ServerOrigin.parse("http://10.0.0.5:8096")?.value)
    }

    @Test
    fun rejectsAddressesThatAreNotABareOrigin() {
        assertNull(ServerOrigin.parse(""))
        assertNull(ServerOrigin.parse("ftp://anime.example.com"))
        assertNull(ServerOrigin.parse("https://anime.example.com/library"))
        assertNull(ServerOrigin.parse("https://user@anime.example.com"))
    }

    @Test
    fun extractsValidatedTvSignInCodes() {
        assertEquals("KD7MWQ4R", ServerOrigin.deviceLinkCode("nanime://link?code=KD7MWQ4R"))
        assertNull(ServerOrigin.deviceLinkCode("nanime://link?code=KD7M%2F..%2Fadmin"))
        assertNull(ServerOrigin.deviceLinkCode("nanime://link"))
        assertNull(ServerOrigin.deviceLinkCode("nanime://other?code=KD7MWQ4R"))
        assertNull(ServerOrigin.deviceLinkCode("https://evil.test/link?code=KD7MWQ4R"))
    }
}
