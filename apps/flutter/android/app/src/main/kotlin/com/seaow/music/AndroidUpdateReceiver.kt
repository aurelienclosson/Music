package com.seaow.music

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Explicit PackageInstaller callback, also started after our own package is replaced. */
class AndroidUpdateReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val pending = goAsync()
        AndroidUpdateController.get(context).receive(intent) { pending.finish() }
    }
}
