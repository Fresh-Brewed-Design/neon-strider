import { useEffect, useState } from "react";

/** How often the local date is looked at again: a timer to midnight would miss a sleep or a clock change. */
export const LOCAL_DATE_CHECK_MS = 30_000;

/** `2026-12-05`: the local calendar date of `now`. */
export function localDate(now: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`;
}

/** The local calendar date, changing when it changes (midnight, a wake from sleep, a new time zone). */
export function useLocalDate(): string {
  const [date, setDate] = useState(() => localDate(new Date()));
  useEffect(() => {
    const id = setInterval(() => setDate(localDate(new Date())), LOCAL_DATE_CHECK_MS);
    return () => clearInterval(id);
  }, []);
  return date;
}
