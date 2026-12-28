package com.zakchat.android.data.repository

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking

private val Context.homeDeckDataStore: DataStore<Preferences> by preferencesDataStore(name = "zakchat_home_deck")

val DefaultHomeCardOrder = listOf("Schedule", "Reply", "Summary", "Advice", "Control")

data class HomeDeckState(
    val order: List<String> = DefaultHomeCardOrder,
    val top: String = DefaultHomeCardOrder.first(),
)

/** 主页卡片顺序与上次停留的顶卡（DataStore Preferences 持久化）。 */
class HomeDeckRepository(context: Context, private val scope: CoroutineScope) {
    private val store = context.applicationContext.homeDeckDataStore
    private val _state = MutableStateFlow(loadBlocking())
    val state: StateFlow<HomeDeckState> = _state.asStateFlow()

    private fun normalize(order: List<String>, top: String): HomeDeckState {
        val cleaned = order.filter { it in DefaultHomeCardOrder }.distinct()
        val full = cleaned + DefaultHomeCardOrder.filter { it !in cleaned }
        val validTop = top.takeIf { it in full } ?: full.first()
        return HomeDeckState(full, validTop)
    }

    private fun read(prefs: Preferences): HomeDeckState {
        val order = prefs[KEY_ORDER]?.split(',').orEmpty()
        val top = prefs[KEY_TOP].orEmpty()
        return normalize(order, top)
    }

    private fun loadBlocking(): HomeDeckState = runBlocking(Dispatchers.IO) {
        runCatching { store.data.first() }.getOrNull()?.let { read(it) } ?: HomeDeckState()
    }

    init {
        scope.launch {
            runCatching { store.data.collect { prefs -> _state.value = read(prefs) } }
        }
    }

    fun setOrder(order: List<String>) {
        val normalized = normalize(order, _state.value.top)
        _state.update { normalized.copy(top = normalized.order.first()) }
        val next = _state.value
        scope.launch {
            runCatching {
                store.edit { prefs ->
                    prefs[KEY_ORDER] = next.order.joinToString(",")
                    prefs[KEY_TOP] = next.top
                }
            }
        }
    }

    fun setTop(key: String) {
        val current = _state.value
        if (key !in current.order || current.top == key) return
        _state.update { it.copy(top = key) }
        scope.launch {
            runCatching { store.edit { prefs -> prefs[KEY_TOP] = key } }
        }
    }

    private companion object {
        val KEY_ORDER = stringPreferencesKey("card_order")
        val KEY_TOP = stringPreferencesKey("card_top")
    }
}
