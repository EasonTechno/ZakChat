package com.zakchat.android

import android.app.Application
import com.zakchat.android.notification.NotificationCenter

class ZakChatApplication : Application() {
    lateinit var graph: AppGraph
        private set

    override fun onCreate() {
        super.onCreate()
        graph = AppGraph(this)
        NotificationCenter.install(this, graph)
    }
}
