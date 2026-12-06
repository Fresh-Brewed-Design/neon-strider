# FitShow Protocol Specification (Reverse Engineered)

This protocol was derived from hardware testing. The implementation is in `src-tauri/neon-core/src/protocol.rs` (packet encoding and decoding) and `src-tauri/neon-core/src/link.rs` (the treadmill link state).

## Packet Structure
- **Header**: `0x02`
- **Tail**: `0x03`
- **Checksum**: XOR of all bytes from index 1 (inclusive) to Tail (exclusive).
- **Total Length**: 15 bytes for control, variable for status polls.

## Command Subtypes (Byte 1)
- `0x51` (`CMD_STATUS`): Polling / Status. The PC sends the request (`status_request`); the machine answers with a telemetry frame (`parse_status`).
- `0x53` (`CMD_CONTROL`): Control (PC -> Machine), built by `control_packet`.

## Telemetry Payload (0x51 Response)
| Byte Index | Field | Unit | Logic |
|------------|-------|------|-------|
| 3 | Raw Speed | 0.1 km/h | `val / 10.0` |
| 4 | Incline | Level | `val` |
| 5,6 | Time | seconds | `(L) | (H << 8)` |
| 7,8 | Distance | meters | `(L) | (H << 8)` |
| 9,10 | Calories | 0.1 kcal | `((L) | (H << 8)) / 10.0` |
| 11,12 | Steps | Count | `(L) | (H << 8)` |

### The step counter (bytes 11 and 12)
From traffic recordings of the Jogwell Ares 11 Elite (2026-11-15 to
2026-11-28). The app reads it in `src-tauri/neon-core/src/footfall.rs`.

- **A footfall sensor.** The counter counts feet landing on the deck, not
  belt travel: it stops dead with nobody on the belt (flat for 26 to 88 s
  while frames keep arriving) and starts again with the first step.
- **A running total for the workout.** It starts at 0 with each start and
  wraps at 65535. A short frame (idle, countdown, standby) carries no
  counter and decodes as 0.
- **Step countdown at the deck.** With a step target set on the deck (1000
  in the test) the counter still climbs from 0, and the deck stops the belt
  by itself when the counter reaches the target, the same way as a normal
  stop: status 4 with the speed winding down, then 1, then 0. Nothing over
  Bluetooth marks the mode or the target, and the app sends nothing. To the
  app it is a stop at the treadmill.
- **Resets.** The counter dropped to 0 in the middle of running three times
  (45 to 0, 23 to 0, 438 to 0). A deck switched off and on during a walk
  loses its count too. So a walk's count is the sum of the counter's
  increases, never its last value minus its first. A fall, or a jump of
  more than 5 between two frames (`footfall::RESET_JUMP`), is a reset: it
  adds nothing, and counting carries on from the new value. The most seen
  in one frame was +3, after 2.4 s of silence.
- **Double steps.** Some heel-toe strikes count twice. They come
  irregularly, not as a steady offset, and show as two counts in one frame
  or in frames next to each other. Delayed frames don't explain them: the
  frame before such a pair arrived on time.
- **Gaps between steps.** Across the five recordings (about 3,500 steps at
  0.6 to 2.5 km/h on the deck, polled every 50 to 780 ms), the longest time
  between two frames that each showed a new step was 2.4 s while walking,
  2.3 s in the first seconds after a start at 0.7 km/h, and never over 3 s.
  The footfall safety stop (`footfall_stop::STEP_SILENCE`, 3 s) rests on
  that: 3 s with no new step on a belt someone stepped onto means nobody is
  on it.

The app drops a double with a too-close rule (`footfall::DOUBLE_STEP_GAP`,
0.3 s): a count that cannot have come 0.3 s after the step before it. A
frame only says its counts came since the frame before, so each count is
placed in the middle of that time, and a frame with several counts keeps as
many as fit 0.3 s apart. What settled 0.3 s:

