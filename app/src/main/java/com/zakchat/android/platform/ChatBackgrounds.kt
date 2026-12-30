package com.zakchat.android.platform

/** 聊天背景类型：默认（跟随主题）、纯色、内置纹理。 */
enum class ChatBackgroundKind { Default, Solid, Pattern }

/**
 * 聊天背景选项（纯色 / 内置图，不依赖第三方库或外部资源）。
 * 颜色分别提供浅色与深色两种，保证 iOS 配色 / 液态玻璃默认主题下可读。
 */
data class ChatBackgroundOption(
    val id: String,
    val label: String,
    val kind: ChatBackgroundKind,
    val lightArgb: Long = 0L,
    val darkArgb: Long = 0L,
    val patternLightArgb: Long = 0L,
    val patternDarkArgb: Long = 0L,
)

object ChatBackgrounds {
    val options: List<ChatBackgroundOption> = listOf(
        ChatBackgroundOption(
            id = ChatBackgroundIds.DEFAULT,
            label = "默认",
            kind = ChatBackgroundKind.Default,
        ),
        ChatBackgroundOption(
            id = ChatBackgroundIds.SOLID_MIST,
            label = "薄雾",
            kind = ChatBackgroundKind.Solid,
            lightArgb = 0xFFE8EEF3,
            darkArgb = 0xFF182026,
        ),
        ChatBackgroundOption(
            id = ChatBackgroundIds.SOLID_WARM,
            label = "暖砂",
            kind = ChatBackgroundKind.Solid,
            lightArgb = 0xFFF7EFE4,
            darkArgb = 0xFF251E17,
        ),
        ChatBackgroundOption(
            id = ChatBackgroundIds.SOLID_MINT,
            label = "薄荷",
            kind = ChatBackgroundKind.Solid,
            lightArgb = 0xFFE6F3EB,
            darkArgb = 0xFF14241C,
        ),
        ChatBackgroundOption(
            id = ChatBackgroundIds.SOLID_SKY,
            label = "晴空",
            kind = ChatBackgroundKind.Solid,
            lightArgb = 0xFFE5F0FB,
            darkArgb = 0xFF14212E,
        ),
        ChatBackgroundOption(
            id = ChatBackgroundIds.SOLID_DUSK,
            label = "暮紫",
            kind = ChatBackgroundKind.Solid,
            lightArgb = 0xFFEEEAF8,
            darkArgb = 0xFF1F1A2B,
        ),
        ChatBackgroundOption(
            id = ChatBackgroundIds.PATTERN_WAVES,
            label = "波纹",
            kind = ChatBackgroundKind.Pattern,
            lightArgb = 0xFFEDF3F8,
            darkArgb = 0xFF15202A,
            patternLightArgb = 0xFFB7CEE0,
            patternDarkArgb = 0xFF33495C,
        ),
        ChatBackgroundOption(
            id = ChatBackgroundIds.PATTERN_DOTS,
            label = "圆点",
            kind = ChatBackgroundKind.Pattern,
            lightArgb = 0xFFF6F2EA,
            darkArgb = 0xFF1D1B18,
            patternLightArgb = 0xFFDCCFB8,
            patternDarkArgb = 0xFF463F33,
        ),
    )

    val defaultOption: ChatBackgroundOption = options.first()

    fun byId(id: String?): ChatBackgroundOption =
        options.firstOrNull { it.id == id } ?: defaultOption

    fun backgroundColorArgb(option: ChatBackgroundOption, dark: Boolean): Long =
        if (dark) option.darkArgb else option.lightArgb

    fun patternColorArgb(option: ChatBackgroundOption, dark: Boolean): Long =
        if (dark) option.patternDarkArgb else option.patternLightArgb

    fun isKnownId(id: String?): Boolean = options.any { it.id == id }
}
