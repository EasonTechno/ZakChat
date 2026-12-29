package com.zakchat.android.ui.screens

import com.zakchat.android.data.model.AiSuggestionCard

/** 结构化智能建议卡片的纯 Kotlin 解析（可单测）：动作白名单、强调色、图标与字段规整。 */
internal enum class AiCardAction {
    OpenChats,
    OpenContacts,
    OpenMoments,
    OpenMe,
    ComposeMoment,
    OpenAiSettings,
    OpenNotifications,
    OpenAppearance,
    OpenAbout,
    OpenStorage,
    RefreshSuggestions,
}

internal enum class AiCardAccent { Accent, Accent2, Neutral }

internal data class ResolvedAiCard(
    val id: String,
    val title: String,
    val body: String,
    val icon: String?,
    val accent: AiCardAccent,
    val actionLabel: String?,
    val action: AiCardAction?,
)

internal fun parseAiCardAction(raw: String?): AiCardAction? {
    val normalized = raw?.trim()?.lowercase()?.trimEnd('/')?.takeIf { it.isNotEmpty() && it.length <= 160 } ?: return null
    return when (normalized) {
        "open_chats", "chats", "zk://chats", "zk://chat", "zk://messages", "zk://home/chats" -> AiCardAction.OpenChats
        "open_contacts", "contacts", "zk://contacts", "zk://home/contacts" -> AiCardAction.OpenContacts
        "open_moments", "moments", "zk://moments", "zk://home/moments" -> AiCardAction.OpenMoments
        "open_me", "me", "zk://me", "zk://profile", "zk://home/me" -> AiCardAction.OpenMe
        "compose_moment", "new_moment", "zk://moments/compose", "zk://compose" -> AiCardAction.ComposeMoment
        "open_ai_settings", "ai_settings", "zk://settings/ai" -> AiCardAction.OpenAiSettings
        "open_notifications", "notifications", "zk://settings/notifications" -> AiCardAction.OpenNotifications
        "open_appearance", "appearance", "zk://settings/appearance" -> AiCardAction.OpenAppearance
        "open_about", "about", "zk://settings/about" -> AiCardAction.OpenAbout
        "open_storage", "storage", "zk://settings/storage" -> AiCardAction.OpenStorage
        "refresh_suggestions", "refresh", "zk://refresh", "zk://suggestions/refresh" -> AiCardAction.RefreshSuggestions
        else -> null
    }
}

internal fun aiCardActionLabel(action: AiCardAction): String = when (action) {
    AiCardAction.OpenChats -> "去聊天"
    AiCardAction.OpenContacts -> "看联系人"
    AiCardAction.OpenMoments -> "看动态"
    AiCardAction.OpenMe -> "去我的"
    AiCardAction.ComposeMoment -> "发动态"
    AiCardAction.OpenAiSettings -> "去设置"
    AiCardAction.OpenNotifications -> "通知设置"
    AiCardAction.OpenAppearance -> "外观"
    AiCardAction.OpenAbout -> "关于"
    AiCardAction.OpenStorage -> "存储"
    AiCardAction.RefreshSuggestions -> "换一批"
}

internal fun parseAiCardAccent(raw: String?): AiCardAccent = when (raw?.trim()?.lowercase()) {
    "accent2", "accent-2", "accent_2", "secondary", "tertiary" -> AiCardAccent.Accent2
    "neutral", "muted", "gray", "grey" -> AiCardAccent.Neutral
    else -> AiCardAccent.Accent
}

/** 图标不是 Lucide 名称（小写字母/数字/连字符）时按 emoji/单字符处理。 */
internal fun aiCardIconIsEmoji(icon: String?): Boolean {
    val value = icon?.trim().orEmpty()
    if (value.isEmpty()) return false
    return !Regex("""^[a-z0-9][a-z0-9-]*$""").matches(value)
}

/** 过滤无效卡片、去重 id、裁剪长度，并解析白名单动作（未知 route 一律忽略）。 */
internal fun normalizeAiCards(cards: List<AiSuggestionCard>): List<ResolvedAiCard> {
    val used = HashSet<String>()
    val out = ArrayList<ResolvedAiCard>()
    cards.forEachIndexed { index, card ->
        val title = card.title.trim().take(60)
        val body = card.body.trim().take(240)
        if (title.isEmpty() && body.isEmpty()) return@forEachIndexed
        val baseId = card.id.trim().take(64).ifBlank { "card-${index + 1}" }
        var id = baseId
        var suffix = 2
        while (!used.add(id)) {
            id = "${baseId.take(54)}-$suffix"
            suffix += 1
        }
        val route = card.action?.route?.trim()?.takeIf { it.isNotEmpty() }
        val parsedAction = parseAiCardAction(route) ?: parseAiCardAction(card.action?.label)
        val fallbackLabel = parsedAction?.let { aiCardActionLabel(it) }
        val explicitLabel = card.action?.label?.trim()?.take(20)?.takeIf { it.isNotEmpty() }
        val actionLabel = if (parsedAction != null) {
            // 服务端 label 通常就是动作文案；若 label 其实是 route 字符串则回退默认文案
            if (explicitLabel != null && parseAiCardAction(explicitLabel) == null) explicitLabel else fallbackLabel
        } else {
            null
        }
        out += ResolvedAiCard(
            id = id,
            title = title.ifBlank { body.take(24) },
            body = body,
            icon = card.icon?.trim()?.take(32)?.takeIf { it.isNotEmpty() },
            accent = parseAiCardAccent(card.accent),
            actionLabel = actionLabel,
            action = parsedAction,
        )
    }
    return out
}