| Recording | Counts | Dropped at 0.25 s | 0.3 s | 0.35 s | 0.4 s |
|---|---|---|---|---|---|
| 9 min at 1.0 km/h (deck), 150 ms poll | 796 (87.2/min) | 57 | 63 (7.9 %) | 86 | 122 |
| 3 x 10 min at 1.9 and 2.0 km/h (deck), 600 ms poll | 2,745 | 0 | 0 | 0 | 4 |
| 33 s at 2.5 km/h (deck), 50 ms poll, frames bunched | 55 (101/min) | 1 | 1 | 4 | 4 |

- At the slow walk the drops level off between 0.25 and 0.3 s (57 and 63),
  then climb steadily: past 0.3 s the rule takes real steps. With 63 dropped
  the walk reads 80.3 steps a minute.
- At 1.9 to 2.5 km/h on the deck the raw count is within 4 % of the cadence
  from tapped strides (GAIT_SYNC), so nearly every count there is a real
  step, about 0.6 s apart. 0.3 s leaves them alone; 0.35 s drops 7 % of
  the fastest walk.
- Frame arrival times alone are not enough. At the 50 ms poll frames arrive
  in bunches (a late frame, then the next 0 to 250 ms after it), and judging
  by arrival drops 4 of the 55 counts at 0.3 s where mid-frame times drop 1.
- At the 600 ms poll a frame is longer than 0.3 s and often carries two
  real steps, so no double can be told there. The rule needs the faster
  poll.

### Cadence over steady walking (DECK_GAIT)

