# Changelog

## 2.54.0 (2026-12-28)

### Changed

- NEXT on a program's last step now says what it does: `end walk`, or the speed your belt goes back to, instead of `skip step`. Post-meal has one step, so its NEXT always ends the walk.

## 2.53.0 (2026-12-28)

### Changed

- Phone: History says under the totals whether today's walks are in Health Connect, how many still wait, or why BIO_FEED can't send them.

## 2.52.0 (2026-12-28)

### Changed

- Phone: a one-step program such as Post-meal shows its time left once on Live and the LIVE widget, instead of the same time twice plus `step 1 of 1` and a bar that never filled.
- Phone: NEXT on a program's last step reads `finish program`, not `skip step`.
- Phone: RUN on Programs now opens Live, so the program's clock, HOLD and DUMP are in front of you without a second tap. A RUN your treadmill refuses stays on Programs with its reason.

## 2.51.0 (2026-12-23)

### New

- **Zone 2.** A new program for a 40-minute walk that keeps your heart rate at 70 to 75 % of your maximum. It
  raises and lowers the incline and speed by itself, and the 40 minutes start once your heart rate gets there.
  Set your maximum heart rate in System, LINKS, Heart rate first. With no heart rate sensor it runs as a plain
  timed walk.
- **Heart zones can use the full range.** In the program editor, a step's heart zone now has a choice of Near
  step (within 1 km/h and 2 %, as before) or Full range: every incline and speed your treadmill has, up to
  STRIDE_FIT once you set it. VO2 max and your own programs stay on Near step.

## 2.50.0 (2026-12-21)

### Changed

- History: with nothing to send to Strava, Today's heading shows only the reason, without a greyed-out UPLINK TODAY button, so your walks sit higher on the page.

## 2.49.0 (2026-12-17)

### Changed

- History opens on your walks. The cards that read across weeks (DESK_SYNC, WALL_CLOCK, WEEK_SHAPE and the past year calendar) moved to a Patterns tab, so the walk you just finished is on the first screen. Clicking a day in the calendar takes you back to Walks with that day's walks listed.
- Phone History: the belt reminder (BELT_SERVICE) moves under your walks while the belt isn't due, so the newest walk sits right under the totals. It comes back over the walks when service is due.

### Fixed

- On the HUD, a repeating one-step program's cycle count ("cycle 3") lines up under the program's name instead of sitting one digit in.
- Neural flow no longer slows the belt after you've stopped typing; it only eases off in a second you're still typing.
- Neural flow brings the belt back sooner once you stop: the first step up comes 9 s after your last key (was 12 s) and the next ones 3 s apart (was 6 s), so full speed is back in about 12 s at the usual floor (was 18 to 24 s). A thinking pause of up to 8 s still never speeds the belt up.

## 2.48.0 (2026-12-15)

### New

- Holding + or − for speed or tilt on the HUD or the Live page keeps stepping until you let go, while the belt is running. On a still belt a hold is a single press.

### Changed

- The app's framework (Tauri) is updated to 2.13, along with a few supporting libraries that received fixes.

## 2.47.0 (2026-12-10)

### New

- The HUD's MARK line and MARK_STOP on the Live page show roughly how many minutes are left to your mark, at your belt's speed, or at today's average pace while the belt is still.
- DAILY_QUOTA's tooltip says about how many minutes of walking are left to today's target.

### Changed

- Tray menu: your saved programs sit right under the status lines, one click each, instead of in the RUN PROGRAM submenu. ENGAGE, DUMP, VEL, TILT, QUIET NOW and HOLD, NEXT, PASS and END moved into a DECK CONTROLS submenu.

## 2.46.0 (2026-12-10)

### New

- WHEEL_JOG in System, Desk turns off the mouse wheel over the speed and incline readings on the HUD and Live, so a stray scroll never changes your belt.

## 2.45.0 (2026-12-08)

### New

- SECTOR_TIMES in History: under an opened walk's chart, each whole kilometre lists the moving time it took and its average speed, then the last part-kilometre. Walks under a kilometre show no list.

## 2.44.0 (2026-12-07)

### New

- The tray menu can install an update: when a new version is on offer it reads "Install update vX.Y.Z", which downloads, installs and reopens the app as System -> Updates does. With none on offer it reads "Check for updates", and while a check, download or install runs it says so.

## 2.43.2 (2026-12-07)

### Fixed

- Updated serde_json to 1.0.157, which fixes two security advisories (RUSTSEC-2026-0649, RUSTSEC-2026-0650) in parsing JSON.

## 2.43.1 (2026-12-07)

### Changed

- NEURAL_FLUIDITY recovers faster: once you stop typing, the belt steps back up every 6 s instead of every 15 s, so full speed returns about 25 s after your last key press instead of about a minute. Slowing down is unchanged.

## 2.43.0 (2026-12-07)

### New

- ZONE_LEDGER in History: under an opened walk's chart, a bar shows how long your heart rate spent in each zone of your max heart rate, in 10 % bands from 50 %. Walks with under a minute of heart rate readings show no bar.

## 2.42.0 (2026-12-07)

### New

- History: an opened walk shows GEAR_SPREAD under its chart, one bar splitting the walk's moving time across the belt speeds it ran.

## 2.41.3 (2026-12-07)

### Fixed

- Speed changes from the treadmill's remote or buttons now always show their HUD toast. Presses in the first half minute after a start (while Easy start runs), or while Neural flow, speed drift or Easy stop was changing the speed, used to go without one.

## 2.41.2 (2026-12-06)

### Changed

- The desktop app's icon, tray icon and installer now use the phone's logo: the two neon slashes of NEON STRIDER //, cyan and magenta, on black.

## 2.41.1 (2026-12-06)

### Changed

- Heart rate zones act sooner: instead of waiting 2 minutes for your pulse to settle (and a minute between incline levels), a zone step reads which way your pulse is heading. A pulse that is out of the zone and not coming back by itself is trimmed after 45 s, and incline levels can follow every 30 s; a pulse already on its way into the zone is left alone, so the belt doesn't overshoot. With a patchy sensor it falls back to the old waits.

## 2.41.0 (2026-12-06)

### New

- Phone: widen the DAILY_TOTAL widget and it becomes TODAY, with the program you ran last beside your km, one tap from Programs.

## 2.40.0 (2026-12-06)

### New

- Phone: the LAST 7 DAYS widget draws your DAILY_QUOTA target across the bars, and a screen reader reads each day's km.

## 2.39.0 (2026-12-06)

### New

- Phone: the ROUTINE_LIBRARY widget shows each program's length and how often it ran (PROGRAM_TALLY), counted as on the PC.
- Phone: DAILY_TOTAL shrinks to a single cell showing just the km, and on Android 15 and later the widget picker previews show your own numbers.

## 2.38.0 (2026-12-06)

### New

- Phone: the LIVE widget shows a running program's step bar and how far it has to go, and with no walk, today's km and a button for the program you ran last.

## 2.37.0 (2026-12-06)

### New

- Phone: with BIO_FEED on, the DAILY_TOTAL widget says whether Health Connect has today's walks (SENT, or how many wait).

### Changed

- System is regrouped: Speed drift moves to AUTOMATION beside Neural flow, and Sessions (how close walks join) moves to CORE.
- Fewer repeated lines: the HUD page's quick programs note is one paragraph, the CLICKS note is gone, and its minify note links straight to Shortcuts. STEP_MAP no longer repeats the cycle the program card shows.
- On the phone, System is grouped under DECK, LINKS and CORE like the PC's tabs, Diagnostics sits after Updates, and ABOUT no longer repeats the version. The heart zone notes in the program editor say incline trims too and that MAX_HR is set under System.

## 2.36.1 (2026-12-06)

### Fixed

- Phone: the DAILY_TOTAL and LAST 7 DAYS widgets start the new day at 0 just after midnight, and redraw after a background Health Connect send.

## 2.36.0 (2026-12-06)

### Changed

