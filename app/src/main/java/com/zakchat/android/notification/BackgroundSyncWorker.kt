package com.zakchat.android.notification

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.zakchat.android.ZakChatApplication
import com.zakchat.android.data.repository.SyncStatus
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.TimeUnit

/**
 * 后台同步调度：
 * - 周期任务每 15 分钟（WorkManager 最小周期）在联网约束下拉取 sync 增量，Doze 下由系统在工作窗口执行；
 * - App 退到后台时（MainActivity.onStop）额外投递一次约 3 秒后的即时同步，进程被杀后由 WorkManager 接管重启；
 * - 指数退避 30 秒起，失败最多重试；无登录会话时直接成功退出。
 */
object BackgroundSyncScheduler {
    const val PERIODIC_WORK_NAME = "zakchat_periodic_bg_sync"
    const val IMMEDIATE_WORK_NAME = "zakchat_immediate_bg_sync"
    private const val PERIOD_MINUTES = 15L
    private const val IMMEDIATE_DELAY_SECONDS = 3L

    fun schedulePeriodic(context: Context) {
        val appContext = context.applicationContext
        val request = PeriodicWorkRequestBuilder<BackgroundSyncWorker>(PERIOD_MINUTES, TimeUnit.MINUTES)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
            .addTag("zakchat_bg_sync")
            .build()
        WorkManager.getInstance(appContext).enqueueUniquePeriodicWork(
            PERIODIC_WORK_NAME,
            ExistingPeriodicWorkPolicy.UPDATE,
            request,
        )
    }

    fun enqueueImmediate(context: Context) {
        val appContext = context.applicationContext
        val request = OneTimeWorkRequestBuilder<BackgroundSyncWorker>()
            .setInitialDelay(IMMEDIATE_DELAY_SECONDS, TimeUnit.SECONDS)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
            .addTag("zakchat_bg_sync")
            .build()
        WorkManager.getInstance(appContext).enqueueUniqueWork(
            IMMEDIATE_WORK_NAME,
            ExistingWorkPolicy.KEEP,
            request,
        )
    }
}

/** WorkManager 后台同步：拉取 sync 增量并发布新消息本地通知（与前台共用去重水位）。 */
class BackgroundSyncWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {
    override suspend fun doWork(): Result {
        val app = applicationContext as? ZakChatApplication ?: return Result.success()
        val graph = app.graph
        if (!graph.session.hasSession()) return Result.success()
        NotificationCenter.ensureBaselineBeforeSync()
        val finished = withTimeoutOrNull(SYNC_TIMEOUT_MS) {
            runCatching { graph.sync.syncOnce() }
            true
        } ?: false
        NotificationCenter.dispatchFromRepository()
        val offline = graph.sync.status.value is SyncStatus.Offline
        if (!finished || offline) {
            return if (runAttemptCount < 2) Result.retry() else Result.success()
        }
        return Result.success()
    }

    companion object {
        private const val SYNC_TIMEOUT_MS = 45_000L
    }
}
