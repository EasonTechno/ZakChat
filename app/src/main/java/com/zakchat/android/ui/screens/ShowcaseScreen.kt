package com.zakchat.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MediaImage
import kotlinx.collections.immutable.ImmutableList
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import ui.feice.mochi.basic.MochiActivityIndicator
import ui.feice.mochi.basic.MochiAvatar
import ui.feice.mochi.basic.MochiAvatarGroup
import ui.feice.mochi.basic.MochiBadge
import ui.feice.mochi.basic.MochiBadgedBox
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonGroup
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiCardStack
import ui.feice.mochi.basic.MochiCarousel
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiDropdown
import ui.feice.mochi.basic.MochiEditMenuItem
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiHeroIconButton
import ui.feice.mochi.basic.MochiIconButton
import ui.feice.mochi.basic.MochiItem
import ui.feice.mochi.basic.MochiLabeledIconButton
import ui.feice.mochi.basic.MochiLightbox
import ui.feice.mochi.basic.MochiLightboxState
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiLogView
import ui.feice.mochi.basic.MochiProgressBar
import ui.feice.mochi.basic.MochiRemovableChip
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiShareAction
import ui.feice.mochi.basic.MochiShareContact
import ui.feice.mochi.basic.MochiSharePreview
import ui.feice.mochi.basic.MochiShareSheet
import ui.feice.mochi.basic.MochiShareTarget
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiSlider
import ui.feice.mochi.basic.MochiStat
import ui.feice.mochi.basic.MochiStatRow
import ui.feice.mochi.basic.MochiStepSlider
import ui.feice.mochi.basic.MochiStepper
import ui.feice.mochi.basic.MochiSuggestionField
import ui.feice.mochi.basic.MochiSwitch
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.MochiTooltip
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiEditMenu
import ui.feice.mochi.basic.mochiLightboxSource
import ui.feice.mochi.basic.rememberMochiLightboxState
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.chart.MochiBarChart
import ui.feice.mochi.chart.MochiChartPoint
import ui.feice.mochi.effect.content.MochiExpandableText
import ui.feice.mochi.effect.privacy.MochiPrivacyStyle
import ui.feice.mochi.effect.privacy.mochiPrivacy
import ui.feice.mochi.icons.MochiIconStyle
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiEditableGrid
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.MochiSwipeAction
import ui.feice.mochi.list.MochiSwipeRow
import ui.feice.mochi.markdown.MochiMarkdown
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.picker.MochiCalendar
import ui.feice.mochi.picker.MochiColorWell
import ui.feice.mochi.picker.MochiDate
import ui.feice.mochi.picker.MochiDateSelection
import ui.feice.mochi.picker.MochiWheelPicker
import ui.feice.mochi.picker.MochiWheelPickerGroup
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

/**
 * 组件展示 / 设计系统页（P1 验收入口）：逐项展示已接入的 mochi 发布组件，交互与官方 demo 页面一致。
 */
