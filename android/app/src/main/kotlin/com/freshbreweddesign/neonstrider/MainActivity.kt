package com.freshbreweddesign.neonstrider

import android.bluetooth.BluetoothManager
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.getValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.freshbreweddesign.neonstrider.deck.DeckViewModel
import com.freshbreweddesign.neonstrider.deck.LinkPermissions
import com.freshbreweddesign.neonstrider.deck.PermissionState
import com.freshbreweddesign.neonstrider.deck.createDeckGateway
import com.freshbreweddesign.neonstrider.ui.NeonStriderApp
import com.freshbreweddesign.neonstrider.ui.screens.LinkAction
import com.freshbreweddesign.neonstrider.ui.screens.LinkPermissionsUi
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import kotlinx.coroutines.flow.MutableStateFlow

class MainActivity : ComponentActivity() {
    private val deck: DeckViewModel by viewModels {
        viewModelFactory { initializer { DeckViewModel(createDeckGateway(applicationContext)) } }
    }

    private val permissions = MutableStateFlow(LinkPermissionsUi.NONE_NEEDED)

    /** Asked in this run: a refusal with no rationale after that means Android won't ask again. */
    private var askedRadio = false
    private var askedNotifications = false

    private val askRadio = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        askedRadio = true
        checkRadio()
    }
    private val askNotifications = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        askedNotifications = true
        checkRadio()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        askedRadio = savedInstanceState?.getBoolean(ASKED_RADIO) ?: false
        askedNotifications = savedInstanceState?.getBoolean(ASKED_NOTIFICATIONS) ?: false
        // The NEON theme is always dark, so the system bars get light icons
        // whatever the phone's own light or dark setting.
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        setContent {
            val snapshot by deck.snapshot.collectAsStateWithLifecycle()
            val refusal by deck.refusal.collectAsStateWithLifecycle()
            val linkRefusal by deck.linkRefusal.collectAsStateWithLifecycle()
            val asks by permissions.collectAsStateWithLifecycle()
            NeonStriderTheme {
                NeonStriderApp(
                    snapshot = snapshot,
                    programs = deck.programs,
                    engine = deck.engine,
                    refusal = refusal,
                    onPress = deck::press,
                    permissions = asks,
                    linkRefusal = linkRefusal,
                    onLink = ::onLink,
                )
            }
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(ASKED_RADIO, askedRadio)
        outState.putBoolean(ASKED_NOTIFICATIONS, askedNotifications)
    }

    override fun onStart() {
        super.onStart()
        deck.setForeground(true)
    }

    override fun onResume() {
        super.onResume()
        // Permissions or Bluetooth may have changed in Android settings meanwhile.
        checkRadio()
    }

    override fun onStop() {
        deck.setForeground(false)
        super.onStop()
    }

    private fun onLink(action: LinkAction) {
        when (action) {
            is LinkAction.Labs -> deck.setPhoneLinkLab(action.on)
            LinkAction.AskRadio -> askRadio.launch(LinkPermissions.radio().toTypedArray())
            LinkAction.AskNotifications -> askNotifications.launch(LinkPermissions.notifications().toTypedArray())
            LinkAction.OpenSettings -> startActivity(
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)),
            )
            LinkAction.Scan -> deck.scan()
            is LinkAction.Connect -> deck.connect(action.id)
            LinkAction.Forget -> deck.forget()
        }
    }

    /** Where the permissions and Bluetooth stand, for the connect screen and neon-core. */
    private fun checkRadio() {
        if (!deck.needsRadioPermissions) {
            permissions.value = LinkPermissionsUi.NONE_NEEDED
            return
        }
        val radio = stateOf(LinkPermissions.radio(), askedRadio)
        val notifications = stateOf(LinkPermissions.notifications(), askedNotifications)
        permissions.value = LinkPermissionsUi(needed = true, radio = radio, notifications = notifications)
        val adapter = getSystemService(BluetoothManager::class.java)?.adapter
        deck.setRadio(LinkPermissions.radio(radio, adapter != null, adapter?.isEnabled == true))
    }

    private fun stateOf(names: List<String>, asked: Boolean): PermissionState = LinkPermissions.state(
        granted = names.all { ContextCompat.checkSelfPermission(this, it) == PackageManager.PERMISSION_GRANTED },
        rationale = names.any { shouldShowRequestPermissionRationale(it) },
        askedThisRun = asked,
    )

    private companion object {
        const val ASKED_RADIO = "asked_radio"
        const val ASKED_NOTIFICATIONS = "asked_notifications"
    }
}
