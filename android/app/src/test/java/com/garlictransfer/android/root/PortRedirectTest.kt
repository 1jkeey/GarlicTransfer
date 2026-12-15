package com.garlictransfer.android.root

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

// 0.5.2: kernels without ip_unprivileged_port_start (before Linux 4.11).
class PortRedirectTest {
    @Test
    fun theRedirectionSendsThePs5PortsToTheHighPortsInItsOwnChains() {
        val script = RootHelper.redirectCommands().joinToString("\n")
        assertTrue("--dport 1004 -j REDIRECT --to-ports 41004" in script)
        assertTrue("--dport 1005 -j REDIRECT --to-ports 41005" in script)
        assertTrue("-p udp --dport 1006 -j REDIRECT --to-ports 41006" in script)
        assertTrue("--sport 41007 -j MASQUERADE --to-ports 1006" in script)
        assertTrue("-I PREROUTING -j GTE_PRE" in script)
        assertTrue("-I POSTROUTING -j GTE_POST" in script)
        val removal = RootHelper.removeRedirectCommands().joinToString("\n")
        assertTrue("-D PREROUTING -j GTE_PRE" in removal && "-X GTE_PRE" in removal)
        assertTrue("-D POSTROUTING -j GTE_POST" in removal && "-X GTE_POST" in removal)
    }

    @Test
    fun theRulesReadBackFromIptablesTellWhetherTheRedirectionIsInPlace() {
        val rules = listOf(
            "-N GTE_PRE",
            "-A GTE_PRE -p tcp -m tcp --dport 1004 -j REDIRECT --to-ports 41004",
            "-A GTE_PRE -p tcp -m tcp --dport 1005 -j REDIRECT --to-ports 41005",
            "-A GTE_PRE -p udp -m udp --dport 1006 -j REDIRECT --to-ports 41006",
            "-N GTE_POST",
            "-A GTE_POST -p udp -m udp --sport 41007 -j MASQUERADE --to-ports 1006",
        )
        assertTrue(RootHelper.redirectInPlace(rules))
        assertFalse(RootHelper.redirectInPlace(rules.dropLast(1)))
        assertFalse(RootHelper.redirectInPlace(listOf("iptables: No chain/target/match by that name.")))
        assertEquals(41004, RootHelper.REDIRECT_COMMAND_PORT)
    }
}
