package com.zakchat.android.ui.icons

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zakchat.android.R
import ui.feice.mochi.icons.MochiIconStyle
import ui.feice.mochi.theme.LocalContentColor

/** 本机 SF Symbol 名 -> Android VectorDrawable 资源。 */
internal val SfDrawableIds: Map<String, Int> = mapOf(
    "alarm.slash" to R.drawable.sf_alarm_slash,
    "antenna.radiowaves.left.and.right" to R.drawable.sf_antenna_radiowaves_left_and_right,
    "apple.terminal" to R.drawable.sf_apple_terminal,
    "arrow.clockwise" to R.drawable.sf_arrow_clockwise,
    "arrow.counterclockwise" to R.drawable.sf_arrow_counterclockwise,
    "arrow.down.to.line" to R.drawable.sf_arrow_down_to_line,
    "arrow.right" to R.drawable.sf_arrow_right,
    "arrow.up.arrow.down" to R.drawable.sf_arrow_up_arrow_down,
    "arrow.uturn.backward" to R.drawable.sf_arrow_uturn_backward,
    "arrow.uturn.forward" to R.drawable.sf_arrow_uturn_forward,
    "arrowshape.turn.up.left" to R.drawable.sf_arrowshape_turn_up_left,
    "arrowshape.turn.up.right" to R.drawable.sf_arrowshape_turn_up_right,
    "at" to R.drawable.sf_at,
    "bell" to R.drawable.sf_bell,
    "book" to R.drawable.sf_book,
    "bookmark" to R.drawable.sf_bookmark,
    "bubble.left" to R.drawable.sf_bubble_left,
    "bubble.left.and.bubble.right" to R.drawable.sf_bubble_left_and_bubble_right,
    "bubble.left.and.exclamationmark.bubble.right" to R.drawable.sf_bubble_left_and_exclamationmark_bubble_right,
    "calendar" to R.drawable.sf_calendar,
    "camera" to R.drawable.sf_camera,
    "cart" to R.drawable.sf_cart,
    "chart.bar" to R.drawable.sf_chart_bar,
    "checklist" to R.drawable.sf_checklist,
    "checkmark" to R.drawable.sf_checkmark,
    "checkmark.seal.text.page" to R.drawable.sf_checkmark_seal_text_page,
    "chevron.down" to R.drawable.sf_chevron_down,
    "chevron.right" to R.drawable.sf_chevron_right,
    "chevron.up" to R.drawable.sf_chevron_up,
    "clock" to R.drawable.sf_clock,
    "clock.arrow.trianglehead.2.counterclockwise.rotate.90" to R.drawable.sf_clock_arrow_trianglehead_2_counterclockwise_rotate_90,
    "cloud" to R.drawable.sf_cloud,
    "compass.drawing" to R.drawable.sf_compass_drawing,
    "creditcard" to R.drawable.sf_creditcard,
    "crown" to R.drawable.sf_crown,
    "document" to R.drawable.sf_document,
    "document.on.document" to R.drawable.sf_document_on_document,
    "ellipsis" to R.drawable.sf_ellipsis,
    "envelope" to R.drawable.sf_envelope,
    "exclamationmark.octagon" to R.drawable.sf_exclamationmark_octagon,
    "externaldrive" to R.drawable.sf_externaldrive,
    "eye.half.closed" to R.drawable.sf_eye_half_closed,
    "face.smiling" to R.drawable.sf_face_smiling,
    "flag" to R.drawable.sf_flag,
    "folder" to R.drawable.sf_folder,
    "gearshape" to R.drawable.sf_gearshape,
    "gift" to R.drawable.sf_gift,
    "globe" to R.drawable.sf_globe,
    "heart" to R.drawable.sf_heart,
    "house" to R.drawable.sf_house,
    "icloud.and.arrow.up" to R.drawable.sf_icloud_and_arrow_up,
    "info" to R.drawable.sf_info,
    "internaldrive" to R.drawable.sf_internaldrive,
    "iphone" to R.drawable.sf_iphone,
    "key" to R.drawable.sf_key,
    "lightbulb" to R.drawable.sf_lightbulb,
    "line.3.horizontal.decrease" to R.drawable.sf_line_3_horizontal_decrease,
    "link" to R.drawable.sf_link,
    "list.bullet" to R.drawable.sf_list_bullet,
    "location" to R.drawable.sf_location,
    "lock" to R.drawable.sf_lock,
    "magnifyingglass" to R.drawable.sf_magnifyingglass,
    "map" to R.drawable.sf_map,
    "mappin" to R.drawable.sf_mappin,
    "megaphone" to R.drawable.sf_megaphone,
    "message" to R.drawable.sf_message,
    "message.badge.fill" to R.drawable.sf_message_badge_fill,
    "microphone" to R.drawable.sf_microphone,
    "moon" to R.drawable.sf_moon,
    "music.note" to R.drawable.sf_music_note,
    "paintpalette" to R.drawable.sf_paintpalette,
    "paperplane" to R.drawable.sf_paperplane,
    "pause" to R.drawable.sf_pause,
    "pencil" to R.drawable.sf_pencil,
    "person" to R.drawable.sf_person,
    "person.2" to R.drawable.sf_person_2,
    "person.badge.checkmark" to R.drawable.sf_person_badge_checkmark,
    "person.crop.circle" to R.drawable.sf_person_crop_circle,
    "person.fill.xmark" to R.drawable.sf_person_fill_xmark,
    "phone" to R.drawable.sf_phone,
    "photo" to R.drawable.sf_photo,
    "photo.stack" to R.drawable.sf_photo_stack,
    "pin" to R.drawable.sf_pin,
    "play" to R.drawable.sf_play,
    "plus" to R.drawable.sf_plus,
    "questionmark" to R.drawable.sf_questionmark,
    "rectangle.bottomhalf.filled" to R.drawable.sf_rectangle_bottomhalf_filled,
    "rectangle.portrait.and.arrow.right" to R.drawable.sf_rectangle_portrait_and_arrow_right,
    "server.rack" to R.drawable.sf_server_rack,
    "shield" to R.drawable.sf_shield,
    "shield.lefthalf.filled" to R.drawable.sf_shield_lefthalf_filled,
    "slider.horizontal.3" to R.drawable.sf_slider_horizontal_3,
    "sparkles" to R.drawable.sf_sparkles,
    "speaker.wave.2" to R.drawable.sf_speaker_wave_2,
    "square.and.arrow.up" to R.drawable.sf_square_and_arrow_up,
    "square.grid.2x2" to R.drawable.sf_square_grid_2x2,
    "star" to R.drawable.sf_star,
    "sun.max" to R.drawable.sf_sun_max,
    "tag" to R.drawable.sf_tag,
    "text.alignleft" to R.drawable.sf_text_alignleft,
    "trash" to R.drawable.sf_trash,
    "tray" to R.drawable.sf_tray,
    "video" to R.drawable.sf_video,
    "wifi" to R.drawable.sf_wifi,
    "xmark" to R.drawable.sf_xmark,
)

/**
 * 统一 App 图标：使用本机 Apple SF Symbols SVG 转成的 vector drawable，保持 mochi 承托/尺寸/颜色与无障碍。
 * 兼容旧 Lucide 名称与服务端 SF Symbol 名称；未知/非法名称不绘制（调用方按需回退）。
 */
@Composable
fun SfIcon(
    name: String,
    modifier: Modifier = Modifier,
    style: MochiIconStyle = MochiIconStyle.Outline,
    tint: Color = LocalContentColor.current,
    size: Dp = 22.dp,
    contentDescription: String? = null,
    optical: Boolean = true,
) {
    val symbol = resolveSfSymbolName(name) ?: return
    val resId = SfDrawableIds[symbol] ?: return
    Image(
        painter = painterResource(resId),
        contentDescription = contentDescription,
        modifier = modifier.size(size),
        colorFilter = ColorFilter.tint(tint),
        contentScale = ContentScale.Fit,
    )
}

/** 图标名是否可用（用于 AI 卡片未知/非法 icon 兜底判断）。 */
internal fun isKnownSfIcon(name: String?): Boolean = resolveSfSymbolName(name) != null
