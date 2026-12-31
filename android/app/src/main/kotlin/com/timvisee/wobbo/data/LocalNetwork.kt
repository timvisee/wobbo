// Android 17 and newer only let an app reach servers on the local network after
// asking. Without it, those look like they are down.

package com.timvisee.wobbo.data

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import java.net.InetAddress
import java.net.UnknownHostException

const val LOCAL_NETWORK = Manifest.permission.ACCESS_LOCAL_NETWORK

fun Context.lacksLocalNetwork(): Boolean = Build.VERSION.SDK_INT >= 37 && checkSelfPermission(LOCAL_NETWORK) != PackageManager.PERMISSION_GRANTED

/** Whether it's an address at home, at work or in a VPN. */
fun isLocal(address: InetAddress): Boolean {
    val bytes = address.address.map { it.toInt() and 0xFF }
    return address.isSiteLocalAddress || address.isLinkLocalAddress ||
        (bytes.size == 4 && bytes[0] == 100 && bytes[1] in 64..127) || (bytes.size == 16 && bytes[0] and 0xFE == 0xFC)
}

/** Names can be of something local too. */
suspend fun isLocal(server: String): Boolean = withContext(Dispatchers.IO) {
    val host = server.toHttpUrlOrNull()?.host ?: return@withContext false
    host.endsWith(".local") || try {
        InetAddress.getAllByName(host).any(::isLocal)
    } catch (error: UnknownHostException) {
        false
    }
}
