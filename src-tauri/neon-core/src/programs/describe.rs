//! A program's one-line description, as the desktop's Programs page writes it
//! (`describeProgram` in src/dashboard/programs/format.ts), for the phone's
//! Programs tab. A number and its unit are joined by a no-break space.

use super::Program;

const NBSP: char = '\u{a0}';

/// One decimal as JavaScript's `toFixed(1)` writes it: the number as the
/// dashboard reads it (an f32's shortest form, parsed as an f64), rounded to
/// the nearest tenth with an exact half going away from zero, where Rust's
/// own formatting goes to even (0.25 is "0.3" on the desktop).
fn fixed1(v: f32) -> String {
    fixed1_js(js(v))
}

/// An f32 as the dashboard reads it from JSON: its shortest form as an f64.
fn js(v: f32) -> f64 {
    format!("{v}").parse().unwrap_or(f64::from(v))
}

/// `toFixed(1)` of a double.
fn fixed1_js(x: f64) -> String {
    if exact_half_tenth(x) {
        let n = (x.abs() * 10.0).floor() + 1.0;
        let sign = if x < 0.0 { "-" } else { "" };
        return format!("{sign}{:.1}", n / 10.0);
    }
    format!("{x:.1}")
}

/// `x` lies exactly halfway between two tenths: x * 20 is an odd integer, worked out
/// on the double's exact binary value.
fn exact_half_tenth(x: f64) -> bool {
    if !x.is_finite() || x == 0.0 {
        return false;
    }
    let bits = x.abs().to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i64;
    let frac = bits & ((1u64 << 52) - 1);
    let (mant, e) = if exp == 0 {
        (frac, -1074)
    } else {
        (frac | (1u64 << 52), exp - 1075)
    };
    let scaled = u128::from(mant) * 20;
    if e >= 0 {
        // A whole number times 20 is even.
        return false;
    }
    let shift = (-e) as u32;
    if shift >= 128 || scaled.trailing_zeros() < shift {
        return false;
    }
    (scaled >> shift) % 2 == 1
}

/// A whole number as is, else one decimal, as the desktop's `num`.
fn num(v: f32) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        fixed1(v)
    }
}

/// Kilometres one pass (one cycle) walks at the saved speeds; none with no
/// steps or any open-ended step.
fn pass_km(p: &Program) -> Option<f64> {
    if p.steps.is_empty() || p.steps.iter().any(|s| s.duration_minutes.is_none()) {
        return None;
    }
    Some(
        p.steps
            .iter()
            .map(|s| js(s.speed_kmh) * js(s.duration_minutes.unwrap_or(0.0)) / 60.0)
            .sum(),
    )
}

/// "≈0.7 km", or none when it rounds to 0.0.
fn distance_label(p: &Program) -> Option<String> {
    let text = fixed1_js(pass_km(p)?);
    (text != "0.0").then(|| format!("≈{text}{NBSP}km"))
}

/// One line, e.g. "5 min every 20 min · 3.0 km/h · 5.0% · ≈0.3 km a cycle".
pub fn describe(p: &Program) -> String {
    let Some(first) = p.steps.first() else {
        return "No steps".to_string();
    };
    let total: f32 = p
        .steps
        .iter()
        .map(|s| s.duration_minutes.unwrap_or(0.0))
        .sum();
    let open_ended = p.steps.iter().any(|s| s.duration_minutes.is_none());
    let mut parts = Vec::new();
    let length = match (open_ended, p.steps.len()) {
        (true, 1) => "Continuous".to_string(),
        (true, _) => format!("{}{NBSP}min, then continuous", num(total)),
        (false, _) => format!("{}{NBSP}min", num(total)),
    };
    let repeat = p
        .repeat_every_minutes
        .map(|m| format!(" every {}{NBSP}min", num(m)))
        .unwrap_or_default();
    parts.push(format!("{length}{repeat}"));
    if p.steps.len() == 1 {
        parts.push(format!("{}{NBSP}km/h", fixed1(first.speed_kmh)));
        parts.push(format!("{}%", fixed1(first.incline_pct)));
    } else {
        parts.push(format!("{}{NBSP}steps", p.steps.len()));
    }
    if let Some(km) = distance_label(p) {
        let cycle = if p.repeat_every_minutes.is_some() {
            " a cycle"
        } else {
            ""
        };
        parts.push(format!("{km}{cycle}"));
    }
    if p.steps.iter().any(|s| s.zone.is_some()) {
        parts.push("heart zone".to_string());
    }
    if p.steps.iter().any(|s| s.pulse_end.is_some()) {
        parts.push("pulse end".to_string());
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::ProgramStep;

    fn step(min: Option<f32>, kmh: f32, pct: f32) -> ProgramStep {
        ProgramStep {
            duration_minutes: min,
            speed_kmh: kmh,
            incline_pct: pct,
            zone: None,
            kind: None,
            pulse_end: None,
        }
    }

    fn program(steps: Vec<ProgramStep>, repeat: Option<f32>) -> Program {
        Program {
            id: 1,
            name: "P".into(),
            steps,
            repeat_every_minutes: repeat,
            note: None,
        }
    }

    #[test]
    fn one_decimal_rounds_as_javascript() {
        assert_eq!(fixed1(0.25), "0.3");
        assert_eq!(fixed1(0.35), "0.3");
        assert_eq!(fixed1(2.708), "2.7");
        assert_eq!(fixed1(4.0), "4.0");
        assert_eq!(fixed1(-0.25), "-0.3");
    }

    #[test]
    fn matches_the_desktop_line() {
        let nb = |s: &str| s.replace(' ', "\u{a0}");
        assert_eq!(
            describe(&program(vec![step(Some(10.0), 4.0, 5.0)], None)),
            format!(
                "{} · {} · 5.0% · {}",
                nb("10 min"),
                nb("4.0 km/h"),
                nb("≈0.7 km")
            )
        );
        assert_eq!(
            describe(&program(vec![step(Some(5.0), 3.0, 5.0)], Some(20.0))),
            format!(
                "{} every {} · {} · 5.0% · {} a cycle",
                nb("5 min"),
                nb("20 min"),
                nb("3.0 km/h"),
                nb("≈0.3 km")
            )
        );
        assert_eq!(
            describe(&program(vec![step(None, 2.0, 0.0)], None)),
            format!("Continuous · {} · 0.0%", nb("2.0 km/h"))
        );
        assert_eq!(
            describe(&program(
                vec![step(Some(5.0), 4.0, 0.0), step(None, 3.0, 0.0)],
                None
            )),
            format!("{}, then continuous · {}", nb("5 min"), nb("2 steps"))
        );
        assert_eq!(describe(&program(vec![], None)), "No steps");
    }
}
