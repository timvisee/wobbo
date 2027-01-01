package com.timvisee.wobbo

import android.icu.util.ULocale
import android.icu.text.RuleBasedCollator
import android.icu.text.Collator
import android.app.Application
import android.content.Context
import android.content.res.Configuration
import android.net.ConnectivityManager
import android.net.Network
import android.text.format.DateFormat
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import com.timvisee.wobbo.core.Formatting
import com.timvisee.wobbo.data.Accounts
import com.timvisee.wobbo.data.KeystoreVault
import com.timvisee.wobbo.data.Vault
import com.timvisee.wobbo.notify.Notifier
import com.timvisee.wobbo.notify.SyncWorker
import com.timvisee.wobbo.widget.Shortcuts
import com.timvisee.wobbo.widget.Widgets
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

open class App : Application() {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    lateinit var accounts: Accounts
        private set
    lateinit var notifier: Notifier
        private set

    protected open fun vault(): Vault = KeystoreVault()

    override fun onCreate() {
        super.onCreate()
        updateFormats()
        // The same as on the website.
        val order = (Collator.getInstance(ULocale.ENGLISH) as RuleBasedCollator).apply { numericCollation = true }.freeze()
        Formatting.names = Comparator { a, b -> order.compare(a, b) }
        notifier = Notifier(this)
        accounts = Accounts(this, vault(), scope, onChanged = { notifier.planSoon(it); Widgets.updateSoon(this) }, onRemoved = { notifier.forget(it); Widgets.updateSoon(this) })
        scope.launch { accounts.start() }
        ProcessLifecycleOwner.get().lifecycle.addObserver(Visibility())
        SyncWorker.schedule(this)
        scope.launch { Shortcuts.publish(this@App) }
        // Another account, or none anymore.
        scope.launch { accounts.current.collect { Widgets.updateSoon(this@App) } }
        // Not only once something fails, as a change can wait for this.
        getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                accounts.current.value?.reconnect()
            }
        })
    }

    /** The theme of the device. */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        Widgets.updateSoon(this)
    }

    /** The clock and the language can change while the app runs. */
    fun updateFormats() {
        Formatting.pattern = { parts -> DateFormat.getBestDateTimePattern(Formatting.locale, parts) }
        Formatting.device12 = !DateFormat.is24HourFormat(this)
    }

    private inner class Visibility : DefaultLifecycleObserver {
        private var hiding: Job? = null

        override fun onStart(owner: LifecycleOwner) {
            hiding?.cancel()
            updateFormats()
            accounts.setVisible(true)
        }

        override fun onStop(owner: LifecycleOwner) {
            hiding = scope.launch {
                val space = accounts.current.value
                space?.settle()
                // Someone may only be looking something up.
                delay(5_000)
                accounts.setVisible(false)
                if (space != null && space.connection.value.waiting > 0) SyncWorker.send(this@App)
            }
        }
    }
}

val Context.app get() = applicationContext as App
