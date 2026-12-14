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

    @Test
    fun validatesLocalPairingTargets() {
        val token = "AbCdEfGhIjKlMnOpQrStUv"
        assertEquals(
            PairingTarget("http://192.168.1.50:43210/pair", token),
            ServerOrigin.pairingTarget("nanime://pair?tv=http%3A%2F%2F192.168.1.50%3A43210%2Fpair&token=$token"),
        )
        assertEquals(
            PairingTarget("http://10.0.0.59:51234/pair", token),
            ServerOrigin.pairingTarget("nanime://pair?tv=http%3A%2F%2F10.0.0.59%3A51234%2Fpair&token=$token"),
        )
        assertEquals(
            PairingTarget("http://172.16.0.2:8080/pair", token),
            ServerOrigin.pairingTarget("nanime://pair?tv=http%3A%2F%2F172.16.0.2%3A8080%2Fpair&token=$token"),
        )
        assertNull(ServerOrigin.pairingTarget("nanime://pair?tv=http%3A%2F%2F8.8.8.8%3A43210%2Fpair&token=$token"))
        assertNull(ServerOrigin.pairingTarget("nanime://pair?tv=http%3A%2F%2Fevil.test%3A43210%2Fpair&token=$token"))
        assertNull(ServerOrigin.pairingTarget("nanime://pair?tv=http%3A%2F%2F127.0.0.1%3A43210%2Fpair&token=$token"))
        assertNull(ServerOrigin.pairingTarget("nanime://pair?tv=http%3A%2F%2F169.254.169.254%3A80%2Fpair&token=$token"))
        assertNull(ServerOrigin.pairingTarget("nanime://pair?tv=https%3A%2F%2F192.168.1.50%3A43210%2Fpair&token=$token"))
        assertNull(ServerOrigin.pairingTarget("nanime://pair?tv=http%3A%2F%2F192.168.1.50%3A43210%2Fother&token=$token"))
        assertNull(ServerOrigin.pairingTarget("nanime://pair?tv=http%3A%2F%2F192.168.1.50%3A43210%2Fpair&token=short"))
    }
}
