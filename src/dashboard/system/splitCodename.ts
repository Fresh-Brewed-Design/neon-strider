/**
 * A "CODENAME: Plain phrase" label (`systemLabel`) as the codename on line one
 * with its plain line under it in lower case (style rule 1); any other label
 * stays one line.
 */
export function splitCodename(label: string): { code: string; plain: string | null } {
  const m = /^([A-Z][A-Z0-9_]*[A-Z0-9](?: [a-z]+)?): (.+)$/.exec(label);
  if (!m) return { code: label, plain: null };
  return { code: m[1], plain: m[2].charAt(0).toLowerCase() + m[2].slice(1) };
}