- DATA_HAVEN, DECK_SWEEP and ZONE_TILT are out of Labs: DATA_HAVEN's section is always on System's LINKS tab, DECK_SWEEP's buttons are always in Diagnostics, and every heart zone step offers SPEED, INCLINE or BOTH. If you had DATA_HAVEN switched off, its kept sign-in is dropped, so nothing uploads until you sign in.
- New heart zone steps start on BOTH, and the built-in VO2 max (if you haven't edited it) now trims incline and speed on its four climbs, so the climb eases first instead of the belt slowing.
- POCKET_DECK has no Labs switches: HARDWARE_LINK, HEART_LINK, DATA_HAVEN, STRAVA and ZONE_TILT are always on the phone. A switch you had off also forgets what it would have linked or signed in to by itself (the remembered treadmill, the picked sensor, the cloud sign-in or the Strava login).
- GHOST_POD, its power switch and typing by speed stay in Labs.

## 2.35.0 (2026-12-06)

### New

A Quick Settings tile, app shortcuts and, on Android 16, a Live Update on the phone: the tile shows the link and your km and pauses the belt with one tap, the launcher icon opens Live, your last program or History, and the walk's notification shows your program's steps or today's km against your daily target as a status bar chip and bar. On the lock screen, pausing and stopping work as before, and GO and NEXT ask you to unlock first.

### Changed

- A COOL_DOWN that walks on until your pulse is down now eases the belt when your pulse stops falling: every 2 minutes it drops 0.5 km/h and one incline level, down to the deck's slowest speed and lowest incline. It ends at most 10 minutes past its minutes, even if your pulse never reaches the target.
- A program started from a still belt now stops the belt when it finishes, so the walk ends and saves, instead of leaving the belt paused.
- BIO_FEED sends more of each walk to Health Connect: the belt's speed through the walk, the metres climbed on each climbing stretch, the belt's still stretches as pauses, and notes naming the programs you ran. Apps such as Cadence can now tell a hard incline walk like VO2 max from a stroll. Press ALLOW MORE under BIO_FEED to let Health Connect take speed and climb, then SEND HISTORY to resend earlier walks.
- When your watch also recorded the walk, its workout stays the only one, and the belt's speed and climb now go in beside it.

### Fixed

- The running program's NOW line on the HUD and the Live card stays put: the step's name ends in an ellipsis instead of wrapping, and the time left keeps one place as it ticks and as steps change. THEN and DONE on the HUD stay on one line too.

## 2.34.0 (2026-12-06)

### New

Home screen widgets on the phone: DAILY_TOTAL with your daily target, the last 7 days, LIVE with STASIS and DUMP during a walk, and a program quick start that opens the program ready to run. They follow THEME, and nothing on them starts the belt by itself.

## 2.33.1 (2026-12-06)

### Fixed

- A program step always takes the belt now, even after you changed speed or tilt on the treadmill's remote. Before, a remote press mid-program could leave the app treating the deck's speed as your own choice, so a later step that the deck didn't act on was never sent again and the belt stayed where it was.
- A remote press during a program step now becomes that step's target, as the app's + and − do, so the HUD and Live page show what the belt actually runs.
- If the treadmill doesn't move for a new target, the app sends it again up to three times. If it still doesn't move, the HUD shows DECK_IGNORED with the speed and tilt it asked for until the treadmill follows, so you know to set it at the treadmill or press DUMP.

## 2.33.0 (2026-12-06)

### Changed

The belt reminder is shared by the PC and the phone: it counts every walk on the belt, whichever device recorded it, and MARK SERVICED on either resets it on both after the next DATA_HAVEN sync. The phone's History shows it as BELT_SERVICE, with MARK SERVICED. Before updating, publish the Firestore rules again (docs/cloud.md), or the PC's settings stop syncing.

### Fixed

- HEART_LINK on the phone bonds with a chest strap that only links to paired devices, such as a Garmin HRM 600: after the strap turns the phone away, it says to hold the strap's button until it flashes purple, bonds on the next link, and then links without pairing mode.

## 2.32.0 (2026-12-06)

### New

- POCKET_DECK: Diagnostics on the phone. See what DECK_PROFILE learned about your treadmill (and FORGET it), and record treadmill traffic to a file you can copy off over USB.

### Changed

- DATA_HAVEN: the cloud rules take the belt reminder's service date, so every device can share it (deploy the rules before the next app update writes it).

### Fixed

- HEART_LINK pairs with a chest strap that only links to paired devices, such as a Garmin HRM 600. If the strap turns the PC away, HEART_LINK says to hold its button until it flashes purple, pairs with it once on the next try, and then links by itself without pairing mode (Windows).

## 2.31.1 (2026-12-06)

### Changed

- A running program now keeps to STRIDE_FIT by itself: each step faster than it runs at STRIDE_FIT with the extra incline that keeps the same effort, on the phone and the PC. The saved program keeps its own speeds, so built-in programs still get their updates, and FIT_TO_DECK is no longer needed for this.

## 2.31.0 (2026-12-06)

### New

- POCKET_DECK: set your maximum heart rate on the phone's HEART_LINK panel (MAX_HR). It reaches the PC through DATA_HAVEN.

## 2.30.0 (2026-12-06)

### New

- POCKET_DECK: calibration saved on the phone now reaches the PC through DATA_HAVEN, and the PC's still reaches the phone, the newer change kept.

## 2.29.0 (2026-12-06)

### New

- POCKET_DECK: GROUND_TRUTH on the phone. Calibrate your belt from System at the treadmill: the guided walk, tap runs with a big TAP target or volume down, GAIT_SYNC and START FRESH, run by the same engine as the PC.

## 2.28.1 (2026-12-06)

### Fixed

- With Strava's daily roll-up on, a day with walks on both the PC and the phone gets one activity, sent by the device that recorded the day's first walk.

## 2.28.0 (2026-12-06)

### New

- POCKET_DECK's System tab has UPDATES: it checks GitHub for a newer release when the app starts or on CHECK, and offers its APK to download.

## 2.27.0 (2026-12-06)

### New

- BIO_FEED sends walks to Health Connect with the phone app closed: every 15 minutes it syncs and sends, so a walk from the PC arrives the same day without opening the app. Allow reading in the background when Health Connect asks.

### Fixed

- POCKET_DECK keeps an open program editor and its unsaved changes when the phone rotates.
- POCKET_DECK's preview build rests between the cycles of a repeating program and waits for GO, as the real app does, instead of ending after one cycle.

## 2.26.2 (2026-12-06)

### Fixed

- WEEK_SHAPE moves to the new day at midnight while History stays open, instead of leaving yesterday out until the next walk or sync.

## 2.26.1 (2026-12-06)

### Fixed

- A walk your watch also recorded no longer shows twice. Strava's duplicate check now also catches a watch started well before or stopped well after the belt, and auto-sync waits at least 15 minutes after a walk so the watch's copy gets there first.
- BIO_FEED on the phone leaves a walk to Health Connect when another app (such as Garmin Connect) already sent it, and takes its own copy back when the watch's arrives later. Tap ALLOW once more: BIO_FEED now also reads workouts to check.
- Renaming a program keeps its walks: PROGRAM_TALLY carries on counting, and History's program filter and the program tags on each walk use the new name. Two programs with the same name now each keep their own tally.
- History's totals and PROGRAM_TALLY no longer join a walk from your phone with a walk on this PC that ran right before or after it, so they match the History list.

## 2.26.0 (2026-12-05)

### Changed

- Walking away now ends your walk instead of pausing it. Locking your PC, or the idle time running out after the 30 s warning, stops your belt at once and ends any program. Your walk is saved without the minutes your belt ran empty.
- The HUD then shows `WALK-AWAY // BELT STOPPED` with the reason and OK. To walk again, start as usual. Your belt never starts by itself.

## 2.25.0 (2026-12-05)

### New

- Each release now carries a signed Android APK (`neon-strider-<version>.apk`) for the phone app. Install it with Obtainium, which also keeps it up to date; docs/android.md has the steps.

## 2.24.1 (2026-12-05)

### New

- On your phone, BIO_FEED now also sends each walk's moderate and vigorous stretches to Health Connect as activity intensity, worked out from belt speed and incline. Apps like Cadence can then tell a hard incline or interval walk from an easy stroll. ALLOW asks for the extra permission where Health Connect supports it (Android 14 and later).

## 2.24.0 (2026-12-05)

### New

- Programs: PROGRAM_TALLY gives each program a line with how often it ran, its km and how long since its last walk, for example "12 WALKS · 31 km · LAST 3 d AGO". A program never run shows no line.
- WEEK_SHAPE on the History page shows your usual km for each weekday, Monday to Friday. Each bar averages a weekday's km over your desk days in the last 8 weeks, and the number of desk days shows under each bar. Days you didn't use your PC are left out.

## 2.23.4 (2026-12-05)

### New

- POCKET_DECK (Labs): pick, edit and run programs on the phone. The editor lists one program step per row and opens each step in a sheet, with heart zones, STRIDE_FIT flags and FIT_TO_DECK.
- POCKET_DECK: a running program keeps going with the phone's screen off, and carries on at the same step if Android closes the app.
- POCKET_DECK: HOLD or GO, NEXT and END sit in the phone's notification while a program runs.
- DATA_HAVEN (Labs): programs sync between the PC and the phone both ways, so a program edited on the PC shows on the phone.

## 2.23.3 (2026-12-04)

### Changed

- POCKET_DECK: the phone's NEON look now matches the desktop deck, with tight hairline panels, the deck's Cascadia Mono, glowing segment digits for speed and incline, and Live's stats in rows under THIS WALK, TODAY AND ALL TIME and NOW.
- POCKET_DECK: Live on the phone shows ALTITUDE_GAIN, GAIT_TEMPO, METABOLIC_BURN, DAILY_TOTAL and LIFETIME_ODOMETER as the desktop does.
- POCKET_DECK: Programs shows each program's minutes, speed and distance line, its note and LAST_RUN, as on the desktop.
- POCKET_DECK: History shows each walk's distance, time, calories, average speed and climb, with DAILY_TOTAL and THIS WEEK at the top.
- POCKET_DECK: Live on a phone has no empty gap above the belt controls, and on a tablet the controls sit right under the program card.

## 2.23.2 (2026-12-04)

### New

- Walks recorded on the phone (Labs) can carry heart rate from your watch, and it shows in the PC's History after a sync.
- Walks recorded on the phone (Labs) can go to Strava from the phone with your own Strava API app.
- A walk recorded on another device now goes to Strava only from that device, so it never shows twice.

## 2.23.1 (2026-12-04)

### Changed

- DATA_HAVEN's walk upload queue now lives in the shared engine, so walks recorded on the phone (Labs) reach the PC's History.

## 2.23.0 (2026-12-04)

### New

- **MARK_STOP** on the Live page stops your walk at a distance you set. Press + to set a mark in 0.5 km steps, and − to lower or clear it. At the mark your walk ends as DUMP ends it, and SESSION SAVED follows.
- The HUD shows your walk's km against the mark, such as MARK 1.2 / 2.0 km. The mark belongs to one walk and clears when that walk ends.

## 2.22.3 (2026-12-04)

### Changed

- The speed and incline limits in System -> Treadmill are now kept for each treadmill, and the ones you set before move to your saved treadmill. A new treadmill starts from the defaults.
- DATA_HAVEN (Labs) syncs a treadmill's limits with the rest of its calibration, and your body mass with your other settings. A change from another device waits while the belt runs or a walk is open.
- With your own Firebase project, paste the rules from cloud/firestore.rules again so the body mass can sync.

## 2.22.2 (2026-12-04)

### Changed

- DATA_HAVEN's cloud code now lives in the shared core, so the Android app signs in and syncs with the same code as the desktop. Nothing changes on the desktop.

## 2.22.1 (2026-12-04)

### Fixed

- ATROPHY_WARNING reaches you with your treadmill off. While the HUD panel is hidden, the sit-too-long card stays up as a card. Before, the card folded after a minute into a readout on the hidden panel.
- ATROPHY_WARNING counts your seated time after your treadmill switches off mid-walk. Before, the lost link read as a belt still running, so the seated time never grew.
- Programs: FIT_TO_DECK's line on a program card reads "5 program steps are faster than STRIDE_FIT 4.5 km/h." It used to say steps "run above" STRIDE_FIT, which read like footsteps and running. The confirm text and the program editor's flag use the same words.

## 2.22.0 (2026-12-04)

### New

- DATA_HAVEN works with a Firebase project of your own (Labs, off by default). In the DATA_HAVEN section, USE YOUR OWN PROJECT takes the web config from the Firebase console, pasted or from a file, and you sign in with the email and password of an account in that project. Neon Strider never stores the password.
- TEST checks the project under the button, one sentence per check: the project answers, Email/Password sign-in is on, the database exists, and the rules keep each account's data to itself. SHOW QR shows the config as a QR code for your phone, and USE BUILT-IN switches back.
- When Google refuses your account on the built-in project, a second line takes you to USE YOUR OWN PROJECT. The setup guide, docs/cloud-setup.md, walks through the free Firebase setup in about 10 minutes.
- DATA_HAVEN syncs your programs, your treadmill calibration and your personal settings between your devices (Labs, off by default). Calibration covers the belt loop, GROUND_TRUTH's points, the points START FRESH set aside, DECK_PROFILE and STRIDE_FIT, kept per treadmill. Personal settings are the daily goal, the max heart rate, the belt reminder's intervals, Easy start and Easy stop, the session merge gap, and Strava's templates and auto-sync choices.
- When two devices change the same thing, the newer change wins, and the DATA_HAVEN section says when another device's copy replaced yours. A sync never moves a running belt: a new calibration for the treadmill in use waits until the belt is still.
- Your Strava sign-in and per-device settings stay on each device: the HUD, shortcuts, launch at login, Neural flow, LIGHTS_OUT, updates, the saved treadmill, the heart rate sensor and DEADMAN_SWITCH.
- Walks from your other devices show in History while DATA_HAVEN is on and signed in (Labs, off by default). Each one says which device recorded it, and DAILY_TOTAL, the weekly card and WALL_CLOCK count it. DESK_SYNC counts it only on a day you used your PC.
- A walk recorded on another device never goes to Strava from your PC, and the odometer and belt reminder count only the walks your PC recorded. Deleting a walk on one device deletes it on the others.

## 2.21.0 (2026-12-04)

### New

- DATA_HAVEN backs up your walks while you're signed in (Labs, off by default). Each walk you save uploads to your cloud account with its totals and its readings for every second; walks you edit or delete in History are updated there too. Simulated walks never upload, and your settings and Strava sign-in stay on your PC.
- BACK UP HISTORY in the DATA_HAVEN section uploads the walks you saved before, slowly enough to stay inside Firebase's free plan, with its progress under the button. History marks each walk DATA_HAVEN holds with a small cyan database icon.

## 2.20.1 (2026-12-04)

### Changed

- The code that drives the belt now lives in its own library inside the app, ready for an Android app to share. Nothing changes in how the app works.

## 2.20.0 (2026-12-04)

### New

- DATA_HAVEN, a cloud account for Neon Strider, can be switched on in System -> Labs (off by default). It adds a DATA_HAVEN section on the LINKS tab where you sign in with Google in your browser, see the account, name your PC and sign out. Nothing syncs yet. Only the official build's owner can use its built-in project for now.

## 2.19.1 (2026-12-04)

### Changed

- The code that drives the belt now lives in its own library inside the app, ready for an Android app to share. Nothing changes in how the app works.

## 2.19.0 (2026-12-04)

### Fixed

- Large Windows text sizes, all pages and your HUD: rows of buttons wrap into even rows that fill their card, labels stay centred and whole, and no text is cut off.
- Programs: FIT_TO_DECK sits on its own row above EDIT, COPY and DELETE.
- Program editor: every step shows the names of its fields.
- System, DECK: your belt service note moves under MARK SERVICED when the row is too narrow for both.
- Your HUD header keeps NEON STRIDER and its status inside the panel at every text size.
- Cards on your HUD scroll their text at the largest text sizes and keep their buttons in view.

## 2.18.0 (2026-12-04)

### New

- History: your walk chart draws GAIT_TEMPO, your cadence, as a dashed white line with its range in spm. A second with no steps leaves a gap in the line.

## 2.17.0 (2026-12-04)

### Changed

- The programs RUN PROGRAM and the sit-too-long card offer are picked on the HUD page now, under the HUD's pin order.
- Each picked program shows its place on the HUD as a number.
- System, Desk links to the HUD page's programs under the sit-too-long reminder.

## 2.16.0 (2026-12-04)

### New

- History: a day picked in the Past year calendar shows its own strip of walking, PC time and time away, under the day's date.
- A day picked in the calendar with no saved 5-minute slots says so in one line.

## 2.15.1 (2026-12-04)

### Fixed

- The Past year calendar in History leaves out a month name that would be cut off at larger Windows text sizes.

## 2.15.0 (2026-12-01)

### Changed

- RUN PROGRAM on the HUD shows up to three programs, one compact row each: the ones picked in System, Desk, Programs on the HUD (the first three until you pick). The sit-too-long card uses the same picks.

## 2.14.2 (2026-12-01)

### Fixed

- The minified HUD no longer keeps an empty band over ENGAGE and DUMP. At a top corner the program line shows under the buttons.

## 2.14.1 (2026-12-01)

### Fixed

- The HUD now follows the order on the HUD page for CONTROLS and PROGRAMS too, not just the stats.

## 2.14.0 (2026-12-01)

### Changed

- The minified HUD shows your pinned stats in pin order, not always speed, time and distance. PULSE_RATE joins the minified HUD only when you pin it.

## 2.13.1 (2026-12-01)

### Changed

- A switch with a single extra fact shows it under its sentence, with no More to open.
- Extra facts under switches that only repeated the switch or its HUD card are gone.

### Fixed

- The dashboard opens at once from the tray icon, the first time after start-up too.
- A tray icon click right after the dashboard closes now opens the dashboard again.

## 2.13.0 (2026-12-01)

### Changed

- Live: VELOCITY and TILT keep their units on one line whatever the readings.
- Live: ENGAGE and DUMP share one line for their names and one for their plain lines.
- Live: NEXT, PASS and END share one line for their names and one for their plain lines.
- Live: NOW and DONE on the program card start their values at one edge.
- Live: every stat's number ends at one edge, with its unit one space after it.
- Live: each HUD pin sits on its stat's codename line.
- Live: PULSE_RATE's chart runs under its name to its number.
- Live: DESK TIME WALKED's number stands clear of DAILY_TOTAL's quota bar.
- Programs: Edit, Copy and Delete sit level with FIT_TO_DECK's name.
- Programs: the step editor's fields line up under their column names.
- History: every walk's time, km, duration, kcal and speed line up in columns.
- History: ALTITUDE_GAIN sits on a walk's first line with its stats at 100 % text.
- History: program tags take a line under a walk's stats, and a walk with no tags keeps one line.
- History: the upload button shows its state as an icon, with the word in its tooltip.
- History: the weekly panel and the totals keep their values level when a label wraps.
- History: DESK_SYNC's title sits level with its line.
- System: each switch sits on its setting's codename line, and opening More leaves it in place.
- HUD: each widget's name, HUD label and move buttons line up in columns down both lists.
- HUD: each widget's HUD label and buttons sit on its codename line.
- System: a saved limit's "Saved." moves its neighbour's hint down with its own.
- System: a wrapped limit label moves its neighbour's field down with its own.
- System: DECK_PROFILE's Forget all and START FRESH sit on their first line.
- System: LOCKED ON TOP sits on GROUND_TRUTH's codename line.
- System: GROUND_TRUTH's points line up SPEED, STRIDE, FACTOR, RUNS and RUN in columns.
- System: a point's FACTOR note no longer moves the point's other readings.
- System: each shortcut's keys and ADD sit on its name's line, with ADD in one column.
- System: each permission's OPEN SETTINGS sits on its name's line.
- System: BELT_LOOP, ADD_SPEED and STRIDE_FIT keep each field, unit and button on one line.
- System: RUN, NEXT and STOP share one height and one line for their names.
- System: Maintenance's readings and service status share one line.
- System: the Updates title and its build number share one line.
- Rail: every page name, PIN OPEN and the treadmill link start at one edge.
- Rail: the treadmill link's plain line sits under its label.
- Calibrate offer: Don't ask again, Not now and Calibrate share one line for their names.

### Fixed

- Lights out keeps your treadmill asleep while your display is off: after it stops a walk or pause, after the app restarts or relinks, and after you wake the deck at the treadmill without walking.
- Lights out ends a program waiting for GO when your display goes off, so your treadmill can sleep. A program rest still carries on.

## 2.12.0 (2026-12-01)

### Changed

- HUD: the empty band between your controls and your program is gone.
- HUD: the status line under your controls takes room only while it has something to say.
- HUD: HR keeps room for a heart zone line only while your program has a heart zone or pulse step.
- NEXT reads "skip step" on the HUD and on Live.
- END reads "pause belt" or "set 3.5" on the HUD and on Live.
- QUIET reads "set 3.5" while QUIET holds your belt.
- GO reads "start cycle" during a program rest.
- SNOOZE reads "wait 15 min" on the sit-too-long card.
- HUD: a running program reads as labelled rows: NOW, THEN and DONE.
- HUD: the step clock on the NOW row is the one countdown.
- HUD: DONE gives the program's end on your PC's clock, then the minutes left.
- HUD: a segment bar and "step 6 of 11" show where your program is.
- Live's program card uses the same NOW and DONE labels.
- HUD: the running strip keeps the step clock in view.
- HUD: while your treadmill link is down, the RELINK button in the header is the one way to retry.
- HUD: buttons side by side share one line for their names and one for their plain lines.
- HUD: VEL TARGET and TILT TARGET take one line at every text size.
- HUD: RUN PROGRAM tiles keep their names level, and their speeds too.
- HUD: STAY STILL reads "keep belt paused" on the eye break card.
- HUD: DUMP on the running strip fits "end walk" on one line.
- HUD: a stat spanning both columns shows its number at the size of its neighbours.
- HUD: the STASIS clock and QUIET's speed sit level with their labels.
- HUD: a program rest on the strip takes two lines, so ENGAGE keeps its place.
- HUD: the header takes one line in every state at 100 % text size.
- HUD: a note from your treadmill takes one line under your controls, so they stay put.
- HUD: the panel's turned-down top-right corner minifies and expands the HUD, with an arrow showing which way.

## 2.11.0 (2026-11-30)

### Changed

- Live lists every stat at once, one row each, grouped as THIS WALK, TODAY AND ALL TIME and NOW.
- GAIT_TEMPO, ALTITUDE_GAIN and DESK TIME WALKED stay on Live with a heart rate sensor or Neural flow on.
- The VELOCITY and TILT cards are shorter, and each slider ends with its target.
- Live writes each stat number in white with its unit in lower case.

## 2.10.0 (2026-11-30)

### New

- History tags each walk with the programs the walk ran, by name.
- History can show the walks of one program, with totals for that program's walks.

## 2.9.0 (2026-11-30)

### Changed

- A press of ENGAGE during a program's rest now starts your next cycle at its speed.
- HUD: at 100 % text size, STASIS, DUMP and QUIET share one row at one height, with no wrapped lines.
- HUD: VEL TARGET and TILT TARGET take their stepper's colour, so the two labels read apart.
- HUD: a stat's unit stays beside its number at every text size up to 225 %.
- HUD: a program's step clock is never cut. A narrow HUD puts the clock on a line of its own.
- HUD: NEON STRIDER no longer runs into the minify button at 225 %.
- HUD: with your treadmill offline the reason shows whole. At large text sizes CONNECT moves under the reason.
- HUD: RETRY NOW shows only after a failed try. CONNECT shows before any.
- HUD: with no link, every control that needs one dims the same way. END says "end program".
- HUD: NO SIGNAL dims the readings like the other link states.
- HUD: QUIET, NEURAL_FLUIDITY and ABOVE STRIDE_FIT keep their reading on the status row.
- HUD: a wait for GO drops "// PRESS GO" when the headline is too long for your HUD.
- HUD: the STASIS clock says PAUSED only for a pause you made on your belt.
- HUD: cards put their text at full width with one row of buttons under the text.
- HUD: the update card names NOTES and says Install sits with your release notes.
- HUD: ENGAGE and your program buttons dim while your deck sleeps. The wake line comes first.
- HUD: the walk-away card's RE-JACK and DUMP look like the panel's and sit on one row.
- HUD: a heart rate zone appearing mid-walk no longer moves your controls. The range reads "133–152 BPM".
- HUD: the eye-break countdown is the largest thing on its card. SHUTTER // CLOSE fits one line.
- HUD: seconds read "30 s" on every card and toast.
- HUD: program names show as saved, like "Workday". T-MINUS gets its plain line.
- HUD: a deck that adjusted your target shows a yellow note. A refusal stays red.
- HUD: LIGHTS_OUT's toast says DECK ASLEEP and gets its plain line. A start at your treadmill reads "POST-MEAL // GO".
- Live's main button is HOLD while a program walks, as on the HUD. The program card drops its own HOLD and GO there.
- A program waiting for GO shows one lit GO on Live, with one line under it.
- The program card's NEXT, PASS and END say what they do. END says what your belt does next.
- Offline, the program card dims and only END stays on.
- STEP_MAP's legend shows the program's highest speed and tilt.
- The FIT mark on the speed slider no longer moves the buttons under it.
- The calibration offer on Live sits above a running program, so STEP_MAP stays in view.
- Programs name Edit, Copy and Delete on each row. Delete is magenta.
- The program editor names its % column TILT. Its end-of-program note is two short lines.
- GROUND_TRUTH lists no speeds until your belt loop is saved, and says so beside LOOP_LENGTH.
- GROUND_TRUTH shows one result row after a run, with CLOSE as the main button.
- GROUND_TRUTH counts calibrated speeds ("2 of 6 calibrated"). STRIDE_FIT moved under the points.
- While GROUND_TRUTH holds your dashboard on top, its panel is outlined and scrolled into view. UNPIN is now UNLOCK.
- Live, Programs and History write units in lower case ("1.72 km", "5.0%"). Tilt presets show one decimal.
- NEXT and PASS are yellow program buttons on Live and Programs, as on the HUD. END matches the HUD's outline.
- Offline, Live dims the program card and STEP_MAP. Both say your treadmill is offline.
- Programs shows the same NO_CARRIER line with CONNECT.
- The calibration offer is a GROUND_TRUTH card with its buttons underneath. NOT NOW hides the card until the next start. Don't ask again stops the offer for your treadmill.
- Live no longer scrolls while the calibration offer shows.
- FIT_TO_DECK sits with each program's other buttons.
- History puts each walk on one line. A walk's Strava state shows only when uploaded, saved, uploading or failed.
- History drops the year from this year's dates.
- A walk saved for Strava gets OPEN FOLDER and MARK AS ON STRAVA buttons.
- The HUD page lists each stat's HUD label in one column, with one short line per option.
- Workday's and VO2 max's notes have new words. Unedited copies pick them up.
- HUD: a note about a press gets lines of its own right under your controls. It covers nothing. The program section moves down for it.
- HUD: ENGAGE's timeout note now sits under ENGAGE.
- HUD: units read in lower case on toasts, cards and notes, like "1.72 km · 3.2 km/h" and "63 min idle".
- HUD: DECK_REFUSED and DECK_ADJUSTED name only what your press changed, with an arrow: "0.6 → 0.8 km/h".
- HUD: a program's step line drops its least useful parts before anything is cut. The clock never goes.
- HUD: a step's length reads "5 min", not a clock. Step codes are in capitals, plain words in lower case.
- HUD: a wait for GO never adds "// PRESS GO". The filled GO says it.
- HUD: the wait after a 0 km/h step reads STILL STEP DONE.
- HUD: the sit-too-long card is shorter. Its programs sit two to a row, then SNOOZE and ENGAGE share one row.
- HUD: the eye-break card turns yellow while it pauses your belt. GO and STAY STILL share one row.
- HUD: the service card's button reads MARK SERVICED. The update card's reads NOT NOW.
- HUD: presenting reads PRESENTING // CARDS DELAYED.
- HUD: SCANNING and LINKING are cyan. "Link lost." and its RELINK box are red.
- HUD: NEURAL_FLUIDITY and the LOCKED heart rate zone word are no longer green. Last week's change is dim.
- HUD: QUIET and NEURAL_FLUIDITY show one speed format, "2.0 / 3.5 km/h". Their labels stay whole.
- HUD: ABOVE STRIDE_FIT says "limit 4.5", so the number reads as your stride's limit.
- HUD: ENGAGE dims while your belt winds down. Its tooltip says why.
- HUD: NO SIGNAL dims every control that needs your treadmill and says "No data from your treadmill."
- HUD: the still strip shows TODAY's unit. A program's rest shows its name as saved over "next walk".
- HUD: strip numbers start at their label's edge.
- HUD: a start at your treadmill reads "POST-MEAL // GO" with "started at your treadmill" under it.
- HUD: the rest warning reads "Workday in 30 s", with SKIP REST right under it.
- HUD: the walk-away card reads "You locked your PC. Your walk is kept."
- HUD: LIGHTS_OUT's line reads "Your belt stops when your display turns off."
- System, Treadmill and Shortcuts: incline settings and shortcuts now say TILT. Speeds show one decimal, such as 12.0 km/h.
- System, Calibration: the fastest walk question and START FRESH sit under POINTS. The tap run shows STOP and END RUN. END RUN leaves your belt going.
- System, Calibration: a run's result says plainly how far your belt is from what your treadmill shows.
- System, Calibration: KEEP NEW, which deletes the old points, is now the magenta button. RESTORE is the cyan one.
- System, Calibration: the target list is TARGET_LIST. Walk and sweep speeds move on with NEXT.
- First-connect calibration card: DISMISS replaces SKIP.
- System, Strava: the upload-now button is UPLINK TODAY, also on History. DAILY_UPLINK is only the daily switch.
- System, Strava: AUTO-SYNC shows PAUSED when Strava pauses it. A Strava error toast goes once the Strava section shows the same line.
- Success lines now carry a cyan tick. Work in progress is grey. Busy chips such as UPLOADING are cyan.
- System, Desk: settings sit in four groups with headings. Times read min and s.
- System, Maintenance: the last service date also shows as "Thu, Oct 22".
- Connect dialog: one height in every state. A failed scan names SCAN AGAIN.
- System, Strava: SYNC NOW, SAVE FOR STRAVA and DAILY_UPLINK sit right under your account.
- System, Strava: the template fields fold away under TEMPLATE FIELDS.
- System, Strava: a paused auto-sync says why once, under AUTO-SYNC, with RETRY NOW beside it.
- System, Strava: a failed auto-sync raises no toast while the Strava settings are open.
- System, Strava: with no account linked you see only what works without one.
- System, Strava: one reason sits beside CONNECT ACCOUNT.
- System, Strava: the daily rollup is now DAILY_UPLINK, one Strava activity per day.
- System, Updates: an offer reads UPDATE READY once.
- System, Updates: release notes never show an empty version heading.
- System, Updates: INSTALLS BY ITSELF WHEN IDLE reads as a quiet status line.
- System, Maintenance: MARK SERVICED sits beside the service bar, with ODOMETER last.
- System: the step-counter note shows once, in Diagnostics.
- System: FOOTFALL and DEADMAN_SWITCH show COUNTING while your treadmill counts steps.
- System: each codename sits on its own line, with its plain meaning under it.
- System: HEART_LINK and GHOST_POD read OFF while switched off.
- System, Heart rate: an unset max heart rate shows an empty field with the age-30 estimate as a hint.
- System, Diagnostics: the recording line is cyan and POLL_RATE says ms.
- System, Diagnostics: FORGET ALL sits by DECK_PROFILE, so it plainly clears speeds and incline levels together.
- System: "Hold cards while presenting" is now "Delay cards while presenting".
- Connect dialog: the dashboard's fonts, a cyan scan and one way to close.
- Connect dialog: the empty-scan hint names SCAN AGAIN.

### Fixed

- A program waiting for GO keeps its next step's length whole on your HUD at large text sizes.
- The Live card names the waiting step the way your HUD does, with its length in minutes.
- QUIET's status line is cyan and shows its speed in km/h where it fits.
- The eye-break card keeps one colour through every phase: yellow when it pauses your belt, cyan when it leaves your belt alone.
- The eye-break card's GO and STAY STILL share one row on the right.
- A start your treadmill ignored now names the button to press again.
- LOCKED ON TOP is cyan, as a window state.
- The GROUND_TRUTH tap run says SHOWN and REAL for the two speeds.
- DON'T ASK AGAIN and NOT NOW look the same as their neighbours.
- GO after a program's rest now starts your belt on the first press.
- Neon Strider sends a start again when your paused treadmill misses one.
- HUD: a note about a press no longer covers TILT TARGET. It opens over the program section under the controls.

## 2.8.0 (2026-11-30)

### Changed

- HUD: while a program walks, ENGAGE becomes HOLD and pauses your program. The program card keeps NEXT, PASS and END.
- HUD: END's plain line says what your belt does next: back to your speed from before the program or a pause.
- HUD: ENGAGE names the speed it starts your belt at. VEL TARGET and TILT TARGET show their units.
- HUD: RUN PROGRAM names its unit once and each program button shows only its start speed. Long program names wrap to a second line.
- HUD: a running program's readout heads with your program's name, with PAUSED in front while your program is paused. Its time left is set larger. The readout leaves no gap above its buttons.
- HUD: every stat's number lines up with its label. Each unit keeps its place as digits come and go.
- HUD: while your belt is still, the last walk's stats dim and QUIET turns off. STANDBY is cyan, so yellow means a program or a warning.
- HUD: the status line sits under the controls, so ENGAGE comes right after your stats.
- HUD: your treadmill's state sits on its own line under NEON STRIDER, lined up with its letters. Minify stays at the top right.
- ATROPHY_WARNING, the sit-too-long card, says to wake your deck once in its line under the buttons. The buttons no longer repeat it.
- With your deck asleep, the HUD shows "wake deck first" once: on ENGAGE when the panel has it, else on the program card's GO or the program toast.

## 2.7.5 (2026-11-30)

### Changed

- GROUND_TRUTH's point list says once under the points that a GAIT_SYNC run replaces a learned stride. Each DECK_GAIT row keeps only where its stride came from.

## 2.7.4 (2026-11-30)

### Changed

- The program editor names every step above STRIDE_FIT in one line under the steps. Each of those steps shows its speed in yellow.

## 2.7.3 (2026-11-29)

### Changed

- SKIP on a running program is now NEXT, so it no longer reads like PASS. It still goes to the next step.

## 2.7.2 (2026-11-29)

### Changed

- The DEFERRED eye-break card shows the clock time your belt pauses for your eye break, in one line.

## 2.7.1 (2026-11-29)

### Fixed

- Hints, notes, cards and error messages on the HUD and the dashboard now say "your belt", "your treadmill" or the feature's codename, so each line makes sense read alone.
- Messages that ask you to act say what to press and where, such as "Wake your deck first from your treadmill console or remote."

## 2.7.0 (2026-11-29)

### New

- New ALTITUDE_GAIN stat (CLIMB on the HUD) counts the metres you climb while walking on an incline. Pin CLIMB on the HUD page.
- History shows metres climbed on each walk that went uphill, plus a Climbed total. Older walks get their climb from the readings saved with them.

## 2.6.1 (2026-11-29)

### Changed

- With the deck off (standby), the HUD hides its panel whatever "When the belt is still" says, since nothing on it works until the deck is woken. Cards and toasts still show, and the panel comes back as soon as the deck wakes; a program waiting for GO then gets its 30 s of the whole panel.

## 2.6.0 (2026-11-29)

### Changed

- GROUND_TRUTH: on a treadmill whose step counter counts, GAIT_SYNC now measures your stride from your treadmill's own footsteps.
- Press COUNT STEPS and walk at an even pace. GAIT_SYNC ends by itself once your cadence settles, about a minute in, and saves the stride with UNDO as before.
- Double counts are dropped first.
- GAIT_SYNC still takes taps on a treadmill that counts no steps, and TAP INSTEAD or Space switches to tapping at any time.
- If your treadmill stops counting, for example when the link drops, GAIT_SYNC says so and takes taps.

## 2.5.0 (2026-11-29)

### New

- DECK_GAIT: on a treadmill with a working step sensor, GROUND_TRUTH learns your stride from your walks. When the treadmill's step count and your calibration disagree by more than 5 % at one speed, over 2 minutes of steady walking on 2 walks that agree, that speed's stride is updated after the walk.
- Slow speeds below your slowest calibration point get a stride of their own, so steps and cadence there stop using the slowest point's stride.
- Only the stride is learned. Distance and belt speed stay as you calibrated them, and a learned stride never changes the belt's speed.
- A stride you tapped with GAIT_SYNC is kept. A GAIT_SYNC run or deleting the point replaces a learned stride, and each point row says when its stride was learned.
- GROUND_TRUTH accepts strides from 15 cm, for the short steps of a very slow walk.

## 2.4.0 (2026-11-29)

### New

- GAIT_TEMPO, a new stat for the HUD and the Live page, shows your cadence in steps per minute from the steps the treadmill counts, over the last 20 seconds. It shows `--` on a treadmill without a step sensor and while the belt isn't running.
- History shows each walk's average cadence, and walks sent to Strava (automatically or as a saved file) carry the cadence on every point.
- GHOST_POD sends your watch the cadence the treadmill counts. A treadmill without a step sensor still sends the cadence worked out from speed and stride.
- Strava titles and descriptions can show the average cadence with `{avg_cadence}`, and the CSV export has an average cadence column.

## 2.3.0 (2026-11-29)

### Changed

- FOOTFALL is out of Labs and on by default, in System -> Desk under the idle pause.
- On a treadmill whose step counter counts, your footsteps count as input for the idle pause, so a hands-free walk (a video, reading) never brings up the walk-away warning.
- Idle minutes count from your last footstep.
- Walk-away no longer warns 45 s after your footsteps stop, because DEADMAN_SWITCH stops your belt within seconds of you stepping off.
- System -> Diagnostics still shows your treadmill's step counter line.

## 2.2.1 (2026-11-29)

### Fixed

- DEADMAN_SWITCH and Lights out keep sending the stop for as long as your treadmill reports the belt running, instead of giving up after 20 s.
- The DEADMAN_SWITCH card shows BELT RUNNING when your treadmill ignores the stop for 20 s, and asks you to press stop on your treadmill's console or remote.
- The DEADMAN_SWITCH card shows BELT STOPPED once your belt stops.
- Any press that drives your belt (Engage, GO, a speed or incline) ends the stop, so your belt is not stopped later once you carry on walking.

## 2.2.0 (2026-11-29)

### New

- DEADMAN_SWITCH stops your belt 3 seconds after you step off.
- Your treadmill's step sensor arms DEADMAN_SWITCH at your first footstep after each start.
- After 3 seconds with no footstep, DEADMAN_SWITCH stops your belt, ends any program and saves the walk.
- The HUD shows a DEADMAN_SWITCH card with the reason and an OK button. Press Engage to start a new walk.
- DEADMAN_SWITCH is on by default, with a switch in System, Treadmill.
- DEADMAN_SWITCH never arms on a treadmill with no working step counter.
- If the Bluetooth link drops mid-walk, DEADMAN_SWITCH stops your belt on reconnect when no footstep was counted since the drop.

## 2.1.0 (2026-11-29)

### New

- History, the STEPS stat, the CSV export and Strava's `{steps}` now show the footsteps the treadmill counts, on a treadmill with a working step sensor. Before, steps were worked out from distance and stride.
- Steps the treadmill counts twice are dropped, so a heel-toe strike is one step.
- A treadmill's step count that resets mid-walk, or a treadmill switched off and on, keeps the steps already counted.
- A treadmill without a step sensor keeps the estimate from distance and stride.

### Fixed

- The first walk after connecting counts the treadmill's own steps from the first step, on a treadmill whose step sensor has counted before. STEPS no longer starts on the estimate and then drops to the treadmill's count.
- A treadmill whose step sensor stops counting goes back to the estimate from distance and stride after 2 minutes of running belt.

## 2.0.2 (2026-11-29)

### Changed

- The app now asks the treadmill for its readings every 150 ms while the belt moves, up from every 600 ms. Step counts and speed arrive about three times as often. A still belt keeps the slower rate.

## 2.0.1 (2026-11-29)

### New

- System, Diagnostics: POLL_RATE sets how often the app asks the treadmill for its readings while the belt moves: 600 ms as usual, or 300, 150, 100 or 50 ms for a TRAFFIC_TAP recording that shows how often the deck updates them, such as its step count. A still belt is always asked every 600 ms, and commands never wait for the faster polls. Each recording notes the rate. Every launch starts at 600 ms.
- System, Diagnostics: ADD POLL_TEST saves a five-minute test program to Programs for a recording at a fast POLL_RATE: three speeds, a pause, and a last step that waits for GO.

## 2.0.0 (2026-11-28)

### New

- Neon Strider is now on the Mac: every release has a disk image for macOS 13 or later (Apple Silicon and Intel), and installed copies update themselves. It isn't notarized yet, so the first time you open it, choose Open Anyway in System Settings, Privacy & Security.

## 1.97.0 (2026-11-28)

### New

- State words and button labels decode from glitch noise in about a quarter second when they change. Ticking numbers stay plain. Reduced motion turns the effect off.

## 1.96.1 (2026-11-28)

### Changed

- Timers, countdowns and live numbers keep one width as their digits change on the HUD and the Live page, so the units and controls beside them stay put.
- Words that swap in place keep the room of their longest form, from the HUD's link word to ENGAGE, DUMP, HOLD and GO, the eye-break blink steps and dashboard buttons like Copy.

## 1.96.0 (2026-11-28)

### New

- **DAILY_QUOTA**, a daily km target, off by default. Switch it on in System, Desk, and set the km. TODAY on the Live page, the HUD and STEP_MAP then shows the day's km against the target with a thin bar. The bar fills as you walk and stays full past the target, with no alert.

## 1.95.1 (2026-11-28)

### Changed

- The sit-too-long nudge now comes after 20 minutes of PC use without walking, down from 30. A setting you changed yourself is kept.

## 1.95.0 (2026-11-28)

### New

- New DAILY_UPLINK button in System, Strava, and on History's heading for today: it uploads today's walks to Strava now as one activity, named like the daily rollup. It works with auto-sync off and before the rollup time.
- Walks of today already on Strava stay as their own activity and are never sent again. A walk after the press goes up as a separate activity on the next press.
- The button is off while a walk runs, with no walks today, or once today is on Strava, and the line under it says which.

### Fixed

- The HUD strip and running strip fit the window at every Windows text size, up to 225 %: no sideways scroll, ENGAGE and STASIS keep their whole words, and the program line hides whole lines instead of half of one.

## 1.94.0 (2026-11-28)

### Changed

- Workday now walks 5 minutes every 20 instead of every 30, still at 3.0 km/h and 5 %. A Workday you never edited moves over; an edited one keeps your settings.

## 1.93.0 (2026-11-28)

### New

- FOOTFALL in System, Diagnostics, off by default: walk-away can count the treadmill's own step count as you on the belt. A video walk with no typing keeps going while the steps move.
- With FOOTFALL on, no steps and no input for 45 s starts the walk-away warning, so an empty belt pauses about a minute and a quarter after you step off.
- Diagnostics shows the treadmill's step count and whether it moves, so you can check the treadmill counts real steps first.
- PASS sits out one cycle of a repeating program such as Workday and keeps its schedule. The next walk comes at its usual time, one repeat after the passed one was due.
- PASS is on the HUD, the Live program card and the tray menu. During a rest it passes the next walk; on a walk or a walk waiting for GO it passes that one.
- PASS never starts the belt. A walk that comes due on a still belt waits for GO as before, and SKIP keeps its meaning.
- A passed cycle walked nothing, so History has no entry for it. The HUD and the Live card say which cycle was passed until the next one begins.

### Fixed

- The walk-away cards on the HUD put their buttons under the text at large Windows text sizes, so the text no longer wraps one word per line.

## 1.92.0 (2026-11-28)

### New

- Each program on the Programs page shows about how far one pass walks (a cycle, for repeating programs).

### Fixed

- Updated a library the app uses for cookies to close a published security advisory.
- The HUD header keeps one height whatever the link word reads, so the buttons under it stay put at large Windows text sizes.
- The HUD's program buttons now stay inside the panel at larger Windows text sizes.
- ENGAGE keeps its place on the HUD strip while a program rests, the strip shows ATROPHY_WARNING or the belt is paused.
- A refused press on the HUD strip shows its note beside ENGAGE and leaves the logo row clear for dragging.
- History: at the largest Windows text sizes, session rows keep their totals and the upload and delete buttons apart, and the calendar skips month names that would touch.
- System: status labels such as the heart rate link wrap instead of being cut off at the largest Windows text sizes.
- Live: the first-connect calibration card takes the place of the stats and is shorter, so the page no longer scrolls when it shows.

## 1.91.0 (2026-11-27)

### New

- LINK UP: the HUD's NEON STRIDER logo decodes in a short glitch each time the treadmill connects.
- A yellow scanline sweeps the HUD with the new step's name when a running program changes step. Both stay still when Windows asks for less motion.

## 1.90.0 (2026-11-27)

### New

- VELOCITY shows a spark chart of the belt's speed over the last 10 minutes, under VEL on the HUD and in the Velocity title row on the Live page.

## 1.89.0 (2026-11-27)

### New

- While the belt is paused, a STASIS clock counts how long the pause has lasted. The HUD shows the clock in its status row or strip. The Live page shows the clock beside Velocity's pin.

## 1.88.0 (2026-11-27)

### New

- Today's walking time shows next to the km on the TODAY tile, the HUD strip and the program map.

## 1.87.4 (2026-11-27)

### Fixed

- The ENGAGE tooltip on the sit-too-long card no longer promises the usual speed. The button starts a plain walk, the same as Engage.

## 1.87.3 (2026-11-27)

### Fixed

- When GO on the Live program card fails to start the treadmill, the reason now shows under GO instead of under Engage.
- The sit-too-long card on the HUD shows a failed start only for its own ENGAGE. The HUD panel no longer shows the same failure a second time.

## 1.87.2 (2026-11-27)

### Fixed

- Live no longer scrolls with a program running, paused or waiting for GO and the STATS view open.
- The program card puts the step and the time left on one line. LIFETIME_ODOMETER no longer wraps its name.

## 1.87.1 (2026-11-27)

### Fixed

- The Strava TCX preview now says when Copy could not reach the clipboard, and confirms when it worked.

## 1.87.0 (2026-11-27)

### New

- DESK_SYNC on the History page: today's mark pulses on once, the moment today's walking first counts. It stays still when animation effects are off in Windows.

## 1.86.0 (2026-11-27)

### New

- Programs has a Clone button beside Edit: it opens the editor with a copy of the program as a new one, named with // CLONE, and saves nothing until SAVE.

## 1.85.0 (2026-11-26)

### Changed

- While the treadmill is asleep, ENGAGE, GO, the sit-too-long card's buttons and a program's 30-second warning say "wake deck first" before you press.
- The HUD strip shows a program's rest with the time to its next walk. An unanswered GO folds the HUD back to the strip after 30 seconds, with GO as the strip's main button. Toasts no longer repeat the belt and link states the HUD header already shows.

## 1.84.1 (2026-11-26)

### Fixed

- A restart keeps the desk timers, LIGHTS_OUT leaves a program at rest alone and DUMP ends a walk where the walk-away began.
- Week cards count desk days and compare km per desk day, so a day off the PC never counts against a week.

## 1.84.0 (2026-11-26)

### Changed

- The HUD shows one card at a time, most urgent first. GO, RE-JACK or ENGAGE drops a waiting ATROPHY_WARNING because the belt is starting. Cards held during a presentation come back one by one after the presentation ends.
- ATROPHY_WARNING shows once: left unanswered for a minute, the card folds into a yellow seated-time readout on the HUD. Snoozes in a row get longer: 15, 30, then 60 minutes.

## 1.83.0 (2026-11-26)

### Changed

- An eye break that comes due while you walk now waits for the belt to stop. After 10 minutes of waiting the belt pauses for the break as before.
- Eye breaks play no tones while the microphone is in use. A break moved earlier to fit a program rest now gets its heads-up.

## 1.82.0 (2026-11-26)

### Changed

- With Install automatically on, updates install at most once a day with no UPDATE READY card on the HUD and never during a call or presentation.
- What's new now waits until you open the dashboard yourself and keeps any notes you haven't read yet.

## 1.81.0 (2026-11-26)

### Changed

- HUD buttons keep their place in every program state, in a top or a bottom corner. The header stays on screen at large text sizes.
- QUIET lights up during a call and its line reads QUIET // DAMPED. Belt and program buttons say pause belt, pause program, resume belt or resume program. The status row's button reads RETRY NOW while RELINK counts down.

## 1.80.0 (2026-11-26)

### Changed

- Live: while QUIET holds the belt, the header shows the quiet speed and the speed QUIET puts back. With no treadmill linked the last readings dim as on the HUD. The NO_CARRIER row is as tall as STASIS and DUMP, so the panels under the row stay put. STEP_MAP keeps a rest row on one line and shows three steps at large text sizes.
- History: the time frame tabs sit on the totals, right over the session list they change. EXPORT CSV stays off until a walk is saved. DESK_SYNC's plain line sits apart from its sentence.
- Strava's rollup time is greyed out while Daily rollup is off. Wrapped lines on Live, History, Programs and the HUD page never start or end with a lone dot.

## 1.79.1 (2026-11-26)

### Changed

- Connect, delete, What's new and TCX preview dialogs now share one look.
- The connect dialog's scan button reads "Scan again".

## 1.79.0 (2026-11-26)

### Changed

- Each reading has one name: speed is VELOCITY and incline is TILT everywhere. Each codename on Live tiles, cards and the HUD page's rows has a small grey line under it saying what it means.
- The treadmill link reads LINKED, RELINK or NO_CARRIER on the HUD and the dashboard; the heart sensor and foot pod chips say NO_CARRIER too. The sit-too-long card and its setting are now ATROPHY_WARNING. System's ROUTINE tab is now AUTOMATION. Shortcuts moved to CORE.

## 1.78.2 (2026-11-26)

### Changed

- DUMP has its own look on the HUD and the Live page: a thick magenta outline with a stop square. STASIS stays cyan.
- Colours keep one meaning everywhere: cyan for on and selected, magenta for incline and actions that delete or end, yellow for programs and warnings. Every switch turns on cyan.

## 1.78.1 (2026-11-26)

### Fixed

- HUD buttons stay in place when a note, a status line or the offline line comes or goes, in every view and corner.
- HUD notes say in plain words what the treadmill did; steppers say TARGET, program buttons show their first speed and QUIET fills while holding the belt. The link word in the HUD header stays on one line.

## 1.78.0 (2026-11-26)

### Changed

- System: a calibrated treadmill shows its Calibration as one status line with a GROUND_TRUTH details expander, and RUN says on its own row why it is off.
- System: each tab has links to its sections, and each switch has one short sentence with a collapsed More for the rest.

## 1.77.0 (2026-11-26)

### Changed

- Programs and History now label their controls: the run length, heart zone and remove buttons, the Strava upload state and the totals range.
- A new History starts with one line instead of cards of zeros, and Save stays in view in the program editor.
- Program tones moved to System, ROUTINE.

## 1.76.9 (2026-11-26)

### Fixed

- The Live page keeps speed, tilt, STASIS, DUMP and the program's HOLD, SKIP and END in view at 125 % and 150 % Windows text size. The calibration offer sits under the controls, so the controls stay put when the offer shows or after SKIP.
- The slider reads SET TARGET and the preset at the target shows as pressed. MAP is now a switch between MAP and STATS. With large text the rail's link icon also shows the link state by shape.

## 1.76.8 (2026-11-25)

### Changed

- Settings and HUD text is shorter and clearer, and the empty History page now says how a walk gets recorded.

## 1.76.7 (2026-11-25)

### Fixed

- A dashboard button that fails now shows the reason right under the button, not in a toast in the corner.
- Buttons covered: GO, Pause, Skip and End on the program card, program delete, stat pins, the HUD page's lists and pickers, Live speed and tilt, Desk settings, Maintenance and Pin open.

## 1.76.6 (2026-11-25)

### Fixed

- Number fields in System now say "Saved." after a change, and name the limit when a value was held to it.
- Icon buttons in Programs, History and the HUD page have titles, a bigger click area and a gap before Delete.
- Delete is off for a walk that is still recording.
- The History year grid is one tab stop, and arrow keys move between days.
- Pin open and Pinned report their state to screen readers.
- Diagnostics steps no faster than every 200 ms.
- Strava sync times, Shortcut "Off" and skipped calibration speeds are easier to read.

## 1.76.5 (2026-11-25)

### Fixed

- The speed and tilt sliders now have names for screen readers and show a focus ring on Tab. Both stay locked while the treadmill is offline.
- The Live page writes km/h in lower case beside TARGET.
- STEP_MAP labels its top speed and tilt as a legend on the chart. Finished steps and the STASIS and DUMP hint lines are easier to read. The rest between cycles reads "speed before program".

## 1.76.4 (2026-11-25)

### Fixed

- Dashboard dialogs take keyboard focus and close on Escape. Dashboard animations follow the system setting to reduce motion.
- Strava Disconnect, template reset, shortcut reset, Forget heart rate sensor and deleting a calibration point now ask before they run.

## 1.76.3 (2026-11-25)

### Fixed

- The program editor asks before discarding unsaved edits on X, Cancel, Escape or a change of page.
- Program steps show a mistyped minutes, speed or incline value as an error under the step.

## 1.76.2 (2026-11-25)

### Changed

- Pausing and resuming now use one word per thing. The belt is STASIS and RE-JACK. A program is HOLD and GO.
- The walk-away card's RE-JACK and DUMP match the belt controls everywhere else.

## 1.76.1 (2026-11-25)

### Fixed

- While the belt rests, the HUD dims only the live stats. Errors, the link status, a program waiting for GO and the new not-connected line under the controls stay at full strength.
- A program waiting for GO shows one prompt on its card. The HUD's update card button reads NOTES, since the button opens the release notes in the dashboard.

## 1.76.0 (2026-11-25)

### New

- QUIET on the HUD and QUIET NOW in the tray menu ease a running belt to the quiet speed. Use them for a listen-only meeting or when someone stops by the desk.
- A second press puts back the speed the belt had. The tray item then reads END QUIET with that speed.
- QUIET never starts a still belt. On a belt already at the quiet speed or slower, the HUD says so and nothing changes.
- A speed set by hand, a new program step or a stop ends QUIET and keeps the new speed. A pause keeps QUIET on, and the second press works once the belt runs again.
- Pressed during a call, QUIET keeps the belt quiet after the call ends, until the second press.
- The quiet speed in System, Desk now stays editable with Slow down on calls switched off.

## 1.75.0 (2026-11-25)

### Changed

- System shows its settings on four tabs, DECK, LINKS, ROUTINE and CORE, in place of the long list of section links that covered half the window at large text sizes. The last tab open is remembered.
- Calibrate this treadmill opens System on the DECK tab at Calibration, and INSTALL on the HUD's update card opens the CORE tab at Updates.

## 1.74.1 (2026-11-25)

### Fixed

- Fixed the shortcut descriptions in System, Shortcuts breaking one letter per line at large Windows text sizes.

## 1.74.0 (2026-11-25)

### New

- The HUD holds back cards that can wait while a slideshow, a game or another full-screen app is in front. The sit-too-long card, the eye-break heads-up, the last-week card, the update offer and the belt service card show once the full-screen app closes, if they still apply.
- HUD toasts are skipped while cards are held, except a running program's GO and SKIP REST toasts.
- Cards that need an answer still show: walk-away, the eye-break resume card and a program waiting for GO. No eye break starts while cards are held, and the belt keeps going as it was.
- While cards are held, the HUD shows a PRESENTING // CARDS HELD line. "Hold cards while presenting" in System, Desk turns the hold off (on by default).

## 1.73.0 (2026-11-25)

### New

- Program tones on the Programs page, off by default: the HUD beeps when a running program moves to its next step.
- A program that starts waiting for GO, for example after `REST COMPLETE // PRESS GO`, plays its own two-tone cue.
- A rising cue plays about 5 s before a step that speeds the belt up.
- The tones only play sound and never move the belt. A paused or stopped belt stays quiet, and opening the HUD never replays an old cue.

## 1.72.0 (2026-11-25)

### New

- The Programs page tags the program you ran last with LAST_RUN beside its name. The "Run or end a program" shortcut starts that program.

## 1.71.0 (2026-11-25)

### Changed

- While a program runs, STEP_MAP on the Live page shows the walk's time, distance and today's distance in its top line.

## 1.70.1 (2026-11-25)

### Fixed

- At a large Windows text size, a long one-word stat name on the Live page shrinks to fit its tile.
- The PC TIME WALKED tile keeps each duration, such as 5h 40m, on one line.

## 1.70.0 (2026-11-24)

### New

- On a Mac: Slow down on calls works (it asks macOS which apps take microphone input), Open at login is a Login Item in System Settings, and System → Permissions shows whether Bluetooth and Input Monitoring are allowed, with a button to the right settings page. Neural flow says when macOS hasn't allowed Input Monitoring yet. A shortcut another app already holds shows crossed out.
- Shortcuts can be changed: System → Shortcuts records a new key for each one (from the keyboard, with the shortcuts paused meanwhile), removes one, or switches a shortcut off, and RESET brings back the defaults. Each shortcut can have two keys. The HUD's minify key moved there from the HUD page, keeping the key you chose.

### Changed

- The WALKED stat's full name is now DESK TIME WALKED (was PC TIME WALKED).

## 1.69.0 (2026-11-24)

### New

- A running program with a fixed length shows T-MINUS, the time left in the whole program and the clock time it ends, on the Live page and the HUD.

## 1.68.0 (2026-11-24)

### New

- Scroll the mouse wheel over the speed or incline value on the HUD or the Live page to nudge it up or down.

## 1.67.5 (2026-11-24)

### Fixed

- The program line on the minified HUD strip no longer ends a line with a dangling dot when it wraps.

## 1.67.4 (2026-11-24)

### Fixed

- Longer stat names on the Live page wrap after an underscore at 100 % text size, so each part stays whole.

## 1.67.3 (2026-11-24)

### Fixed

- The step numbers in the program editor line up with their kind menus at a large Windows text size.

## 1.67.2 (2026-11-24)

### Fixed

- At a large Windows text size, the dashboard shows its sidebar as icons and lets pages wrap, so nothing is cut off or scrolls sideways.

## 1.67.1 (2026-11-24)

### Fixed

- GHOST_POD no longer lets a nearby Bluetooth device set an impossible total distance on the pod or fill the log with its writes.

## 1.67.0 (2026-11-24)

### Changed

- GHOST_POD is back in System → Labs, so your watch can read the belt as a foot pod again. Its switches start off.
- WRIST_LINK and its watch data field are gone.

## 1.66.0 (2026-11-24)

### New

- Easy stop: DUMP on a manual walk can first slow the belt to the slowest speed over 20 s, then stop it, so stepping off at a desk is gentler.
- A second DUMP stops the belt at once, and setting a speed by hand during the slowdown keeps the walk going.
- Pause, walk-away, Lights out, a lost link and any stop at the treadmill stay immediate. The HUD shows EASY STOP with a countdown while the belt slows, and the saved walk includes the slowdown.
- Easy stop is off by default. Switch it on in System, Treadmill.

## 1.65.0 (2026-11-24)

### Fixed

- Fixed History losing walks after about a year: the totals and the calendar now count every saved walk, and Load older walks at the end of the list brings back earlier months, three at a time.

## 1.64.0 (2026-11-24)

### New

- Run any program at a length you pick, for example 25 min before a meeting: choose the length beside Run on the Programs page. The first choice runs the program as saved.
- WARM_UP and COOL_DOWN keep their minutes, and the steps between them stretch or shrink together to fill the rest. A COOL_DOWN that ends on heart rate still walks on until your pulse is down.
- A program that repeats runs once at the length you pick. A program with no end walks for that length.
- The saved program stays as it is, and the belt still starts only when you press Run.
- Each program offers lengths from 5 to 180 min. A program with several steps between WARM_UP and COOL_DOWN runs from a third to three times their minutes, with every step at least 1 min.

## 1.63.0 (2026-11-24)

### Changed

- Arrow keys now move between options in pick-one lists: the HUD page's display, idle and minify key lists, the History time frame, and the choice rows in System and the program editor. Home and End jump to the first and last option, and Tab stops on each list once.

### Fixed

- The dashboard and HUD stay responsive while the database is slow: saving and loading walks no longer holds up the treadmill link.
- Smoother dashboard and HUD, with less CPU used while walking: settings, programs and other rarely changing parts are only sent to the windows when they change, and a hidden window gets nothing until it shows.

## 1.62.0 (2026-11-24)

### Changed

- History rows keep the Strava upload and delete icons. Save for Strava, Preview TCX and ECHO are now text buttons in the expanded row, and every button has a matching label and tooltip.
- Bigger buttons and clearer text for a walking desk. The Live page's speed and incline presets are taller, the HUD's VEL and TILT buttons are 36 px, and small text is 12 px in a brighter grey.

### Fixed

- The save every few seconds during a walk no longer rereads all its heart rate readings, and a walk opened in History loads its samples without sorting them.

## 1.61.1 (2026-11-24)

### Fixed

- The dashboard and HUD redraw only the parts that changed while you walk, so the app uses less of the PC.

## 1.61.0 (2026-11-23)

### New

- Speed drift in System, off until you switch it on: on a long manual walk, the belt speed moves a little within a band you set (3.2 to 3.8 km/h to start), so your stride varies without touching the controls.
- Speed drift waits until the belt has run steadily inside the band for one interval (5 minutes to start, 2 to 30). Each change is at most 0.3 km/h, one deck step about every 10 seconds.
- Speed drift only adjusts a belt already running at a speed you set. It never starts, pauses or stops the belt, and uses only speeds the deck runs, none above STRIDE_FIT.
- Programs, pauses, calls and Neural flow take over from speed drift. A speed you set by hand, in the app or on the treadmill, ends speed drift until the next walk.
- The HUD shows a SPEED DRIFT line with the band while speed drift sets the speed, and no speed toast for each small change.

## 1.60.0 (2026-11-23)

### New

- Easy start: every belt start now begins at the slowest speed and eases up to the target over 30 s. Easy start covers GO, a program start, a resume after a pause, the step after a rest and a start at the treadmill that the app then sets a speed for.
- A pause, a stop or a speed set by hand during the ease takes over at once.
- Calibration runs start at their speed at once, so taps always time the belt at that speed.
- Easy start is on by default. Switch it off in System -> Treadmill.

## 1.59.0 (2026-11-23)

### New

- Strava title and description templates have a field for every walk stat: `{max_speed}`, `{max_incline}`, `{climb_m}`, `{avg_heart_rate}`, `{max_heart_rate}`, `{program}`, `{pc_walked}` and `{end_time}` join the fields you had.
- A field with no value for a walk, such as heart rate without a watch, drops out of the text with its label and one separator. A line left empty drops out too.
- System, Strava lists every template field with what it shows.
- Walks now save the program they ran, for the `{program}` field. Walks from before show no program.

## 1.58.0 (2026-11-23)

### New

- New Today strip on the History page: today from your first keyboard or mouse input to now, in 5-minute slots, marked as walking, at the PC or away. A long sit after lunch shows up at a glance. Days with no PC use have no strip, and an app restart or update keeps the morning.

## 1.57.0 (2026-11-23)

### New

- Typing by speed in System -> Labs, off until you switch it on: while you walk, the app saves how many keys you press each minute (never which keys) and shows, for each 0.5 km/h speed band over your last 20 walks, the minutes walked and the median key presses per minute. A speed shows once it has 5 minutes with typing, and minutes without a key press are left out. Switched off, nothing is counted or saved.

## 1.56.4 (2026-11-23)

### Fixed

- The program buttons in the HUD (HOLD, SKIP, END) now stay inside the panel at every Windows text size. END used to run past the edge at 225 %.

## 1.56.3 (2026-11-23)

### Fixed

- The HUD next-step line (NEXT // ...) wraps inside the program section at 200 and 225 % text size instead of running past its edge.

## 1.56.2 (2026-11-23)

### Fixed

- The Live page program card keeps its status line (for example INTERVAL 3/5 · step 6/11 · 02:08 left) on one line, so the step map keeps its rows.

## 1.56.1 (2026-11-23)

### Fixed

- A belt paused with the treadmill's own button now stays paused when the app raises the speed by itself in the same moment (Neural flow speeding back up, a call ending) or when a higher minimum speed is saved. GO, Engage or a speed set by hand resumes it.

## 1.56.0 (2026-11-23)

### New

- Neon Strider runs on macOS 13 or later as a menu bar app: the dashboard drops down from a menu bar icon that follows light and dark mode, the HUD floats over every Space and full-screen app, the shortcuts are ⌃⌥ plus a key, and the Strava login lives in the Keychain. There's no Mac download yet; it builds from source (docs/macos.md).

## 1.55.2 (2026-11-23)

### Fixed

- When Windows closes the treadmill link while it still reads as connected, Neon Strider now reconnects at once instead of writing into the dead link until the link goes silent for 10 s.

## 1.55.1 (2026-11-23)

### Changed

- GHOST_POD and its power switch are gone from System -> Labs. WRIST_LINK stays and now starts by its own switch.

## 1.55.0 (2026-11-22)

### New

- New WALKED stat (PC TIME WALKED): the share of today's PC time spent walking, as a percent and as time, for example 38 % and 2h 10m of 5h 40m.
- Pick WALKED on the HUD page. The Live page shows WALKED when a stat tile is free.
- Only time with keyboard or mouse use counts, so a day away from the PC has no figure. The count carries on through restarts and updates.

### Changed

- The belt buttons on Live and the HUD now say what they do in plain words under each codename: pause, resume, start and end walk.
- An empty Programs page now says there are no programs yet and offers New and ECHO on History.
- Programs on the dashboard and the HUD now say when the treadmill is not connected, with a Connect button.

### Fixed

- The app no longer gets stuck connecting or freezes its windows when Bluetooth stops answering after the PC wakes from sleep. Each Bluetooth step now gives up after a few seconds and the app tries again.
- When the treadmill stops sending its readings while the link still looks connected, the app now reconnects by itself after about 10 seconds. Reconnecting never starts the belt. A belt that is already moving carries on.
- The HUD can now only read the app state, send its own controls and set its click area. Only the dashboard can change settings, delete walks or talk to the treadmill directly.
- Connecting to Strava now checks that the browser sign-in belongs to the Connect you started and ignores any other link while it waits.
- The Live page's program card now fits the dashboard while a program waits for GO, with or without the step map.
- When Windows Credential Manager fails, the Strava login is no longer saved in the app database. The Strava section says the login could not be saved securely.
- Database backups no longer keep a copy of the Strava login. Older backups are cleaned at startup.
- Security fix in a library the app uses to read web addresses.

## 1.54.2 (2026-11-22)

### Changed

- Updates are now signed with a new, password-protected key. Install this version before the next one: later updates only verify with the new key, so a copy that skips this version needs one manual reinstall.

## 1.54.1 (2026-11-22)

### Fixed

- INSTALL on the HUD's update card opens the dashboard on the update notes again, and "What's new" stays open after an update.

## 1.54.0 (2026-11-22)

### New

- A COOL_DOWN step can end on heart rate: after its minutes the step walks on until your pulse holds at the target for 30 s.
- A step set to COOL_DOWN in the program editor gets a pulse target of 60 % of your max heart rate, the same for every cool-down. Untick the box to keep a cool-down timed.
- Change the pulse target per cool-down step, as a share of your max heart rate or in bpm.
- The seeded VO2 max now ends its cool-down on heart rate. A VO2 max you never edited gets the target and a new note, and programs you made or changed stay as they are.
- PULSE_RATE on the HUD and the Live page shows the target while the cool-down runs, and the program line reads `pulse to 114` while the step waits on the pulse.
- With no heart rate reading, the cool-down step ends on its minutes as before.

## 1.53.0 (2026-11-22)

### New

- STEP_MAP on the Live page lists every step of the running program, with the current step marked and finished steps dimmed, and charts speed and incline across the whole program with a yellow line at the current point of the program.
- STEP_MAP shows each step's kind, minutes, speed, incline and heart zone. A repeating program shows its cycle and the rest between cycles. A step with no end runs until END.
- STEP_MAP takes the place of the stats while a program runs. MAP on the program card switches between the two.
- The HUD shows the next step under the current one, e.g. `NEXT // REST 3/5 · 3 min · 3.5 km/h`.

## 1.52.0 (2026-11-22)

### New

- Program steps can have a kind: WARM_UP, WALK, INTERVAL, REST or COOL_DOWN. Pick one per step in the program editor.
- The HUD, the Live page and the tray menu show the running step's kind, counted within that kind, before the step number: `INTERVAL 3/5 · step 6/11`. Steps without a kind show as before.
- The example programs get kinds, so VO2 max and Interval walk show WARM_UP, INTERVAL, REST and COOL_DOWN as they run. A program you edited keeps its steps as they are.
- Changing only a step's kind keeps an example program's note, as a rename does.

## 1.51.0 (2026-11-22)

### New

- ECHO on a walk in History saves the walk as a new program named `ECHO // <date>`. Each steady stretch of speed and incline becomes one step, up to 12 steps, with the speeds in calibrated km/h.
- The ECHO program is only saved, never started. Open in Programs under the ECHO button goes straight to the editor, and the ECHO program runs from Programs like any other.
- A walk under 3 minutes, or one with no steady minute at one speed, gets a short message instead of a program.

## 1.50.4 (2026-11-22)

### Fixed

- The belt service reminder now sits in the Live page header, so the page no longer scrolls when the reminder shows.

## 1.50.3 (2026-11-22)

### Fixed

- The VEL and TILT steppers in the HUD now fit the panel at the largest Windows text sizes.

## 1.50.2 (2026-11-22)

### Fixed

- The HUD's STASIS and DUMP buttons no longer stick out past the VEL and TILT controls at larger Windows text sizes.

## 1.50.1 (2026-11-22)

### Fixed

- The HUD header no longer spills past its edge at a narrow width or a larger text size.

## 1.50.0 (2026-11-22)

### New

- STRIDE_FIT in System, Calibration: set the fastest speed your walking stride still fits the deck, by feel. Each treadmill keeps its own, and it stays off until you save one. USE CURRENT fills in the belt's speed.
- The program editor flags any step faster than STRIDE_FIT with one line under the step. The step's speed stays as you set it.
- The Live page speed slider marks STRIDE_FIT with a FIT tick. The slider still goes to the deck's top speed.
- The HUD shows an ABOVE STRIDE_FIT line while the belt runs faster than STRIDE_FIT. The line stays until the belt slows, with no toast.
- Heart rate zones respect STRIDE_FIT. When a zone needs more effort at STRIDE_FIT, the incline goes up instead of the speed, up to 2 % more and never past the deck's top level. Easing off, the speed comes down to STRIDE_FIT first, then the extra incline.
- FIT_TO_DECK on the Programs page: a seeded program you haven't edited, with steps faster than STRIDE_FIT, can run those steps at STRIDE_FIT with more incline. The new incline keeps about the same effort by the ACSM walking equation. The confirm dialog shows every change first and says when the deck's top incline costs effort. FIT_TO_DECK never starts the program.

## 1.49.1 (2026-11-22)

### Changed

- The old calibration panel under ADVANCED // POINT_EDITOR is gone, with its belt logo count and hand point editor. GROUND_TRUTH in System, Calibration is now the only way to calibrate.
- A point's row in GROUND_TRUTH shows the factor the app really uses when a stored one is outside the limits.
- The belt loop field starts empty for a treadmill with no measured loop, instead of filling in an old app-wide length.

## 1.49.0 (2026-11-22)

### New

- New WALL_CLOCK card on the History page shows which hours of the day you usually walk. Each hour lights up by how many of your last 14 desk days had a walk in that hour, so days away from the PC never dim the card.

## 1.48.2 (2026-11-21)

### Fixed

- The HUD fits its readouts at larger Windows text sizes: a long distance (up to 123.45 km) keeps every digit, with the unit moving under it when space is tight, and the running strip, program buttons, speed and tilt steppers and the neural flow line wrap instead of running off the panel.
- Neon Strider now checks for updates every hour, so new versions show up and install by themselves without pressing check.

## 1.48.1 (2026-11-21)

- Remove the unused ERGO HUD toast type; Add a feature lookup script and check it before building

## 1.48.0 (2026-11-21)

### Changed

- The "session saved" HUD toast now also shows the walk's average speed and today's total distance.

## 1.47.0 (2026-11-21)

### New

- Right-click the tray icon to run the treadmill without the HUD. The menu shows the belt's state and the walk's time, ENGAGE or STASIS, DUMP, speed and incline steps, the running program's GO or HOLD, SKIP and END, your saved programs under RUN PROGRAM, and Open dashboard, Show HUD or Hide HUD, and Quit. Items that can't do anything right now are greyed out. A left click still opens the dashboard.

### Fixed

- The speed slider on the Live page no longer pauses a moving belt. Its lowest setting is the slowest speed, and only Pause or Stop take the belt to 0.
- Speed down presses on a belt at its slowest speed keep it there instead of pausing it.
- The first speed up press on a still belt goes straight to the slowest speed, and the next press one step above it.

## 1.46.0 (2026-11-21)

### Changed

- Heart rate zone steps now wait 2 minutes of walking for your pulse to settle before they trim the speed, and wait again after a pause and GO. PULSE_RATE shows `ZONE // SETTLING` meanwhile.
- ZONE_TILT in System, Labs (off by default) lets a heart zone step trim the incline instead of the speed, or both, chosen per step in the program editor. Incline moves one deck level at a time, within 2 % of the step's incline.

## 1.45.0 (2026-11-21)

### New

- GROUND_TRUTH has START FRESH: the saved points go aside and the guided walk starts from none. RESTORE brings them back if you give up on the new walk, and KEEP NEW deletes the old set once the new walk is done.

### Changed

- Calibration points are kept per treadmill. Your current points stay with the treadmill saved in the app, and a second treadmill starts uncalibrated, so it gets the "Calibrate this treadmill" offer.

## 1.44.0 (2026-11-21)

### New

- The HUD page can switch the Alt + Insert minify hotkey off, or move it to Alt + Pause or Alt + Scroll Lock, so it stops clashing with other apps such as JetBrains IDEs.

## 1.43.3 (2026-11-21)

### Fixed

- Security updates to the network and database libraries.

## 1.43.2 (2026-11-21)

### Fixed

- Engage pressed just after a status poll no longer sends the treadmill a second start.
- A status code the app doesn't know no longer ends the walk mid-session or counts the same belt time twice. While the treadmill shows one, the app sends it no automatic start, resume or speed change.

## 1.43.1 (2026-11-21)

### Fixed

- Neon Strider is now built with a different linker, which removes a build warning. The app itself works the same.

## 1.43.0 (2026-11-21)

### New

- New program, Interval walk: a 5-minute warm-up, then five rounds of 3 brisk minutes at 6.0 km/h and 5 % and 3 easy minutes at 3.5 km/h, 35 minutes in all. It is easier than VO2 max and meant for most days of the week. Every step keeps the belt moving, so one press runs the whole walk.

### Changed

- Micro-break folds into Workday. Workday is 5 easy minutes every 30 by default. Set the walk length with the step minutes and the spacing with Repeat every, for example 2 minutes every 20.
- An unedited Micro-break that nothing uses is removed. A Micro-break still picked on the sit-too-long card, run last or running stays as Micro-break. Programs you edited stay as they are.
- The notes under Workday, Micro-break, Post-meal, Focus, Brisk and VO2 max are reworded to read more plainly. A program you edited keeps its note.

## 1.42.0 (2026-11-21)

### New

- PULSE_RATE shows a program step's heart rate zone on the HUD and the Live page: the range in bpm, and whether your pulse is under, in or over it.
- The minified HUD strip shows PULSE_RATE and its spark chart while a heart rate sensor is picked.

## 1.41.10 (2026-11-20)

### Changed

- GROUND_TRUTH's guided walk checks only speeds the treadmill runs. When the treadmill skips the halfway speed between two calibrated ones, the check moves to the nearest speed the treadmill runs and the walk says so.
- A GROUND_TRUTH check the treadmill ran at another speed shows that speed on its chip and its line, matching the note.

## 1.41.9 (2026-11-20)

### Changed

- The install confirmation is now one short sentence naming the update, with the details on a smaller line below.

## 1.41.8 (2026-11-20)

### Fixed

- Fixed history showing the wrong "Yesterday" label for an hour after a daylight-saving clock change.

## 1.41.7 (2026-11-20)

### Fixed

- A pause on the treadmill's own buttons now pauses the running program too, so GO picks the step up where it stopped.

## 1.41.6 (2026-11-20)

### Fixed

- Changing calibration points while the belt runs no longer changes its speed. The new calibration applies at your next speed change or program step.

## 1.41.5 (2026-11-20)

### Fixed

- The HUD and the eye-break cards now fit when Windows text size is larger.

## 1.41.4 (2026-11-20)

### Changed

- Speed toasts on the HUD no longer fire when a steady treadmill wobbles by 0.1 km/h; at some speeds they used to, at others not.
- Treadmill settings saved outside the ranges in System, Treadmill (speeds, top incline level, incline per level and offset) now load at the nearest end of the range, so the belt is never asked for more than 25 km/h.

## 1.41.3 (2026-11-20)

### Changed

- Shorter, clearer text across the dashboard: each setting has a one-line description, with the details in a second line under it.
- Messages from Strava, GHOST_POD, WRIST_LINK, heart rate and calibration now name what they talk about.

## 1.41.2 (2026-11-20)

### Fixed

- A speed down press at the slowest speed no longer leaves the next speed up press doing nothing.
- The log now says why a speed press did not reach the treadmill.

## 1.41.1 (2026-11-20)

### Changed

- GROUND_TRUTH asks for the fastest setting you'll walk at as the treadmill shows it, with a stepper that starts at the deck's top and offers only speeds it runs.

### Fixed

- GROUND_TRUTH's RUN now resumes a belt paused at the treadmill, even at the speed it paused at, and starts a stopped one.
- A calibration run the treadmill ran at another speed than RUN asked is saved at the speed it ran, and the guided walk moves its slowest or top speed there and says so.
- While a calibration run is open, its card with TAP and STOP sits at the top of the Calibration section and scrolls into view at each new phase.
- During a guided walk, the walk's RUN is the one button on; the point rows hide their own RUN and ADD RUN.

## 1.41.0 (2026-11-20)

### New

- GROUND_TRUTH is out of Labs and always in System, Calibration. It asks one question, the fastest you'll walk, then times the deck's slowest speed and that top speed, and checks the speed halfway between. A check more than 2 % off becomes a point of its own and each half is checked again. The summary names the speeds calibrated and the error left. Every speed waits for your RUN.
- A treadmill that connects with no calibration gets a "Calibrate this treadmill" card. SKIP is remembered for that treadmill.
- The first GAIT_SYNC stride at a speed now replaces the stride a belt run borrowed, and later strides average only with measured ones.
- Saving a point mid-run no longer nudges the belt off the run's speed.
- The target list and RUN ALL are under ADVANCED // TARGET_LIST, and the old point editor under ADVANCED // POINT_EDITOR.

## 1.40.0 (2026-11-20)

### New

- GROUND_TRUTH: after the belt is timed at a speed, GAIT_SYNC measures your stride. Tap each footstep, left and right, with TAP, Space or Alt+Space; it ends by itself once the steps agree, saves the stride for that speed with UNDO, and never moves the belt.

## 1.39.0 (2026-11-20)

### New

- Set your max heart rate in System, Heart rate; program heart zones are a percentage of it (190 bpm until you set one).
- The program editor can give any walking step a heart zone, typed as % of max or in bpm. The zone trims the step's speed by up to 1 km/h to hold your pulse and never starts the belt.
- VO2 max now holds each 4-minute climb at 85 to 95 % of your max heart rate while a heart rate sensor is reading; without one the climbs run their set speed as before. A VO2 max you have edited is left as it is.

## 1.38.0 (2026-11-20)

### New

- LABS // DECK_SWEEP can sweep incline levels too: Sweep incline levels steps a walking belt through every incline level DECK_PROFILE has not learned yet, up to your Highest incline level (or the treadmill's own top level once learned), then puts the incline back. It never starts or resumes the belt, and stopping the belt, changing the speed or incline, a press on the treadmill's remote or starting a program ends it.
- Stop sweep now puts the belt back where it was before the sweep: at the speed it started at after a speed sweep, at the incline it started at after an incline sweep.
- PULSE_RATE draws a spark chart of the last 10 minutes of heart rate under the bpm, on the HUD and the Live page. A heart rate zone step shows its range as a faint band behind the line.

## 1.37.0 (2026-11-20)

### Changed

- GROUND_TRUTH saves a measured point by itself, averaging it into the point at that speed. The result says so in one sentence and offers UNDO, which puts the point back as it was before the run, and TAP AGAIN. SAVE POINT, AVERAGE IN and Discard are gone.

## 1.36.0 (2026-11-20)

### Changed

- GROUND_TRUTH times the belt by tapping: tap TAP, Space, or Alt+Space from any window each time the mark on the belt passes, and the run ends by itself once the times agree. Missed or doubled taps are dropped, and the result says in plain words how far the deck's display is off.
- GROUND_TRUTH asks the belt loop's length once for each treadmill, with a short guide to measuring it. The loops-and-steps form is gone.

## 1.35.0 (2026-11-20)

### New

- During a GROUND_TRUTH run or sweep the dashboard stays open and on top, even when you click another window, so you can tap and watch it while walking. A LOCKED ON TOP marker shows while it holds, with UNPIN to let it go; it lets go by itself when the run ends, after 30 minutes, or when the app restarts.

## 1.34.1 (2026-11-20)

### Fixed

- WRIST_LINK: while it is on, the PC also sends a short Bluetooth beacon the BELT data field can find, and the field reads the foot pod's advertisement byte by byte. A dropped link no longer unpairs the PC on the watch.

## 1.34.0 (2026-11-20)

### New

- History: an opened walk saved with heart rate now draws it on the chart as a yellow line with its own BPM axis, with a gap where the watch had no reading.

## 1.33.0 (2026-11-20)

### New

- History CSV export now has average and maximum heart rate columns (bpm) at the end, empty for walks without a heart rate reading.

## 1.32.0 (2026-11-20)

### New

- LABS // DECK_SWEEP in System -> Diagnostics, off until you switch it on: one press steps a walking belt through every speed DECK_PROFILE has not learned yet, up to your Top speed, then back to your speed. It never starts or resumes the belt, and stopping the belt, changing the speed or starting a program ends it.

## 1.31.1 (2026-11-20)

### Fixed

- GHOST_POD keeps the watch's foot pod link when WRIST_LINK or the power switch is turned on or off. Before, either switch restarted the pod, and the watch lost the foot pod until it was reconnected by hand.
- The log names each GHOST_POD service with its UUID and says in words what Windows did with its advertisement. It also records every watch or phone that connects, subscribes or disconnects.
- A heart rate sensor that is not broadcasting yet, such as a Garmin watch outside an activity, now shows HEART_LINK // WAITING with what to do, instead of FAULT. It links by itself once the watch starts broadcasting. FAULT is kept for real errors such as Bluetooth being off.

## 1.31.0 (2026-11-20)

### New

- Programs can now hold a heart rate zone with a linked heart rate sensor: the belt speed is trimmed by 0.1 km/h at most every 20 s, up to 1 km/h either side of the step's speed, to keep your pulse in the zone. It only trims a belt that is already running and never starts it. Setting zones up comes in a later release.

## 1.30.0 (2026-11-20)

### New

- DECK_PROFILE learns incline levels too: it files the incline the deck echoes or refuses, keeps the incline stepper, program steps and settings to levels the deck takes, and shows what it learned in System -> Diagnostics.

## 1.29.0 (2026-11-20)

### New

- System -> Treadmill offers DECK_PROFILE's floor and ceiling in place of looser min and max speed settings (USE DECK LIMITS), and has a new Slowest speed field. A limit you tightened yourself stays as you set it.

## 1.28.0 (2026-11-20)

### New

- When the deck changes or refuses a speed or tilt you set on the Live page, the DECK_ADJUSTED or DECK_REFUSED note now shows under that control, as it does on the HUD.

### Changed

- DECK_PROFILE is now kept per treadmill: each deck's learned speeds are saved under its Bluetooth identity and switch with the connection, so a second treadmill no longer starts from the first one's speeds. The profile learned so far goes to the treadmill you connect first.

## 1.27.0 (2026-11-20)

### New

- Walks saved with heart rate now send it to Strava, in the automatic upload and in the file from "Save for Strava". Walks without heart rate upload as before.

## 1.26.0 (2026-11-20)

### New

- With a heart rate sensor linked (HEART_LINK), each walk now saves its heart rate every second. History shows the walk's average and maximum heart rate.

## 1.25.0 (2026-11-20)

### New

- Labs, GROUND_TRUTH: add a target speed with ADD_SPEED or remove one, so the list matches the speeds you walk at. The list is saved with your settings, and RUN ALL walks it. A saved speed outside the treadmill's range stays listed but is skipped.

## 1.24.0 (2026-11-20)

### New

- WRIST_LINK (Labs, off by default): the PC serves a second Bluetooth service next to GHOST_POD so a Connect IQ data field on the watch can read the belt state. This is the link test only; nothing the watch sends moves the belt yet.

## 1.23.0 (2026-11-20)

### New

- OCULAR_IMPLANT breaks now guide full blinks: close and hold, squeeze gently, open, 2 seconds each, 15 times in a 90-second break. The HUD card shows each step as `SHUTTER // CLOSE`, `SQUEEZE` and `OPEN`, and with Tones on each step has its own soft beep. The timing comes from a blinking-exercise trial; the sources are in docs/research.md.

## 1.22.0 (2026-11-20)

### New

- Heart rate (HEART_LINK): pick a Bluetooth heart rate sensor, such as a Garmin watch with Broadcast Heart Rate on, in System -> Heart rate. It is off until you pick one and runs apart from the treadmill link. Heart rate shows as a new stat, PULSE_RATE, on the HUD and dashboard. It is not saved with sessions or sent to Strava yet, and it never moves the belt.

## 1.21.0 (2026-11-20)

### New

- DECK_PROFILE: the app learns which speeds the treadmill runs from its replies while you walk. The HUD stepper, the Live slider, the program editor and the speed settings then keep to speeds the deck takes, and its real slowest and fastest speeds. System -> Diagnostics can forget what it learned.

## 1.20.0 (2026-11-20)

### Changed

- GROUND_TRUTH: ADD RUN times a saved speed again and averages the new run into the saved point, with every run weighing the same, and each row shows how many RUNS it holds. Editing a point by hand starts its count over at one.

## 1.19.0 (2026-11-20)

### New

- GROUND_TRUTH, the guided calibration, can now work from a step count alone for a belt with no mark to count: tick NO_MARK, enter your steps, and it sets the stride while the distance factor stays as it is.

## 1.18.0 (2026-11-20)

### New

- GHOST_POD can send running power to your watch (System -> Labs, GHOST_POD power, off by default). The PC also shows up as a Bluetooth power sensor, and the watts come from the same estimate as METABOLIC_BURN, so walking on an incline reads as more power. A paused belt sends 0 W. Your watch may only take running power from a Stryd: that's the first thing to try.

## 1.17.0 (2026-11-20)

### New

- OCULAR_IMPLANT eye breaks fit into a running program's rests (the rest between cycles, a 0 km/h step, or a wait for GO). A break due while a program walks waits for its next rest when that rest is near, and a short rest takes a break that is nearly due, so a walk is paused less often. Switch it under System -> Desk with "Take breaks at program rests" (on by default).
- Eye breaks also stop counting while the PC's display is off.

## 1.16.0 (2026-11-20)

### New

- Labs, GROUND_TRUTH: RUN ALL walks every calibration speed in turn with a progress strip, and each speed waits for your RUN. The run panel has its own STOP.

## 1.15.3 (2026-11-20)

### Fixed

- After a speed or incline change on the treadmill's remote or its own buttons, the HUD, shortcut and dashboard + and - now step from what the deck is running, and a press of one no longer puts the other back to the value from before the remote.

## 1.15.2 (2026-11-20)

### Fixed

- Calibration points outside the factor limits (0.2 to 3.0) are refused in the old wizard, the point editor and when saving, with the reason shown. A point stored outside the limits shows the value that is applied.

## 1.15.1 (2026-11-20)

### Fixed

- The HUD note after the deck refuses or changes a target now shows tilt in percent, like the TILT stat, and writes KM/H in capitals both times.

## 1.15.0 (2026-11-20)

### New

- The HUD now reads the treadmill's echo of each speed or incline you set. When the deck took something other than what was asked (it lifts speeds under its floor, say) or refused it, a short `DECK_ADJUSTED` or `DECK_REFUSED` note shows under the VEL and TILT controls for a few seconds, and the asked-versus-got values go to the log.

## 1.14.0 (2026-11-20)

### New

- OCULAR_IMPLANT breaks now pause the belt if you are walking (a running program pauses at its step). When the break is over the HUD shows OCULAR_IMPLANT // RECALIBRATED: RESUME starts you walking again, STAY STILL keeps the belt paused. It never restarts by itself. Turn off "Pause the belt for breaks" in System -> Desk to keep walking through them.

## 1.13.0 (2026-11-20)

### New

- Labs: a guided calibration wizard, GROUND_TRUTH, off until you switch it on in System, Diagnostics. It lists several speeds; RUN sets the belt to one, you count belt loops (and steps, for your stride) between COUNT and DONE, and the app works out that point. REPEAT re-times just one saved point, and stride (20 to 200 cm) and factor (0.2 to 3.0) ranges are wider.
- Labs: GHOST_POD, a switch (off by default) in System -> Labs that makes the PC a Bluetooth foot pod for your watch. It sends the belt speed, cadence and distance once a second, and 0 km/h while the belt is paused so the watch's Auto Pause can stop its timer. Pausing on the watch doesn't pause the belt yet.

## 1.12.0 (2026-11-20)

### New

- New DESK_SYNC card on the History page: "Walked on 9 of your last 10 desk days." A desk day is a day you used the PC, so days away from it never count against you. Days you walked before this update count as desk days.

## 1.11.0 (2026-11-20)

### New

- Eye breaks (off by default, under System -> Desk): after 20 minutes of screen use the HUD warns a minute ahead, then asks you to look into the distance for 90 seconds, with a blink tone every 10 seconds and a tone at the end. The belt is never touched. Both times and the tones can be changed.

### Fixed

- Calibration no longer saves a 0 km/h point when the belt has already stopped; it tells you to run it again.

## 1.10.0 (2026-11-20)

### New

- New *VO2 max* example program: a Norwegian 4x4 for the deck (warm-up, four 4-minute climbs at 6.0 km/h and 10 % with 3 easy minutes between, cool-down). It is added to your programs, and docs/research.md has the sources.

## 1.9.1 (2026-11-20)

### Fixed

- The slowest speed now follows your calibration: a speed set under the belt's real floor (e.g. 1.2 km/h when the deck's 0.6 runs that fast) runs at the floor instead of below it, and programs, the slider and the engage speed all use the same calibrated minimum.

## 1.9.0 (2026-11-20)

### New

- LIGHTS_OUT (System, Desk, off by default): when the PC's display turns off, the treadmill stops and any program ends, so the deck can go to sleep and its lights go out. Nothing starts again when the display comes back on.
- When an update is waiting, the pink dot now shows on the tray icon and on System's Updates tab as well as on the System page, and the tray tooltip ends in `UPDATE READY`. All three clear together when you install it or choose "Not now".

### Fixed

- While the treadmill is off, the app keeps retrying quickly (every 15 seconds) as long as you are using the PC, and slows down to every 2 minutes only once the PC has been idle for 5 minutes, so it no longer fills its log. Using the PC again, Connect, Retry now or scanning brings fast retries back.
- The HUD speed buttons no longer get stuck partway (around 3.8 km/h with some calibrations): every press now moves the belt one step, all the way up to your max speed and back down.

## 1.8.1 (2026-11-20)

### Changed

- The HUD nudge now says how long the belt has been idle (for example 32 MIN IDLE) instead of assuming you are seated, and its setting is called Idle nudge.

### Fixed

- INSTALL on the HUD's update card now reliably opens the dashboard on System -> Updates, instead of the window sometimes vanishing again before you could see it.

## 1.8.0 (2026-11-17)

### New

- Minify the HUD while you walk: the new button on its top row (or Alt + Insert) shrinks it to a strip with speed, time, distance, the program step, STASIS and DUMP. It stays that way, after a restart too, until you expand it again. Cards that need an answer still show.

## 1.7.0 (2026-11-17)

### New

- Two new example programs: Micro-break (2 minutes at 3.2 km/h every 20 minutes) and Brisk (30 minutes at 5.0 km/h). They are added after your own programs, unless you have deleted all of them or already have one with that name.

### Changed

- The example programs and the sit-too-long nudge now follow current research, with sources in docs/research.md.
- Post-meal walks at 5 % instead of 10 %, and Focus at 2.0 km/h on the flat instead of 2.5 km/h at 5 %. If you never edited them they change; an edited program is left alone.
- The sit-too-long nudge comes after 30 minutes instead of 60. If you never changed it, it moves to 30; a time you set yourself is kept.
- Each example program shows one sentence on why it is built that way. Renaming keeps it; changing the steps removes it.

## 1.6.1 (2026-11-17)

### Fixed

- The HUD now collapses to its strip when the treadmill is switched off while the app still shows the link as up, instead of staying expanded on a stale RUNNING status.

## 1.6.0 (2026-11-16)

### New

- **Updates install by themselves**: once the belt has been still with no program for 10 minutes and the PC has had no input for 5, Neon Strider installs a waiting update and reopens. It checks again right before installing, so it never closes mid-walk. Switch it off under System -> Updates.

### Changed

- Neural flow sensitivity follows realistic typing rates: Medium starts easing off at 90 keys a minute (steady writing) and reaches the slowest speed at 260 (an average typing burst). Light typing, about a key a second, no longer slows the belt.

### Fixed

- Neural flow: once you stop typing, the belt is back at full speed about 12 s after your last key, however fast you were typing.
- Neural flow: the slowest speed is reached again on small belts and floors (a 90% floor at 0.2 km/h steps stopped one step short).
- A program or speed started after a stop now reaches its speed, even when it is the same speed as last time; it used to stay at the treadmill's own start speed (1.2 km/h).

## 1.5.1 (2026-11-16)

### Fixed

- The HUD strip shows today's distance in full, even past 100 km, and the link status (such as `RELINK 12S`) is no longer cut off.

## 1.5.0 (2026-11-16)

### Changed

- The sit-too-long card on the HUD now leads with ENGAGE, which starts a plain walk just like the HUD's Engage button; your saved programs follow it. With the treadmill off, the card says to switch it on (a program you pick still waits for it, as before).
- The card has one way to hide it: SNOOZE 15 MIN, which brings it back in 15 minutes and keeps counting the time you've sat. LATER and DISMISS are gone.

## 1.4.3 (2026-11-15)

### Changed

- Sending raw commands from System -> Diagnostics now asks in the app's own confirm box instead of a plain Windows dialog.

### Fixed

- The command cycler in System -> Diagnostics now sends proper treadmill frames (with checksum), lets you pick which byte cycles, shows the exact bytes it will send, and no longer double-sends when auto-step starts.

## 1.4.2 (2026-11-15)

### Changed

- Engage on a treadmill that is off or asleep now says so straight away, instead of trying for 8 seconds. Switch it on, then press Engage; it never starts by itself when it wakes.
- The belt maintenance reminder is now every 200 km or 3 months, the figure on the treadmill's sticker (Jogwell's manual says 100 miles), and is shown and edited in km.
- If you never changed the distance interval it moves to 200 km; an interval you set yourself is kept.

