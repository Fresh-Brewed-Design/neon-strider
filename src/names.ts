// One name per thing: each codename's plain meaning, shown as the small grey
// line under it (Live tiles, cards, the HUD page's widget rows) and after it in
// System labels ("OCULAR_IMPLANT: Eye break"). The names and the plain words
// are Fresh Brewed Design's (issue #392); add a codename here before giving it
// a plain line anywhere.

export const PLAIN = {
  VELOCITY: "belt speed",
  TILT: "incline",
  ALTITUDE_GAIN: "metres climbed",
  DECK_CYCLES: "walk time",
  DISPLACEMENT: "walk distance",
  DAILY_TOTAL: "distance today",
  LOCOMOTION_INC: "step count",
  METABOLIC_BURN: "calories burned",
  NEURAL_FLUIDITY: "pace while typing",
  LIFETIME_ODOMETER: "all-time distance",
  PULSE_RATE: "heart rate",
  GAIT_TEMPO: "steps per minute",
  "DESK TIME WALKED": "PC time spent walking",
  OCULAR_IMPLANT: "eye break",
  DESK_SYNC: "desk days walked",
  WALL_CLOCK: "walks by hour",
  WEEK_SHAPE: "km by weekday",
  GEAR_SPREAD: "time at each belt speed",
  ZONE_LEDGER: "time in each zone of max heart rate",
  SECTOR_TIMES: "time for each kilometre",
  GROUND_TRUTH: "belt calibration",
  HARDWARE_LINK: "connect treadmill",
  HEART_LINK: "heart sensor",
  STRIDE_FIT: "stride limit",
  BELT_LOOP: "belt length",
  POINTS_ASIDE: "old points kept",
  GAIT_SYNC: "stride timing",
  TARGET_LIST: "advanced speed list",
  DECK_PROFILE: "learned speeds and levels",
  DECK_GAIT: "learned stride",
  ATROPHY_WARNING: "sit-too-long reminder",
  DEADMAN_SWITCH: "empty-belt stop",
  FOOTFALL: "steps count as input",
  DAILY_QUOTA: "daily km target",
  MARK_STOP: "stop at a distance",
  NO_CARRIER: "treadmill offline",
  "NO SIGNAL": "no data from your treadmill",
  DAILY_UPLINK: "one Strava activity per day",
  LIGHTS_OUT: "display-off stop",
  WHEEL_JOG: "mouse wheel sets speed and incline",
} as const;

export type Codename = keyof typeof PLAIN;

/** A System label: "OCULAR_IMPLANT: Eye break". */
export function systemLabel(codename: Codename): string {
  const plain = PLAIN[codename];
  return `${codename}: ${plain.charAt(0).toUpperCase()}${plain.slice(1)}`;
}
