package com.garlictransfer.android.root

import com.topjohnwu.superuser.Shell
import java.io.File
import java.net.DatagramSocket
import java.net.InetSocketAddress
import java.net.ServerSocket

/**
 * The upload path binds TCP 1004/1005 and UDP 1006. Ports below
 * /proc/sys/net/ipv4/ip_unprivileged_port_start (1024 on stock kernels) are privileged,
 * so on most devices upload needs root; some kernels (and emulators) allow low ports directly.
 */
object Ports {
    const val COMMAND_PORT = 1004
    const val DATA_PORT = 1005
    const val DISCOVERY_PORT = 1006
    const val HIGHEST_NEEDED = DISCOVERY_PORT

    fun unprivilegedPortStart(): Int? = runCatching {
        File("/proc/sys/net/ipv4/ip_unprivileged_port_start").readText().trim().toInt()
    }.getOrNull()

    /** True when the needed ports are privileged for this app (root required to bind them). */
    fun lowPortsBlocked(): Boolean {
        // SELinux denies untrusted apps the /proc sysctl read, so fall back to a trial bind.
        unprivilegedPortStart()?.let { return it > HIGHEST_NEEDED }
        return !probeLowPorts()
    }

    private fun probeLowPorts(): Boolean {
        return try {
            ServerSocket().use { it.bind(InetSocketAddress(COMMAND_PORT)) }
            ServerSocket().use { it.bind(InetSocketAddress(DATA_PORT)) }
            DatagramSocket(null).use { it.bind(InetSocketAddress(DISCOVERY_PORT)) }
            true
        } catch (failure: Exception) {
            val message = failure.message ?: return false
            // EADDRINUSE means the kernel allows the port (often our own server holding it).
            message.contains("EADDRINUSE") || message.contains("Address already in use")
        }
    }
}

/** Root as the app sees it: no su at all, su present but not granted to the app yet, or granted. */
enum class RootState { NONE, NOT_GRANTED, GRANTED }

object RootHelper {
    // Where Magisk, KernelSU, APatch and older SuperSU put su (or its marker).
    private val SU_PATHS = listOf(
        "/system/bin/su", "/system/xbin/su", "/sbin/su", "/su/bin/su", "/system/sbin/su",
        "/vendor/bin/su", "/debug_ramdisk/su", "/data/adb/magisk", "/data/adb/ksu", "/data/adb/ap",
    )

    /** True when a su binary can be seen (the app may not have been granted root yet). */
    fun suPresent(): Boolean {
        if (SU_PATHS.any { runCatching { File(it).exists() }.getOrDefault(false) }) return true
        val path = System.getenv("PATH") ?: return false
        return path.split(':').any { dir -> runCatching { File(dir, "su").exists() }.getOrDefault(false) }
    }

    /** What is known without asking: never shows a root prompt. */
    fun state(): RootState = when {
        runCatching { Shell.isAppGrantedRoot() == true }.getOrDefault(false) -> RootState.GRANTED
        suPresent() -> RootState.NOT_GRANTED
        else -> RootState.NONE
    }

    /**
     * Asks su for a root shell. Magisk, KernelSU or APatch show their "Allow?" prompt the
     * first time. Blocking: call it off the main thread. A shell refused earlier is closed
     * first, so a new tap asks again instead of reusing the refusal.
     */
    fun requestRoot(): Boolean = runCatching {
        Shell.getCachedShell()?.let { if (!it.isRoot) it.close() }
        Shell.getShell().isRoot
    }.getOrDefault(false)

    fun isRootAvailable(): Boolean = requestRoot()

    /**
     * Lowers the unprivileged-port floor to 1004 via a root shell so the upload server can
     * bind TCP 1004/1005 and UDP 1006. Some ROMs have no sysctl binary: the value is then
     * written to /proc directly. The floor is read back to be sure. Resets on reboot.
     */
    fun allowLowPorts(): Boolean = setPortFloor(Ports.COMMAND_PORT)

    fun restoreDefaultPortFloor(): Boolean = setPortFloor(1024)

    private const val PORT_FLOOR = "/proc/sys/net/ipv4/ip_unprivileged_port_start"

    private fun setPortFloor(value: Int): Boolean = runCatching {
        Shell.cmd(
            "sysctl -w net.ipv4.ip_unprivileged_port_start=$value 2>/dev/null || echo $value > $PORT_FLOOR",
        ).exec()
        val now = Shell.cmd("cat $PORT_FLOOR").exec().out.firstOrNull()?.trim()?.toIntOrNull()
        now == value
    }.getOrDefault(false)
}
