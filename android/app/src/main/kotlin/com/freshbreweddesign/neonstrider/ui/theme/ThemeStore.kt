package com.freshbreweddesign.neonstrider.ui.theme

import androidx.lifecycle.ViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Where THEME is kept: neon-core's database in the real flavor, memory in the mock. */
interface ThemeStore {
    fun load(): ThemeChoice

    /** Keep [choice]; null when kept, else the refusal in words. */
    fun save(choice: ThemeChoice): String?
}

/** THEME across rotations: the stored choice, and a refused save under the THEME row. */
class ThemeViewModel(private val store: ThemeStore) : ViewModel() {
    private val choiceState = MutableStateFlow(store.load())
    val choice: StateFlow<ThemeChoice> = choiceState.asStateFlow()

    private val refusalState = MutableStateFlow<String?>(null)
    val refusal: StateFlow<String?> = refusalState.asStateFlow()

    fun pick(choice: ThemeChoice) {
        val refusal = store.save(choice)
        refusalState.value = refusal
        if (refusal == null) choiceState.value = choice
    }
}