@Composable
fun ShowcaseScreen() {
    val toast = LocalToast.current
    val sheet = rememberMochiSheetState()
    val shareSheet = rememberMochiSheetState()
    val lightbox = rememberMochiLightboxState()

    var chipSelected by rememberSaveable { mutableIntStateOf(0) }
    var segmentedIndex by rememberSaveable { mutableIntStateOf(0) }
    var switchOn by rememberSaveable { mutableStateOf(true) }
    var sliderValue by rememberSaveable { mutableFloatStateOf(0.4f) }
    var stepSliderIndex by rememberSaveable { mutableIntStateOf(2) }
    var stepperValue by rememberSaveable { mutableIntStateOf(3) }
    var textValue by rememberSaveable { mutableStateOf("") }
    var multiText by rememberSaveable { mutableStateOf("") }
    var suggestionQuery by rememberSaveable { mutableStateOf("") }
    var dialogVisible by remember { mutableStateOf(false) }
    var stackExpanded by rememberSaveable { mutableStateOf(false) }
    var cardStackIndex by rememberSaveable { mutableIntStateOf(0) }
    var calendarSelection by remember { mutableStateOf<MochiDateSelection>(MochiDateSelection.Single(MochiDate.today())) }
    var wheelIndex by rememberSaveable { mutableIntStateOf(1) }
    var demoColor by remember { mutableStateOf(Color(0xFF2B6A5A)) }
    var privacyHidden by rememberSaveable { mutableStateOf(true) }
    var dropdownOpen by remember { mutableStateOf(false) }
    var sortIndex by rememberSaveable { mutableIntStateOf(0) }
    val gridItems = remember { mutableStateListOf("卡片一", "卡片二", "卡片三", "卡片四") }
    val cities = remember { persistentListOf("北京", "上海", "深圳", "杭州", "成都") }
    val sortItems = remember { persistentListOf(MochiItem("最近"), MochiItem("名称"), MochiItem("大小")) }
    val cardStackItems = remember { persistentListOf("卡片一", "卡片二", "卡片三") }

    Box(Modifier.fillMaxSize()) {
        MochiLazyCompactTitleScaffold(
            title = "组件展示",
            subtitle = "mochi-compose 0.7.1 / 设计系统",
            navigationIcon = { MochiBackButton() },
        ) {
            item(key = "sc-buttons") {
                MochiListSection(header = "按钮 / Button", footer = "MochiButton / MochiButtonGroup / MochiHeroIconButton / MochiLabeledIconButton") {
                    Column(
                        modifier = Modifier.fillMaxWidth().padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            MochiButton(onClick = { toast.show("已点击主要按钮") }) { Text("主要") }
                            MochiButton(onClick = { toast.show("已点击 Tonal") }, style = MochiButtonStyle.Tonal) { Text("Tonal") }
                            MochiButton(onClick = { toast.show("已点击描边") }, style = MochiButtonStyle.Outlined) { Text("描边") }
                        }
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            MochiButtonGroup {
                                MochiIconButton(onClick = { toast.show("撤销") }) {
                                    MochiLucideIcon("undo-2", contentDescription = "撤销")
                                }
                                MochiIconButton(onClick = { toast.show("重做") }) {
                                    MochiLucideIcon("redo-2", contentDescription = "重做")
                                }
                            }
                            MochiHeroIconButton(onClick = { toast.show("播放") }) {
                                MochiLucideIcon("play", style = MochiIconStyle.Filled, contentDescription = "播放")
                            }
                            MochiLabeledIconButton(onClick = { toast.show("相册") }, label = "相册") {
                                MochiLucideIcon("images", contentDescription = "相册")
                            }
                            MochiLabeledIconButton(onClick = { toast.show("相机") }, label = "相机") {
                                MochiLucideIcon("camera", contentDescription = "相机")
                            }
                        }
                    }
                }
            }

            item(key = "sc-chips") {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        text = "芯片 / Chip",
                        style = MochiTheme.textStyles.subhead.emphasized(),
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                    MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                        persistentListOf("全部", "未读", "收藏").forEachIndexed { index, label ->
                            MochiChip(label = label, selected = chipSelected == index, onClick = { chipSelected = index })
                        }
                    }
                    MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                        MochiRemovableChip(label = "筛选条件", onRemove = { toast.show("已移除筛选") })
                    }
                }
            }

            item(key = "sc-segmented") {
                MochiListSection(header = "分段控件 / Segmented") {
                    Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        MochiSegmentedControl(
                            selectedIndex = segmentedIndex,
                            onSelect = { segmentedIndex = it },
                            items = persistentListOf("日", "周", "月", "年"),
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }

            item(key = "sc-toggles") {
                MochiListSection(header = "开关与步进 / Switch / Stepper") {
                    MochiListRow(
                        title = "自动回复",
                        subtitle = "MochiSwitch",
                        trailing = { MochiSwitch(checked = switchOn, onCheckedChange = { switchOn = it }) },
                    )
                    MochiListRow(
                        title = "步进数值",
                        subtitle = "MochiStepper（1–20）",
                        trailing = { MochiStepper(value = stepperValue, onValueChange = { stepperValue = it }, range = 1..20) },
                    )
                    MochiListTextFieldRow(
                        value = textValue,
                        onValueChange = { textValue = it },
                        label = "列表输入",
                        placeholder = "MochiListTextFieldRow",
                    )
                }
            }

            item(key = "sc-sliders") {
                MochiListSection(header = "滑块 / Slider") {
                    Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(
                            text = "连续滑块 ${(sliderValue * 100).toInt()}%",
                            style = MochiTheme.textStyles.footnote,
                            color = MochiTheme.colorScheme.onSurfaceVariant,
                        )
                        MochiSlider(value = sliderValue, onValueChange = { sliderValue = it })
                        Text(
                            text = "分段滑块 index $stepSliderIndex / 4",
                            style = MochiTheme.textStyles.footnote,
                            color = MochiTheme.colorScheme.onSurfaceVariant,
                        )
                        MochiStepSlider(value = stepSliderIndex, onValueChange = { stepSliderIndex = it }, count = 5)
                    }
                }
            }

            item(key = "sc-inputs") {
                MochiListSection(header = "输入 / TextField / SuggestionField") {
                    Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        MochiTextField(
                            value = textValue,
                            onValueChange = { textValue = it },
                            placeholder = "单行输入，带清除按钮",
                            clearButton = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        MochiTextField(
                            value = multiText,
                            onValueChange = { multiText = it.take(200) },
                            placeholder = "多行输入（最多 200 字）",
                            singleLine = false,
                            maxLines = 3,
                            maxLength = 200,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        MochiSuggestionField(
                            value = suggestionQuery,
                            onValueChange = { suggestionQuery = it },
                            suggestions = cities.filter { it.contains(suggestionQuery) || suggestionQuery.isBlank() }.toImmutableList(),
                            placeholder = "候选输入：输入城市名",
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }

            item(key = "sc-feedback") {
                MochiListSection(header = "反馈 / Toast / Dialog / Tooltip", footer = "MochiToastHost 在根级宿主；对话框与提示使用发布组件。") {
                    MochiListRow(
                        title = "显示 Toast",
                        subtitle = "MochiToastHost",
                        leading = { MochiLucideIcon("circle-check") },
                        chevron = true,
                        onClick = { toast.show("已保存", icon = { tint -> MochiLucideIcon("circle-check", tint = tint) }) },
                    )
                    MochiListRow(
                        title = "撤销 Toast",
                        subtitle = "showUndo",
                        leading = { MochiLucideIcon("rotate-ccw") },
                        chevron = true,
                        onClick = {
                            toast.showUndo("已删除动态", actionLabel = "撤销") {
                                toast.show("已撤销")
                            }
                        },
                    )
                    MochiListRow(
                        title = "打开对话框",
                        subtitle = "MochiDialog",
                        leading = { MochiLucideIcon("message-square") },
                        chevron = true,
                        onClick = { dialogVisible = true },
                    )
                    MochiListRow(
                        title = "打开底部面板",
                        subtitle = "MochiSheet + MochiSheetHeader + MochiSheetContent",
                        leading = { MochiLucideIcon("panel-bottom") },
                        chevron = true,
                        onClick = { sheet.show() },
                    )
                    MochiListRow(
                        title = "打开分享面板",
                        subtitle = "MochiShareSheet",
                        leading = { MochiLucideIcon("share-2") },
                        chevron = true,
                        onClick = { shareSheet.show() },
                    )
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiTooltip(text = "长按查看提示", modifier = Modifier.fillMaxWidth()) {
                            MochiButton(onClick = { toast.show("提示按钮") }, style = MochiButtonStyle.Tonal) {
                                Text("长按显示 Tooltip")
                            }
                        }
                    }
                }
            }

            item(key = "sc-menus") {
                MochiListSection(header = "菜单 / Dropdown / EditMenu") {
                    MochiListRow(
                        title = "排序方式",
                        subtitle = "MochiDropdown",
                        trailing = {
                            MochiDropdown(
                                expanded = dropdownOpen,
                                onExpandedChange = { dropdownOpen = it },
                                items = sortItems,
                                onItemClick = { index ->
                                    sortIndex = index
                                    toast.show("排序：${sortItems[index].label}")
                                },
                                selectedIndex = sortIndex,
                            ) {
                                Text(sortItems[sortIndex].label)
                            }
                        },
                    )
                }
            }

            item(key = "sc-editmenu") {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .mochiEditMenu(
                            items = persistentListOf(
                                MochiEditMenuItem("复制", icon = { tint -> MochiLucideIcon("copy", tint = tint) }) { toast.show("已复制") },
                                MochiEditMenuItem("收藏", icon = { tint -> MochiLucideIcon("star", tint = tint) }) { toast.show("已收藏") },
                                MochiEditMenuItem("删除", destructive = true, icon = { tint -> MochiLucideIcon("trash-2", tint = tint) }) { toast.show("已删除") },
                            ),
                        )
                        .clip(MochiRoundedRectangle(18.dp))
                        .background(MochiTheme.colorScheme.primaryContainer)
                        .padding(16.dp),
                ) {
                    Text(
                        text = "长按打开的 MochiEditMenu（复制 / 收藏 / 删除）",
                        style = MochiTheme.textStyles.body,
                        color = MochiTheme.colorScheme.onPrimaryContainer,
                    )
                }
            }

            item(key = "sc-lists") {
                MochiListSection(header = "列表 / List / SwipeRow") {
                    MochiSwipeRow(
                        actions = listOf(
                            MochiSwipeAction(
                                "删除",
                                MochiTheme.colorScheme.error,
                                onClick = { toast.show("左滑删除示例") },
                                removesRow = true,
                            ),
                        ),
                    ) {
                        MochiListRow(
                            title = "左滑查看操作",
                            subtitle = "MochiSwipeRow + MochiSwipeAction",
                            leading = { MochiLucideIcon("list") },
                        )
                    }
                    MochiListRow(
                        title = "列表行",
                        subtitle = "MochiListRow + MochiListStatusChip",
                        leading = { MochiLucideIcon("list-filter") },
                        status = { MochiListStatusChip(text = "状态") },
                        chevron = true,
                        onClick = { toast.show("点击列表行") },
                    )
                    MochiListButton(text = "列表按钮 / MochiListButton", onClick = { toast.show("点击列表按钮") })
                }
            }

            item(key = "sc-badges") {
                MochiListSection(header = "徽标、头像与统计 / Badge / Avatar / Stat") {
                    Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(18.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            MochiBadgedBox(badge = "3") { MochiLucideIcon("bell", size = 26.dp) }
                            MochiBadge(text = "99+")
                            MochiAvatar(initials = "ZC")
                            MochiAvatarGroup(
                                initials = persistentListOf("A", "B", "C", "D", "E"),
                                max = 4,
                            )
                        }
                        MochiStatRow(Modifier.fillMaxWidth()) {
                            MochiStat(value = "24", label = "延迟", unit = "ms")
                            MochiStat(value = "128", label = "消息")
                            MochiStat(value = "3", label = "会话")
                        }
                    }
                }
            }

            item(key = "sc-cardstack") {
                MochiListSection(header = "卡片堆叠 / CardStack") {
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiCardStack(
                            items = cardStackItems,
                            expanded = stackExpanded,
                            onExpandedChange = { stackExpanded = it },
                            key = { it },
                            title = "卡片堆叠",
                            collapseLabel = "收起",
                            onCardClick = { label -> toast.show("点击 $label") },
                        ) { label ->
                            Box(Modifier.fillMaxWidth().padding(16.dp)) {
                                Text(
                                    text = "$label / 点击展开/收起，卡片可横向滑动",
                                    style = MochiTheme.textStyles.body,
                                    color = MochiTheme.colorScheme.onSurface,
                                )
                            }
                        }
                    }
                }
            }

            item(key = "sc-editablegrid") {
                MochiListSection(header = "可编辑网格 / EditableGrid") {
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiEditableGrid(
                            items = gridItems.toImmutableList(),
                            key = { it },
                            onMove = { from, to ->
                                if (from in gridItems.indices && to in gridItems.indices) {
                                    val item = gridItems.removeAt(from)
                                    gridItems.add(to, item)
                                }
                            },
                            onItemClick = { label -> toast.show("点击 $label") },
                            minColumnWidth = 100.dp,
                            rowHeight = 84.dp,
                            spacing = 10.dp,
                        ) { label, _ ->
                            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                Text(label, style = MochiTheme.textStyles.body)
                            }
                        }
                    }
                }
            }

            item(key = "sc-carousel") {
                MochiListSection(header = "轮播 / Carousel / Pager") {
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiCarousel(pageCount = 3, height = 130.dp) { page ->
                            Box(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .background(MochiTheme.colorScheme.surfaceContainerHigh),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text("轮播 ${page + 1} / 3", style = MochiTheme.textStyles.titleMedium)
                            }
                        }
                    }
                }
            }

            item(key = "sc-lightbox") {
                MochiListSection(header = "灯箱 / Lightbox / Spotlight", footer = "点击缩略图进入全屏灯箱：双击缩放、下拉关闭、morph 回缩略图。") {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(14.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        (1..3).forEach { index ->
                            val key = "showcase-$index"
                            Box(
                                modifier = Modifier
                                    .size(84.dp)
                                    .mochiLightboxSource(lightbox, key = key, cornerRadius = 16.dp)
                                    .clip(MochiRoundedRectangle(16.dp))
                                    .background(MochiTheme.colorScheme.primaryContainer)
                                    .clickable { lightbox.open(key) },
                                contentAlignment = Alignment.Center,
                            ) {
                                MochiLucideIcon(
                                    "image",
                                    size = 32.dp,
                                    tint = MochiTheme.colorScheme.onPrimaryContainer,
                                )
                            }
                        }
                    }
                }
            }

            item(key = "sc-pickers") {
                MochiListSection(header = "滚轮与取色 / Wheel / ColorWell") {
                    Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        MochiWheelPickerGroup {
                            MochiWheelPicker(
                                items = persistentListOf("小份", "中份", "大份"),
                                selectedIndex = wheelIndex,
                                onSelectedIndexChange = { wheelIndex = it },
                                modifier = Modifier.weight(1f),
                            )
                        }
                        MochiListRow(
                            title = "取色器",
                            subtitle = "MochiColorWell → MochiColorPickerSheet",
                            trailing = {
                                MochiColorWell(
                                    color = demoColor,
                                    onColorChange = {
                                        demoColor = it
                                        toast.show("已选择颜色")
                                    },
                                    title = "选择颜色",
                                )
                            },
                        )
                    }
                }
            }

            item(key = "sc-calendar") {
                MochiListSection(header = "日历 / Calendar") {
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiCalendar(
                            selection = calendarSelection,
                            onSelectionChange = { calendarSelection = it },
                        )
                    }
                }
            }

            item(key = "sc-expandable") {
                MochiListSection(header = "可展开文本 / ExpandableText") {
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiExpandableText(
                            text = "MochiExpandableText 会先显示前几行文本并在末尾给出展开标签；点击展开后显示全文，再次点击收起。" +
                                "ZakChat 将它与 mochi 的排版样式、弹簧动效结合，用于朋友圈长文、人格描述与系统公告。" +
                                "展开与收起时下方内容会跟随高度动画平滑移动；当文本本身不足折叠行数时不会出现展开标签。",
                            initiallyExpanded = false,
                            collapsedLines = 2,
                            expandLabel = "展开",
                            collapseLabel = "收起",
                            style = MochiTheme.textStyles.body,
                            color = MochiTheme.colorScheme.onSurface,
                        )
                    }
                }
            }

            item(key = "sc-logview") {
                MochiListSection(header = "日志 / LogView") {
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiLogView(
                            lines = persistentListOf(
                                "[12:00:01] mochi-compose 0.7.1 ready",
                                "[12:00:02] MochiTheme + liquid glass materials",
                                "[12:00:03] Showcase screen loaded",
                            ),
                            modifier = Modifier.fillMaxWidth().height(130.dp),
                        )
                    }
                }
            }

            item(key = "sc-markdown") {
                MochiListSection(header = "Markdown / mochi-markdown") {
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiMarkdown(
                            text = "### Mochi Markdown\n\n- 支持 **粗体**、`行内代码` 与列表\n- 由 `mochi-markdown` 模块解析渲染\n\n```kotlin\nMochiTheme { Text(\"ZakChat\") }\n```",
                        )
                    }
                }
            }

            item(key = "sc-privacy") {
                MochiListSection(header = "隐私遮罩 / Privacy", footer = "点击切换遮罩状态；根级 MochiPrivacyScreen 保护后台切换。") {
                    MochiListRow(
                        title = "敏感信息",
                        subtitle = if (privacyHidden) "已隐藏 / 点击切换" else "已显示 / 点击切换",
                        leading = { MochiLucideIcon("eye-off") },
                        trailing = {
                            Text(
                                text = "ID 8848 2026",
                                style = MochiTheme.textStyles.body,
                                modifier = Modifier.mochiPrivacy(
                                    hidden = privacyHidden,
                                    style = MochiPrivacyStyle.Particles,
                                    shape = MochiRoundedRectangle(6.dp),
                                    onClick = { privacyHidden = !privacyHidden },
                                ),
                            )
                        },
                        onClick = { privacyHidden = !privacyHidden },
                    )
                }
            }

            item(key = "sc-chart") {
                MochiListSection(header = "图表 / Chart") {
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiBarChart(
                            points = persistentListOf(
                                MochiChartPoint("一", 4f),
                                MochiChartPoint("二", 7f),
                                MochiChartPoint("三", 5f),
                                MochiChartPoint("四", 9f),
                            ),
                            modifier = Modifier.fillMaxWidth().height(150.dp),
                        )
                    }
                }
            }

            item(key = "sc-empty-loading") {
                MochiListSection(header = "空态与加载 / Empty / Progress") {
                    MochiEmptyState(
                        title = "空状态示例",
                        message = "MochiEmptyState 用于没有数据时的干净提示。",
                        icon = { MochiLucideIcon("inbox", size = 40.dp) },
                        action = {
                            MochiButton(onClick = { toast.show("空态操作") }, style = MochiButtonStyle.Tonal) {
                                Text("操作按钮")
                            }
                        },
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(14.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        MochiActivityIndicator()
                        MochiProgressBar(progress = 0.6f, modifier = Modifier.width(96.dp))
                        MochiLoadingButton(onClick = {}, text = "加载中", loading = true)
                    }
                }
            }

            item(key = "sc-space") {
                Spacer(Modifier.height(24.dp))
            }
        }

        MochiLightbox(
            state = lightbox,
            caption = { key ->
                Text(
                    text = key.toString(),
                    color = Color.White,
                    style = MochiTheme.textStyles.footnote,
                )
            },
        ) { key ->
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(MochiTheme.colorScheme.primaryContainer),
                contentAlignment = Alignment.Center,
            ) {
                MochiLucideIcon(
                    "image",
                    size = 96.dp,
                    tint = MochiTheme.colorScheme.onPrimaryContainer,
                )
            }
        }
    }

    MochiDialog(
        visible = dialogVisible,
        onDismissRequest = { dialogVisible = false },
        title = "示例对话框",
        message = "MochiDialog 用于确认或提示；支持图标描边动效与按钮角色。",
        icon = { MochiLucideIcon("circle-check", tint = MochiTheme.colorScheme.primary, size = 44.dp) },
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("确定", MochiDialogActionRole.Primary) { toast.show("已确定") },
        ),
    )

    MochiSheet(state = sheet) {
        MochiSheetHeader(
            title = "底部面板",
            navigationIcon = {
                ui.feice.mochi.basic.MochiBarIconButton(onClick = { sheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
            actions = {
                ui.feice.mochi.basic.MochiBarButton(text = "完成", onClick = {
                    sheet.hide()
                    toast.show("面板已关闭")
                })
            },
        )
        MochiSheetContent {
            MochiListSection(header = "MochiSheet") {
                MochiListRow(title = "半屏 / 全屏", subtitle = "拖动面板或点击外部关闭")
                MochiListRow(title = "开关示例", trailing = { MochiSwitch(checked = switchOn, onCheckedChange = { switchOn = it }) })
                MochiListRow(title = "面板内容滚动", subtitle = "使用 MochiSheetContent 或 MochiLazySheetScaffold")
            }
        }
    }

    MochiShareSheet(
        state = shareSheet,
        preview = MochiSharePreview(
            title = "ZakChat 组件展示",
            subtitle = "mochi-compose 0.7.1 / 设计系统",
            optionsLabel = "复制摘要",
            onOptionsClick = { toast.show("已复制摘要") },
        ),
        contacts = persistentListOf(
            MochiShareContact(
                id = "demo-contact",
                name = "示例联系人",
                channelLabel = "最近聊天",
                avatar = { MochiAvatar(initials = "示") },
                onClick = { toast.show("已分享给示例联系人") },
            ),
        ),
        targets = persistentListOf(
            MochiShareTarget(
                id = "copy",
                label = "复制",
                icon = { MochiLucideIcon("copy") },
                onClick = { toast.show("已复制") },
            ),
        ),
        actions = persistentListOf(
            MochiShareAction(
                id = "bookmark",
                label = "收藏",
                pinned = true,
                icon = { tint -> MochiLucideIcon("star", tint = tint) },
                onClick = { toast.show("已收藏") },
            ),
        ),
    )
}