### Fixed

- Dump no longer flashes "starting, running" while the belt slows down: the HUD shows SPINNING DOWN, then STOPPED.
- Engage, Dump and the end of a workout no longer send the treadmill extra start, stop or pause commands it was refusing.

## 1.4.1 (2026-11-15)

### New

- **Record treadmill traffic** (System, Diagnostics, TRAFFIC_TAP): saves every command sent to the treadmill and everything it sends back, with timestamps, to a file in the log folder. It only listens, is off each time the app starts, and stops by itself after 4 hours or 20 MB. These recordings will drive a treadmill simulator for testing.

### Fixed

- Neural flow now brings the belt back up when you type less, even if you still type a few keys now and then: it starts within about 20 s and reaches full speed about a minute after you stop, instead of waiting for 45 s of near silence.

## 1.3.2 (2026-11-15)

### Changed

- Updated the Rust libraries the app is built on to their newest compatible versions.
- This fixes 12 of 14 known security advisories in those libraries (OpenSSL, bytes, time and an XML parser). Two remain, in the HTTP library's h2 and in the bundled SQLite, until those libraries get a larger upgrade.

## 1.3.1 (2026-11-15)

### Fixed

- Today's total no longer jumps down when you stop a walk that ran past midnight. A walk now counts toward the day it started, so after midnight today's total leaves it out instead of counting it and then dropping it.
- When the treadmill goes to sleep with its screen off, the HUD no longer shows `STATE ?6` and the Live page no longer says the treadmill state is unknown. It shows as standby, like any stopped belt.

