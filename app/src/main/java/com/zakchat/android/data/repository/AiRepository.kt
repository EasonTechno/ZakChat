package com.zakchat.android.data.repository

import com.zakchat.android.data.model.AiConfig
import com.zakchat.android.data.model.AiConfigTestResult
import com.zakchat.android.data.model.AiSuggestionsResult
import com.zakchat.android.data.remote.ZakChatApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** 用户级 BYOK AI 配置：设置页读写、连接测试与主页智能建议。 */
interface AiRepository {
    val config: StateFlow<AiConfig?>
    suspend fun refreshConfig(): Result<AiConfig>
    suspend fun saveConfig(provider: String, baseUrl: String?, model: String, apiKey: String?): Result<AiConfig>
    suspend fun removeConfig(): Result<Unit>
    suspend fun testConnection(): Result<AiConfigTestResult>
    suspend fun suggestions(
        refresh: Boolean = false,
        context: String? = null,
        mode: String? = null,
        replaceCardId: String? = null,
    ): Result<AiSuggestionsResult>
    fun clearCache()
}

class LocalAiRepository(private val api: ZakChatApi) : AiRepository {
    private val _config = MutableStateFlow<AiConfig?>(null)
    override val config: StateFlow<AiConfig?> = _config.asStateFlow()

    override suspend fun refreshConfig(): Result<AiConfig> = runCatching {
        api.fetchAiConfig().also { _config.value = it }
    }

    override suspend fun saveConfig(provider: String, baseUrl: String?, model: String, apiKey: String?): Result<AiConfig> = runCatching {
        api.putAiConfig(provider, baseUrl, model, apiKey).also { _config.value = it }
    }

    override suspend fun removeConfig(): Result<Unit> = runCatching {
        api.deleteAiConfig()
        _config.value = AiConfig(configured = false, hasKey = false)
    }

    override suspend fun testConnection(): Result<AiConfigTestResult> = runCatching {
        api.testAiConfig()
    }

    override suspend fun suggestions(
        refresh: Boolean,
        context: String?,
        mode: String?,
        replaceCardId: String?,
    ): Result<AiSuggestionsResult> = runCatching {
        api.createAiSuggestions(refresh, context, mode, replaceCardId)
    }

    override fun clearCache() {
        _config.value = null
    }
}
