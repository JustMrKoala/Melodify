package com.justmrkoala.melodify

import android.Manifest
import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import com.justmrkoala.melodify.ui.AppScreen
import com.justmrkoala.melodify.ui.AppModel

class MainActivity : ComponentActivity() {
    private val model: AppModel by viewModels()
    private val askNotifications = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val dark = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(dark, dark)
        if (Build.VERSION.SDK_INT >= 33 && savedInstanceState == null) askNotifications.launch(Manifest.permission.POST_NOTIFICATIONS)
        if (savedInstanceState == null) shared(intent)
        setContent { AppScreen(model) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        shared(intent)
    }

    private fun shared(i: Intent) {
        if (i.action != Intent.ACTION_SEND) return
        val text = i.getStringExtra(Intent.EXTRA_TEXT) ?: return
        model.openSearch(Regex("""https?://\S+""").find(text)?.value ?: text)
    }

    override fun onStart() {
        super.onStart()
        model.app.player.connect()
        model.app.downloads.resume()
    }

    override fun onStop() {
        model.app.player.disconnect()
        super.onStop()
    }
}
