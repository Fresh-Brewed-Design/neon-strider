package com.freshbreweddesign.neonstrider

import android.bluetooth.BluetoothManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.view.KeyEvent
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.core.content.ContextCompat
import androidx.credentials.CredentialManager
import androidx.credentials.CustomCredential
import androidx.credentials.GetCredentialRequest
import androidx.credentials.exceptions.GetCredentialCancellationException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.exceptions.NoCredentialException
import androidx.health.connect.client.PermissionController
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.freshbreweddesign.neonstrider.bio.HealthPermissions
import com.freshbreweddesign.neonstrider.deck.CalPress
import com.freshbreweddesign.neonstrider.deck.DeckViewModel
import com.freshbreweddesign.neonstrider.deck.LinkPermissions
import com.freshbreweddesign.neonstrider.deck.PermissionState
import com.freshbreweddesign.neonstrider.deck.createDeckGateway
import com.freshbreweddesign.neonstrider.haven.HavenViewModel
import com.freshbreweddesign.neonstrider.haven.createBioFeedScheduler
import com.freshbreweddesign.neonstrider.haven.createHavenGateway
import com.freshbreweddesign.neonstrider.haven.createHealthPort
import com.freshbreweddesign.neonstrider.strava.StravaRedirects
import com.freshbreweddesign.neonstrider.strava.StravaViewModel
import com.freshbreweddesign.neonstrider.strava.createStravaGateway
import com.freshbreweddesign.neonstrider.ui.NeonStriderApp
import com.freshbreweddesign.neonstrider.ui.Tab
import com.freshbreweddesign.neonstrider.ui.WidgetJump
import com.freshbreweddesign.neonstrider.widget.Widgets
import com.freshbreweddesign.neonstrider.ui.screens.HavenAction
import com.freshbreweddesign.neonstrider.ui.screens.DiagnosticsAction
import com.freshbreweddesign.neonstrider.ui.screens.LinkAction
import com.freshbreweddesign.neonstrider.ui.screens.LinkPermissionsUi
import com.freshbreweddesign.neonstrider.ui.screens.StravaAction
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.ThemeSystemBars
import com.freshbreweddesign.neonstrider.ui.theme.ThemeViewModel
import com.freshbreweddesign.neonstrider.ui.theme.applyNightMode
import com.freshbreweddesign.neonstrider.ui.theme.createThemeStore
import com.google.android.libraries.identity.googleid.GetSignInWithGoogleOption
import com.google.android.libraries.identity.googleid.GoogleIdTokenCredential
import com.google.android.libraries.identity.googleid.GoogleIdTokenParsingException
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import com.freshbreweddesign.neonstrider.ui.screens.ProgramEditing
import com.freshbreweddesign.neonstrider.update.UpdateAction
import com.freshbreweddesign.neonstrider.update.UpdateViewModel
import com.freshbreweddesign.neonstrider.update.createUpdateGateway
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val deck: DeckViewModel by viewModels {
        viewModelFactory { initializer { DeckViewModel(createDeckGateway(applicationContext)) } }
    }

    private val haven: HavenViewModel by viewModels {
        viewModelFactory {
            initializer {
                HavenViewModel(
                    createHavenGateway(applicationContext),
                    createHealthPort(applicationContext),
                    background = createBioFeedScheduler(applicationContext),
                )
            }
        }
    }

    private val strava: StravaViewModel by viewModels {
        viewModelFactory { initializer { StravaViewModel(createStravaGateway(applicationContext)) } }
    }

    private val updates: UpdateViewModel by viewModels {
        viewModelFactory { initializer { UpdateViewModel(createUpdateGateway(), BuildConfig.VERSION_NAME) } }
    }

    private val theme: ThemeViewModel by viewModels {
        viewModelFactory { initializer { ThemeViewModel(createThemeStore(applicationContext)) } }
    }

    private val permissions = MutableStateFlow(LinkPermissionsUi.NONE_NEEDED)

    /** Where a home screen widget's tap asked to go (#564). */
    private val jump = MutableStateFlow<WidgetJump?>(null)

    /** The Programs screen's editor, onto the deck. */
    private val programEditing by lazy {
        ProgramEditing(
            load = deck::program,
            limits = deck::editorLimits,
            save = deck::saveProgram,
            delete = deck::deleteProgram,
            fitToDeck = deck::fitToDeck,
        )
    }

    /** Health Connect's own permission screen for BIO_FEED's write permissions. */
    private val askHealth = registerForActivityResult(PermissionController.createRequestPermissionResultContract()) {
        haven.permissionsAnswered(it)
    }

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
        // The Android 12 splash screen (back to older versions), then the app's own theme.
        installSplashScreen()
        super.onCreate(savedInstanceState)
        askedRadio = savedInstanceState?.getBoolean(ASKED_RADIO) ?: false
        askedNotifications = savedInstanceState?.getBoolean(ASKED_NOTIFICATIONS) ?: false
        // A walk on Strava: History shows it, and DATA_HAVEN sends its Strava id to the PC.
        strava.onUploaded = { haven.walkSaved() }
        if (savedInstanceState == null) takeWidgetJump(intent)
        // Strava's redirect, while the app is open.
        lifecycleScope.launch {
            StravaRedirects.next.collect { if (it != null) StravaRedirects.take()?.let(strava::redirect) }
        }
        setContent {
            val choice by theme.choice.collectAsStateWithLifecycle()
            val themeRefusal by theme.refusal.collectAsStateWithLifecycle()
            ThemeSystemBars(this, choice)
            LaunchedEffect(choice) { applyNightMode(applicationContext, choice) }
            val snapshot by deck.snapshot.collectAsStateWithLifecycle()
            val refusal by deck.refusal.collectAsStateWithLifecycle()
            val linkRefusal by deck.linkRefusal.collectAsStateWithLifecycle()
            val heartRefusal by deck.heartRefusal.collectAsStateWithLifecycle()
            val programs by deck.programs.collectAsStateWithLifecycle()
            val zoneTiltRefusal by deck.zoneTiltRefusal.collectAsStateWithLifecycle()
            val calibrationRefusal by deck.calibrationRefusal.collectAsStateWithLifecycle()
            val diagnosticsRefusal by deck.diagnosticsRefusal.collectAsStateWithLifecycle()
            val asks by permissions.collectAsStateWithLifecycle()
            val updateUi by updates.ui.collectAsStateWithLifecycle()
            val havenUi by haven.ui.collectAsStateWithLifecycle()
            val stravaUi by strava.ui.collectAsStateWithLifecycle()
            val widgetJump by jump.collectAsStateWithLifecycle()
            // LIGHTS_ON: neon-core says when the screen stays on (the setting on and the belt running).
            val screenOn = snapshot.belt.keepScreenOn
            LaunchedEffect(screenOn) {
                if (screenOn) {
                    window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                } else {
                    window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                }
            }
            // A walk saved on the phone: History shows it, and DATA_HAVEN sends it while signed in.
            val saved = snapshot.walk.savedWalks
            LaunchedEffect(saved) {
                if (saved > 0) {
                    haven.walkSaved()
                    strava.walkSaved()
                }
            }
            // The home screen widgets (#564) redraw when what they show changed: today's and
            // the week's km, the program list or the theme.
            LaunchedEffect(havenUi.totals, programs, choice) { Widgets.refreshSoon(applicationContext) }
            // A sync pass may have brought programs from the PC: the deck reads them again.
            LaunchedEffect(havenUi.busy) {
                if (!havenUi.busy) deck.refreshPrograms()
            }
            NeonStriderTheme(choice = choice) {
                NeonStriderApp(
                    snapshot = snapshot,
                    programs = programs,
                    engine = deck.engine,
                    refusal = refusal,
                    onPress = deck::press,
                    permissions = asks,
                    linkRefusal = linkRefusal,
                    heartRefusal = heartRefusal,
                    onLink = ::onLink,
                    haven = havenUi,
                    googleReady = haven.googleClientId != null,
                    onHaven = ::onHaven,
                    strava = stravaUi,
                    onStrava = ::onStrava,
                    theme = choice,
                    themeRefusal = themeRefusal,
                    onTheme = theme::pick,
                    editing = programEditing,
                    zoneTiltRefusal = zoneTiltRefusal,
                    update = updateUi,
                    onUpdate = ::onUpdate,
                    calibrationRefusal = calibrationRefusal,
                    onCalibrate = deck::calibrate,
                    diagnosticsRefusal = diagnosticsRefusal,
                    onDiagnostics = ::onDiagnostics,
                    jump = widgetJump,
                )
            }
        }
    }

    /**
     * Volume down is GROUND_TRUTH's TAP while a run listens, so a pass can be
     * tapped without looking at the screen. Taken on the press, as the TAP
     * target; held down it taps once. Otherwise the volume works as ever.
     */
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode == KeyEvent.KEYCODE_VOLUME_DOWN && deck.snapshot.value.calibration.listening) {
            if (event.repeatCount == 0) deck.calibrate(CalPress.Tap)
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode == KeyEvent.KEYCODE_VOLUME_DOWN && deck.snapshot.value.calibration.listening) return true
        return super.onKeyUp(keyCode, event)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(ASKED_RADIO, askedRadio)
        outState.putBoolean(ASKED_NOTIFICATIONS, askedNotifications)
    }

    override fun onStart() {
        super.onStart()
        deck.setForeground(true)
        haven.setForeground(true)
        strava.setForeground(true)
    }

    override fun onResume() {
        super.onResume()
        // Permissions or Bluetooth may have changed in Android settings meanwhile.
        checkRadio()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        takeWidgetJump(intent)
    }

    /** A widget's tap: the tab it names, and on Programs the picked program. */
    private fun takeWidgetJump(intent: Intent?) {
        if (intent?.action != Widgets.ACTION_OPEN) return
        val tab = when (intent.getStringExtra(Widgets.EXTRA_TAB)) {
            Widgets.TAB_PROGRAMS -> Tab.PROGRAMS
            Widgets.TAB_HISTORY -> Tab.HISTORY
            else -> Tab.LIVE
        }
        val program = intent.getIntExtra(Widgets.EXTRA_PROGRAM, -1).takeIf { it >= 0 }
        jump.value = WidgetJump(tab, program, System.nanoTime())
    }

    override fun onStop() {
        deck.setForeground(false)
        haven.setForeground(false)
        strava.setForeground(false)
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
            is LinkAction.KeepAwake -> deck.setKeepAwake(action.on)
            is LinkAction.HeartLabs -> deck.setHeartLab(action.on)
            LinkAction.HeartScan -> deck.heartScan()
            is LinkAction.HeartPick -> deck.heartPick(action.id)
            LinkAction.HeartForget -> deck.heartForget()
            is LinkAction.HeartSetMax -> deck.heartSetMax(action.bpm)
            is LinkAction.ZoneTilt -> deck.setZoneTilt(action.on)
        }
    }

    private fun onDiagnostics(action: DiagnosticsAction) {
        when (action) {
            is DiagnosticsAction.Record -> deck.trafficRecord(action.on)
            DiagnosticsAction.Forget -> deck.deckProfileForget()
        }
    }

    private fun onHaven(action: HavenAction) {
        when (action) {
            is HavenAction.Labs -> haven.setLabs(action.on)
            HavenAction.SignInGoogle -> signInWithGoogle()
            is HavenAction.SignInPassword -> haven.signInPassword(action.email, action.password)
            HavenAction.ScanQr -> scanQr()
            HavenAction.UseBuiltIn -> haven.useBuiltIn()
            HavenAction.SignOut -> haven.signOut()
            HavenAction.Sync -> haven.syncNow()
            is HavenAction.BioFeed -> haven.setBioFeed(action.on)
            HavenAction.AllowHealth -> if (haven.fake) haven.grantFake() else askHealth.launch(HealthPermissions.toAsk(this))
            HavenAction.InstallHealth -> installHealthConnect()
            is HavenAction.SendHistory -> haven.sendHistory(action.fromMs, action.toMs)
            HavenAction.MarkServiced -> haven.markServiced()
        }
    }

    private fun onStrava(action: StravaAction) {
        when (action) {
            is StravaAction.Labs -> strava.setLabs(action.on)
            is StravaAction.AutoSync -> strava.setAutoSync(action.on)
            is StravaAction.SaveApp -> strava.saveApp(action.clientId, action.clientSecret)
            StravaAction.Connect -> strava.connect(::openStrava)
            StravaAction.Cancel -> strava.cancelConnect()
            StravaAction.Disconnect -> strava.disconnect()
            StravaAction.UploadNow -> strava.uploadNow()
        }
    }

    /** UPDATES: CHECK asks again; DOWNLOAD and NOTES open the browser. */
    private fun onUpdate(action: UpdateAction) {
        when (action) {
            UpdateAction.Check -> updates.check()
            is UpdateAction.Open -> try {
                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(action.url)))
            } catch (e: ActivityNotFoundException) {
                // No browser: CHECK's line stays; nothing else to show.
            }
        }
    }

    /**
     * Strava's sign-in page: the Strava app takes it when installed, else
     * the browser. Strava sends the phone back to `StravaCallbackActivity`.
     */
    private fun openStrava(url: String) {
        try {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        } catch (e: ActivityNotFoundException) {
            strava.openFailed()
        }
    }

    /**
     * Google sign-in through Credential Manager: the account picker gives a
     * Google ID token for the built-in project's Web OAuth client, and
     * neon-core trades it for a Firebase sign-in. The mock signs in at once.
     */
    private fun signInWithGoogle() {
        val clientId = haven.googleClientId ?: return
        if (haven.fake) {
            haven.signInGoogle("mock")
            return
        }
        lifecycleScope.launch {
            try {
                val option = GetSignInWithGoogleOption.Builder(clientId).build()
                val request = GetCredentialRequest.Builder().addCredentialOption(option).build()
                val credential = CredentialManager.create(this@MainActivity).getCredential(this@MainActivity, request).credential
                if (credential is CustomCredential && credential.type == GoogleIdTokenCredential.TYPE_GOOGLE_ID_TOKEN_CREDENTIAL) {
                    haven.signInGoogle(GoogleIdTokenCredential.createFrom(credential.data).idToken)
                } else {
                    haven.note("Google sent no sign-in for the app.")
                }
            } catch (e: GetCredentialCancellationException) {
                haven.note("Google sign-in was cancelled.")
            } catch (e: NoCredentialException) {
                haven.note("The phone has no Google account to sign in with.")
            } catch (e: GetCredentialException) {
                haven.note("Google sign-in did not open on the phone.")
            } catch (e: GoogleIdTokenParsingException) {
                haven.note("Google sent no sign-in for the app.")
            }
        }
    }

    /**
     * Read the PC's SHOW QR with Google's code scanner: Play services shows the
     * camera, so the app holds no camera permission. The mock takes a fake code.
     */
    private fun scanQr() {
        if (haven.fake) {
            haven.scanned("mock")
            return
        }
        val options = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
        GmsBarcodeScanning.getClient(this, options).startScan()
            .addOnSuccessListener { code -> haven.scanned(code.rawValue.orEmpty()) }
            .addOnFailureListener { haven.note("The code scanner did not open.") }
    }

    /** Health Connect from the Play Store (Android 13 and older), or its settings page. */
    private fun installHealthConnect() {
        val market = Intent(
            Intent.ACTION_VIEW,
            Uri.parse("market://details?id=${HealthPermissions.PROVIDER}&url=healthconnect%3A%2F%2Fonboarding"),
        ).setPackage("com.android.vending")
        try {
            startActivity(market)
        } catch (e: ActivityNotFoundException) {
            try {
                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://play.google.com/store/apps/details?id=${HealthPermissions.PROVIDER}")))
            } catch (e: ActivityNotFoundException) {
                haven.note("The phone has no app store to install Health Connect.")
            }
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
