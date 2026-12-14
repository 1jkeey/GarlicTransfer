package com.garlictransfer.core.power

import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.Assertions.assertEquals

class PowerTest {
    private fun read32(body: ByteArray, offset: Int): Int =
        ByteBuffer.wrap(body, offset, 4).order(ByteOrder.LITTLE_ENDIAN).int

    @Test
    fun productCodeFollowsTheFirmware() {
        // Same rule as the PC (dt_backend): 0x284 from 14.00 on, 0x282 before.
        assertEquals(0x282, read32(Power.buildPowerRequestBody(0x13600007, 2), 48))
        assertEquals(0x284, read32(Power.buildPowerRequestBody(0x14200007, 3), 48))
        assertEquals(0x284, read32(Power.buildPowerRequestBody(0x14220000, 3), 48))
        assertEquals(0x284, read32(Power.buildPowerRequestBody(0x14400005, 3), 48))
        assertEquals(0x284, read32(Power.buildPowerRequestBody(0x15000000, 3), 48))
    }

    @Test
    fun firmware1400To1421KeepTheOldCodeAsASecondTry() {
        // Issues #41 (14.00) and #95 (14.10): 0x282 is answered with 0x6.
        assertEquals(listOf(0x284, 0x282), Power.productCodes(0x14000000))
        assertEquals(listOf(0x284, 0x282), Power.productCodes(0x14100003))
        assertEquals(listOf(0x284), Power.productCodes(0x14220000))
        assertEquals(listOf(0x282), Power.productCodes(0x13600007))
        assertEquals(0x282, read32(Power.buildPowerRequestBody(0x14100003, 3, productCode = 0x282), 48))
    }

    @Test
    fun firmwareAndHardwareAreWritten() {
        val body = Power.buildPowerRequestBody(0x14400005, 3, "C0151B1C2EAE")
        assertEquals(0x14400005, read32(body, 76))
        assertEquals(0x14400005, read32(body, 84))
        assertEquals(3, read32(body, 44))
    }
}