DECK_GAIT (`src-tauri/neon-core/src/calibration/learned.rs`, #470) compares the
deck's cadence, doubles dropped, with the calibration's over steady walking
at one deck speed. From the same recordings:

- **Settling.** Just after a start the cadence runs high: on a 2.0 km/h
  deck walk, 30 s windows from 10 s in read 116, 100, 96, then 90 to 92 steps
  a minute; a 2-minute window from 10 s read 100.5 against 91 later, one
  from 70 s read 92.5. So a stretch counts from 60 s after the speed was
  reached (`SETTLE`).
- **Noise in a walk.** 2-minute windows of one steady walk move by 3 to
  10 % (76 to 83.5 at 1.0 km/h on the deck, 90 to 95 at 2.0). One walk
  alone never decides.
- **Walk to walk.** Whole walks at one deck speed on different days read
  92.8 and 94.7 steps a minute (2 % apart); two stretches of one walk 88.9
  and 89.1. Two walks must agree within 5 % (`AGREE_PCT`).
- **Slow strides.** 1.0 km/h on the deck (0.93 real) reads 79 to 83 steps
  a minute, strides of 18.7 to 19.6 cm, so the stride floor is 15 cm.

## Control Subtypes (Byte 2 of 0x53)
These are the variants of `protocol::Control`.
- `0x01` (`Ready`): Ready to Start
- `0x02` (`Target`): Target Control (Speed = idx 3, Incline = idx 4)
- `0x09` (`Start`): Start/Resume
- `0x0A` (`Pause`): Pause
- `0x03` (`Stop`): Stop

## Status Byte (Byte 2 of 0x51)
From traffic recordings of the Jogwell Ares 11 Elite (`MachineStatus` in brackets):

| Byte | Meaning | Engine |
|------|---------|--------|
| `0` | Stopped, idle. Short frame `02 51 00 51 03`. | Stopped |
| `1` | Workout ended: belt still, totals still shown, for about 3 s, then `0`. Seen after a stop and when a pause ends. | Stopped (the session is saved here) |
| `2` | Countdown after a start or resume. Short frames `02 51 02 <n>`, n = 3, 2, 1, about a second apart, then `3`. | Starting |
| `3` | Running. | Running |
| `4` | Stopping: the belt winds down after a stop (speed falling to 0), then `1`. | Stopping |
| `6` | Standby: screen off, or switched off with the remote. Frame `02 51 06 02`. The deck stays connected and keeps answering polls. | Stopped |
| `10` | Paused. The belt winds down in this status too (speed falling to 0). | Paused |

Recorded sequences: Engage `0, 2, 2, 2, 3`; pause `3, 10`; resume `10, 2, 2, 2, 3`;
stop `3, 4, 4, 4, 4, 1, 0`; a pause that ends (the deck's timeout or a stop at the
treadmill) `10, 1, 0`.

The deck answers READY (`02 53 01`) with `02 53 01 03` and starts its countdown;
the Start sent after it is refused. While counting down (`2`) or stopping (`4`)
it refuses a second READY, Start, Stop or Pause, so the app sends nothing but
polls then.

A refused control packet is answered with the nack `02 53 53 03`. Accepted ones
are echoed (`02 53 03 50 03` for a Stop, `02 53 02 <speed> <incline> ...` for a
target). In standby (`6`) the deck nacks every READY and Start: the app can't
wake it, so Engage (or GO, a program, a speed set by hand) sends nothing and
says the treadmill is off or asleep at once. Once it wakes (`6` to `0`) nothing
starts by itself; the user presses Engage again.

Anything else is unknown, `5` and `7` included (see the names below): the
engine keeps the last known status, so a walk carries on as one session and
nothing starts a new one on a guess (`OrchestratorState::take_status`). While
the byte lasts the app sends nothing automatic (no start, resume, pause or
target), only polls and a Pause or Stop the user asks for. The raw value is
kept, each new one is logged once (`Unknown deck status byte N`), and the app
shows "Treadmill state unknown (code N)".

## Capturing the standby state
Answered for the Jogwell Ares 11 Elite: when it goes to sleep (screen off) the
deck stays connected, keeps sending status frames, and reports byte `6`. The
log showed `deck status byte 6 (UNKNOWN), was 0` about 14 minutes after a stop,
and `deck status byte 6 (UNKNOWN), was none` on connecting to a sleeping deck.
It never appears during a walk. `status_from_byte` now maps `6` to stopped, so
the app no longer reports an unknown state while the deck sleeps.

A Stop sent to a still deck (byte `0`) puts it to sleep straight away: on
2026-11-29 at 05:56:40 Lights out sent one and the deck reported `6` a second
later. A Stop to a paused belt only stopped it (`10`, `1`, `0`), and the deck
stayed at `0`. Lights out (`snapshot/lights_out.rs`) relies on this: once the
belt is still it sends one more Stop. The deck did not always sleep by itself
14 minutes after a stop either: once it took 36 minutes, and after a
reconnect it stayed at `0` for an hour.

Another deck may use a different byte. To check what yours sends:

1. Let the deck's screen turn off while Neon Strider is connected.
2. Press Engage. After about 8 s the app says the treadmill didn't respond.
3. Open the log: System, Diagnostics, **Open log folder**
   (`%LOCALAPPDATA%\com.freshbreweddesign.neonstrider\logs\neon-strider.log`).
4. Look for these lines around that time:
   - `deck status byte N (...)`: logged whenever the byte changes, including
     `(UNKNOWN)` values, with the previous value.
   - `no status frames for N s` / `status frames arriving again`: whether
     frames stop while the screen is off. After 10 s of silence the app also
     drops the link and reconnects (`No status frames for N s on a link that
     reads as up`), which sends the deck nothing. A write Windows refuses
     because it closed the link (`HRESULT(0x80000013)`, "The object has been
     closed.") drops it at once the same way (`Windows closed the treadmill
     link; dropping it to reconnect.`).
   - `Engage: no answer from the deck in 8 s`: the status, unknown code and
     time since the last frame when Engage gave up.

If a deck's screen-off state has a byte other than `6`, add it to
`status_from_byte` in `protocol.rs`.

## What the deck answers in standby
From a command cycler run on the Jogwell Ares 11 Elite in standby (`6`,
2026-11-15):

- All 256 control bytes `53 XX` got the bare echo `02 53 53 03`, the answer
  the deck gives to any command it does not handle.
- All 256 command bytes `XX 00` left the deck in standby (`02 51 06 02`).
- Handled in standby: `51` (status), `50 00` (device info, answered
  `02 50 00 30 00 f5 01 94 03`) and `60 00` (answered with its argument;
  its meaning is unknown).

## Names from qdomyos-zwift
The open-source qdomyos-zwift project publishes names for the FitShow status
byte and command families. They are recorded here as names only; no code is
taken from it.

| Status byte | Name there | In this app |
|-------------|------------|-------------|
| `0` | normal | Stopped |
| `1` | end | Stopped (workout ended) |
| `2` | start | Starting (countdown) |
| `3` | running | Running |
| `4` | stop | Stopping |
| `5` | error | unknown, not handled |
| `6` | safety | Stopped (standby on this deck) |
| `7` | study | unknown, not handled |
| `10` | paused | Paused |

Command families (byte 1): `0x50` to `0x54`. This app sends `0x51` (status)
and `0x53` (control); `0x50` is the device info the deck answers in standby.

Bytes `5` and `7` are still unhandled: the engine keeps the last known status
while one lasts (see "Status Byte").

## Traffic recordings
System, Diagnostics, Show diagnostics, **TRAFFIC_TAP: Record treadmill traffic**
writes every packet sent to the treadmill and every notification it sends
back (`src-tauri/src/traffic.rs`, over neon-core's `traffic.rs`; the phone's
System has the same recorder, writing to
`Android/data/com.freshbreweddesign.neonstrider/files/traffic/`). Recordings go in
`%LOCALAPPDATA%\com.freshbreweddesign.neonstrider\logs\traffic\`, one file per
recording named after the local start time
(`traffic-2026-11-15_09-30-12.jsonl`). The switch is off at every start, and a
recording stops by itself after 4 hours or 20 MB (a walk makes about 2 MB an
hour at the old 600 ms poll, about 5 MB at the 150 ms poll of a moving belt).

### Poll rate
The poll interval is the app's choice, not a limit of BLE. While the belt
moves the app polls every 150 ms (`engine::POLL_EVERY`), the fastest rate the
deck keeps up with, so step counts arrive often and steadily for the footfall
rules (a safety stop 3 s after the steps stop, a too-close double step). A
still belt is polled every 600 ms (`engine::POLL_STILL`). **POLL_RATE: Status
poll interval**, under TRAFFIC_TAP, picks 150, 100, 50, 300 or 600 ms
(`engine::POLL_CHOICES_MS`) for a recording. It is not saved: every launch
starts at 150 ms.

Recordings of the Jogwell Ares 11 Elite (poll settings compared):

| Poll setting | Polls actually sent every | Polls answered | Frames/s | Frame gap, median / 90th % |
|---|---|---|---|---|
| 600 ms (about 780 ms in older builds) | 780 ms | 96 % | 1.3 | 780 / 850 ms |
| 150 ms | 185 ms | 95 % | 4.3 | 180 / 420 ms |
| 50 ms | 61-92 ms | 44-77 % | 3.4-7.3 | 120-190 / up to 660 ms |

At 150 ms over a 10-minute walk every minute answered 93-96 % of polls and the
longest silence while running was 0.67 s. At 50 ms the deck drops a quarter to
half of its replies and the frames that do arrive bunch up.

- The picked rate applies only while the belt moves: running, counting down,
  or still winding down after a pause or stop
  (`OrchestratorState::poll_interval`). A still belt is polled every 600 ms
  whatever is picked.
- Commands keep `COMMAND_GAP` (150 ms) from each other at every rate. Under
  it, a poll may follow any write by the poll interval, and a command may
  follow a poll by as much; a poll waits the full gap after a command.
  A command that is due goes before a poll that is due, so polls never hold
  a command back.
- 50 ms is a poll on every tick of the protocol worker. The one timed
  recording had the deck answer a poll about 55 ms after it, so 50 ms shows
  whether its replies keep up (frames that stop, nacks, a dropped link).
- **ADD POLL_TEST** saves a five-minute program to Programs (once; it never
  starts by itself): a minute each at 2, 3 and 4 km/h, held to the deck's
  range and STRIDE_FIT, a minute at 0 km/h (the program pauses the belt),
  then 3 km/h, which waits for GO. When it ends the belt is paused again;
  press DUMP. Run it with TRAFFIC_TAP on at 50 ms: every target should be
  echoed, and the deck should report the pause, the countdown after GO, and
  the stop. The sim runs the same program (`poll_test_runs_at_the_fastest_poll_rate`).
- A recording grows about 5 MB an hour of walking at 150 ms (the default) and
  about 14 MB at 50 ms, so the 20 MB limit ends one after about an hour and a half of
  walking at 50 ms.

What the deck keeps up with, from the recordings:

| Poll setting | Polls actually sent every | Polls answered | Frames/s | Frame gap, median / 90th % |
|---|---|---|---|---|
| 600 ms (about 780 ms in older builds) | 780 ms | 96 % | 1.3 | 780 / 850 ms |
| 150 ms | 185 ms | 95 % | 4.3 | 180 / 420 ms |
| 50 ms | 61-92 ms | 44-77 % | 3.4-7.3 | 120-190 / up to 660 ms |

At 150 ms over a 10-minute walk every minute answered 93 to 96 % of polls,
and the longest silence while running was 0.67 s. At 50 ms the deck drops a
quarter to half of its replies, and the frames that do arrive bunch up. So
150 ms is the fastest rate the deck keeps up with.

The step count (bytes 11 and 12) is a running total, so the poll rate never
loses steps; it only sets how closely they are timed, which the rule for
double steps needs ("The step counter"). Record at the default 150 ms to see
how often the deck itself updates a reading, and at 50 ms to see how a deck
that cannot keep up behaves (frames that stop, nacks, a dropped link).

The file is JSON Lines (format 2), one object per line, `type` first:

```
{"type":"header","format":2,"app_version":"1.3.2","started_ms":1763195412000,"started_local":"2026-11-15T09:30:12+01:00","poll_ms":600}
{"type":"tx","t_ms":600,"at_ms":1763195412600,"kind":"POLL_STATUS","hex":"02515103"}
{"type":"rx","t_ms":655,"at_ms":1763195412655,"uuid":"0000fff1-0000-1000-8000-00805f9b34fb","hex":"0251031e000c0100400005003a000003"}
{"type":"poll","t_ms":42100,"at_ms":1763195454100,"every_ms":150}
{"type":"end","t_ms":3600000,"at_ms":1763199012000,"reason":"stopped","packets":11873}
```

- `t_ms`: milliseconds since the recording started (monotonic, for timings);
  `at_ms`: wall clock, epoch ms.
- `header`: `poll_ms` is the poll interval when the recording started.
  Format 1 files have none; they polled every 600 ms.
- `poll`: POLL_RATE changed during the recording; polls from here on come
  every `every_ms`. Not counted as a packet.
- `tx`: a packet written to the treadmill, logged once the write succeeded
  (failed writes are not in the file). `kind` is the engine's `PacketKind`
  label (`POLL_STATUS`, `CONTROL_SET`, `HANDSHAKE_START`, ...) or `RAW` for
  the command cycler. Polls are included.
- `rx`: every notification, whatever its characteristic (`uuid`), including
  frames the app could not decode.
- `hex`: the raw bytes, lowercase, no separators.
- `end`: `reason` is `stopped` (switched off), `duration_limit` or
  `size_limit`. A file without it ends where the app quit.

`traffic::TrafficLine` (serde) reads and writes these lines.
