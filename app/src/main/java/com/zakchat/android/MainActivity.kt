package com.zakchat.android

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import com.zakchat.android.notification.BackgroundSyncScheduler
import com.zakchat.android.notification.NotificationRouter
import com.zakchat.android.ui.ZakChatApp
import ui.feice.mochi.utils.mochiEnableEdgeToEdge

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        mochiEnableEdgeToEdge()
        super.onCreate(savedInstanceState)
        NotificationRouter.openFromIntent(intent)
        val graph = (application as ZakChatApplication).graph
        setContent {
            ZakChatApp(graph)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        NotificationRouter.openFromIntent(intent)
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations) {
            BackgroundSyncScheduler.enqueueImmediate(applicationContext)
        }
    }
}
