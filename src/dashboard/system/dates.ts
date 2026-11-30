// Dates and times as the System page shows them (style rules 16 and 17):
// "Fri, Nov 27", with the year only outside the current year, and "1:15 PM".

/** "Fri, Nov 27", or "Fri, Nov 27, 2025" outside the current year. */
export function dayText(ms: number, nowMs: number = Date.now()): string {
  const sameYear = new Date(ms).getFullYear() === new Date(nowMs).getFullYear();
  return new Date(ms).toLocaleDateString([], {
    weekday: "short",
    month: "short",
    day: "numeric",
    ...(sameYear ? {} : { year: "numeric" }),
  });
}

/** "1:15 PM": no seconds. */
export function timeText(ms: number): string {
  return new Date(ms).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
}

/** "Fri, Nov 27, 1:15 PM". */
export function dayTimeText(ms: number, nowMs: number = Date.now()): string {
  return `${dayText(ms, nowMs)}, ${timeText(ms)}`;
}