## 1.3.0 (2026-11-15)

### New

- **HUD during stasis**: when the belt is still, the HUD can shrink to a small strip (link
  state, today's total, expand and Engage) or hide until the belt moves again. Cards that need
  an answer (walk-away, update, maintenance, a program waiting for GO) still show. HUD -> When
  the belt is still; the default shows everything, as before.

## 1.2.2 (2026-11-15)

### Changed

- Updated the app's JavaScript libraries within their current major versions (React 19.3.1, Tailwind CSS 4.3.5, Framer Motion 12.43, Zustand 5.1), and the security audit of the libraries shipped in the app reports no known issues.

## 1.2.1 (2026-11-15)

### Fixed

- Lowering the speed to zero during a program now pauses the program, so RE-JACK resumes the step. Before, the belt started and stopped again a few seconds later.

## 1.2.0 (2026-11-15)

### New

- **Walk-away safety**: locking the PC pauses the belt. After 10 minutes (2 to 30) with no
  keyboard or mouse input, the HUD shows `WALK-AWAY // PAUSING IN 30s` with STAY, then pauses.
  It never resumes by itself: RESUME or END on the HUD. Not while an app uses the microphone.
  System -> Desk.
- **Live tray readout**: the tray tooltip shows speed, distance, today's total and the running
  program; the icon is lit while the belt runs and grey when the treadmill is offline.
- **Drag the HUD** by its NEON STRIDER logo. It snaps to screen edges and corners, moves to
  another monitor, and remembers the spot. Double-click the logo, or Reset on the HUD page, to
  send it back to its corner.

### Changed

- **Typing-aware pace (Neural flow)** reworked: counts key presses only (not the mouse or
  shortcuts), eases off gradually after 10 s of steady typing, recovers after about 45 s
  without typing, and changes speed at most every 15 s. Works on manual walks as well as
  programs. Two settings: Slowest speed (default 90%) and Sensitivity. Floors under 90% move to
  90%. The HUD shows `NEURAL_FLUIDITY // 94%` while it is easing off.
- The HUD finds its monitor by position and size as well as name, so it stays put when a driver
  update renames a display.

### Fixed

- Engage did nothing, silently, when the treadmill's screen was off. It now says so under the
  button after 8 seconds and stops re-sending the start. Unknown treadmill status codes are
  shown and logged instead of being treated as idle.

### Security

- npm security fixes within the current major versions: zod 4.6.7 (memory exhaustion on
  oversized input), vite 7.3.8, postcss 8.5.33, vitest and @vitest/ui 4.1.12, plus patched
  transitive packages. `npm audit --omit=dev` is clean; 7 moderate lint-only advisories remain
  in typescript-eslint's minimatch, which has no fixed 8.x release yet.

### New

- **Auto-update**: Neon Strider checks GitHub when it starts and once a day. System -> Updates
  shows the new version's release notes, including every version you skipped, with Install and
  Not now (Check now looks at once); the HUD shows `UPDATE READY // v1.3.0` once per version.
  Install downloads and verifies the signed update, then closes, installs and reopens by
  itself; "What's new" shows the notes once after the update.
- Installing an update never pauses or stops the belt. The treadmill keeps going while the app
  is closed for a few seconds (the HUD and shortcuts are unavailable then, so use the
  treadmill's own controls if needed); after the reconnect the walk carries on as the same
  session, and a running program carries on at the same step with its timer on time.
- The belt never starts by itself after a restart, reconnect or update: a program that finds
  the belt still comes back paused and waits for GO.
- GitHub releases now carry that version's notes from the changelog.
- The HUD's link label (RELINK, BT OFFLINE, LINK FAILED) is now a button while the treadmill is offline: click it to reconnect to your saved treadmill straight away instead of waiting for the next retry. It reads LINKING… while it works, and a failure shows right under it.
- With no treadmill saved yet, the same label opens the dashboard on its connect dialog, so you can pick one straight from the HUD.

### Changed

- Neon Strider is now open source under the MIT license, with a new README. Calibration now starts empty on new installs; existing calibration points are kept.
- A program never starts a still belt by itself. After each rest of a repeating program (and
  after a 0 km/h step), the next walk waits for you: the HUD shows
  `REST COMPLETE // PRESS GO` with the GO button lit, the dashboard's program card says the
  same, and one toast marks the moment. The step timer waits too, and the program stays ready
  until GO, SKIP or END. A belt that kept moving through the rest carries on as before.
- Engage (and Alt + Home) on a paused program is now its GO, instead of starting the belt at
  the slowest speed for a moment; the button reads GO. Like Engage, GO says so if the
  treadmill doesn't answer.
- A program waiting for GO survives the treadmill switching itself off and reconnecting.
- SKIP during a rest still starts the next walk straight away: that press is the go-ahead.
- A program waiting for GO, resting or paused is kept across an app restart for up to 4 hours
  (a walking one still for 10 minutes), so one left waiting over lunch is still there.
- The sit-too-long card stays back while a program waits for GO; the time still counts.
- Starting the belt with the treadmill's own buttons or remote while a program is paused or
  waiting for GO counts as GO: the program carries on with its step and sets the step's speed
  on the moving belt, instead of the app pausing the belt again. This works after a walk-away
  pause too (the same PC lock doesn't pause it again). During a rest it becomes a manual walk,
  as before, now also in the first seconds of the rest.
- When a start at the treadmill resumes a paused or waiting program, the HUD shows one toast,
  `DECK START // WORKDAY RESUMED` (with the program's name). GO in the app and a start at the
  treadmill during a rest stay as they were.

### Fixed

- When the PC's Bluetooth sees no devices at all, the app says so (turn Bluetooth off and on, or restart) instead of asking whether the treadmill is switched on.
- Ending a paused program never moves the belt; you press Engage when ready. END on a program
  that is paused, waiting for GO or on a 0 km/h step (and SKIP on its last step, and a program
  that finishes or rests on a still belt) leaves the belt still; Engage or RE-JACK then starts
  it at the speed and incline you had before the program. Ending a program while the belt is
  moving still goes straight back to your earlier speed.
- After a program ends on a still belt, the target speed on the HUD and the dashboard's Live
  page shows the speed Engage will start the belt at (say 3.5) instead of 0.0. Nothing moves
  until you press Engage; nudging the speed steps from that number and starts the belt, as
  setting a speed does on any still belt.
- After a program ends on a still belt, changing the tilt before you press Engage (a nudge,
  the slider or a tilt preset) sets the tilt Engage starts at, the one the HUD shows, and
  still moves nothing. Before, Engage went back to the tilt from before the program.
- A pause could turn into a start if the treadmill reported it had paused between the two packets of the pause command. The app now decides pause or start once per command.
- The System page no longer scrolls by itself while a background status (a Strava retry countdown, a failed update check) is showing.
- A tilt calibration change (incline multiplier or offset) now applies at once: the HUD, the dashboard, programs and the walk's recorded incline use it straight away instead of after the next reconnect. The treadmill's incline doesn't move when you change it; only the percentage shown for it does.

## 1.1.0 (2026-11-13)

### New

- **Weekly summary**: last week against the week before (distance, time, active days,
  sessions, calories), plus this week so far, with a HUD card you can dismiss.
- **Strava: indoor walks.** Every upload is marked as an indoor (trainer) walk.
- **Strava: shoes.** Pick a pair from your Strava profile (System → Strava); it goes on every
  upload. The list is cached and refreshes on connect or with Refresh.
- **Strava: mute from feed.** Hide every treadmill walk from your home feed (the default),
  only walks under a set number of minutes (default 20), or none.
- **Strava: title and description templates** with placeholders (`{distance_km}`,
  `{duration}`, `{avg_speed}`, `{avg_incline}`, `{calories}`, `{steps}`, `{walks}`, `{date}`,
  `{time}`), a live preview and Reset to default. The History upload and the TCX preview use
  them too. New default titles read `NEON STRIDER // 3.42 KM UPLINK`.
- **Strava: skip duplicates.** If another app already put the same walk on Strava (a walk, run
  or hike, or any trainer activity, starting within 5 minutes), nothing is uploaded and the
  walk is marked as on Strava.

- **Sit-too-long nudge**: after 60 minutes (15 to 240) of PC use without walking, a HUD card
  (`STASIS_ALERT`) with one-tap buttons for up to three programs, LATER (snooze 15 minutes)
  and DISMISS. If the treadmill is off, the program you pick is remembered and starts when it
  connects (within 15 minutes). Walking 2 minutes, or being away for 15, resets the count.
  Counts only the time of the last keyboard or mouse input. System → Desk.
- **Slow down on calls**: when an app starts using the microphone while the belt runs, it
  eases to a quiet speed (default 2.0 km/h; never speeds up) with a
  `CALL DETECTED // QUIET MODE` toast, and goes back 10 seconds after the call ends
  (`CALL ENDED // RESTORED`) unless you changed the speed. Works with running programs. System → Desk.
- **Lifetime odometer**: total distance and belt hours across every session, and the date
  tracking began, in System → Maintenance, plus an `ODO` HUD widget (`LIFETIME_ODOMETER`).
- **Maintenance by belt hours**: count the service interval in belt hours (default 50) instead
  of distance. Distance (Jogwell's 100 miles) stays the default.

- **Link and Strava status you can see.** The treadmill link shows what it is doing: SCANNING,
  LINKING 2/3, RECONNECT 12s (with Retry now), NO DATA (linked but the deck sent nothing for
  10 s: "Treadmill asleep?"), BT OFF, LINK FAILED, with the last error in the tooltip. The
  connect dialog shows scanning, "No treadmills found", "Bluetooth is off" and a per-device
  error with Retry. The HUD header reads `RELINK 12S`, `NO SIGNAL`, `BT OFFLINE`,
  `LINK FAILED`. Strava shows its step (Preparing, Sending, Strava is processing, Adding
  shoes), "Waiting for you to approve in the browser (4:12 left)" with Cancel, the 15-minute
  back-off countdown with Retry now, and a status pill in the section header. History rows
  spin while uploading and show why a failed upload failed.
- **Errors appear next to the button that caused them.** Buttons show a working state at once
  and put the result (or the failure) on a line under themselves: Strava Connect, Sync now,
  Refresh shoes, template save, History upload, the connect dialog, Live Retry now, Engage and
  Dump, and the maintenance fields. Rejected HUD commands show a short `SYS // ...` line inside
  the card that holds the button. Anything else that is rejected raises a toast instead of
  failing silently. Background Strava failures also raise a toast.
- **Strava errors in plain words.** Strava's error replies are turned into one sentence
  (never raw JSON), with what to do: reconnect, check your internet, wait for the rate limit.
  An inactive API application (Strava now requires a subscription on the account that owns
  it) pauses auto-sync instead of retrying every 15 minutes, and offers Open Strava API
  settings.
- **Save for Strava**: no API needed. In History (per walk) and System → Strava (latest walk)
  it writes the walk's TCX file, with your title and description templates, to
  `Downloads\Neon Strider\<date> <title>.tcx`, opens strava.com/upload/select and shows the
  file in Explorer. The walk is marked as saved, with Mark as on Strava once you have uploaded it.
  Works with no account connected.

### Changed

- Strava now asks for two more permissions (`activity:read`, `profile:read_all`) for the
  duplicate check and the shoe list. Existing connections keep uploading and muting, but show a
  notice until you disconnect and connect again.

## 1.0.0 (2026-11-13)

The first release. Compared with the 0.1 prototype, almost everything was rebuilt.

### New

- **HUD overlay** rebuilt: one legible panel (no text under 11 px) in any screen corner and on
  any monitor, with live stats, start/pause/stop, speed and tilt steppers, and program buttons.
  Clicks pass through everywhere except the panel.
- **Dashboard** with five pages (Live, Programs, History, HUD, System) replacing the old
  three-column layout, settings modal and separate archive window. It reopens where you left
  it, and the Live page fits without scrolling.
- **Saved programs**: named routines (seeded with Post-meal, Workday and Focus) that start
  immediately, pause, skip and end, and put the treadmill back the way it was when they
  finish. Programs survive an app restart.
- **Background Strava sync** with token refresh, merged walks, an optional daily rollup and a
  manual upload button. Credentials live in Windows Credential Manager.
- **Belt maintenance reminder** on Jogwell's schedule (every 3 months or 100 miles,
  editable), shown on the HUD until you mark the belt serviced.
- **Calories** from the ACSM walking equation using your body weight, speed and incline.
- **Pin to HUD** from any stat on the Live page.
- **History**: year calendar, inline speed/incline replay, CSV export.
- **Start with Windows** (optional), single instance, per-user installer (no admin).
- **Logs** in a rotating file (System → Diagnostics → Open log folder).
- **Daily database backups** (newest 14 kept) and a copy before any database upgrade.
- New app and tray icon.

### Fixed

- Auto-reconnect never ran after a dropped Bluetooth link.
- Pressing DUMP re-sent the stop command forever and starved status polling.
- Programs and automation ticked twice, so timed steps ran short.
- Resuming at the same speed after a pause didn't restart the belt.
- Strava uploads were a single point (sample timestamps were zeroed), auto-sync never fired,
  and logins expired after 6 hours.
- Session averages were saved as 0 or a single reading; existing sessions are repaired once.
- Incline was recorded as a hardware level but read as a percentage.
- A walk started from the treadmill's own buttons could be attached to an older session.
- Global shortcuts were applied twice while the dashboard was open.
- The dashboard closed on blur even when pinned.
- The HUD panel could be pushed off-screen by a running program.

### Changed

- Rust now owns all app state; the windows are views of one snapshot and send typed commands.
- Neural flow counts activity only while a program runs with it enabled, whether or not the
  dashboard is open. It never records which keys are pressed.
- The webview runs under a strict content security policy, and each window gets only the
  permissions it uses.
