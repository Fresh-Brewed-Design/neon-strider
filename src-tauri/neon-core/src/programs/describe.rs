//! A program's one-line description, as the desktop's Programs page writes it
//! (`describeProgram` in src/dashboard/programs/format.ts), for the phone's
//! Programs tab. A number and its unit are joined by a no-break space.

use super::Program;

const NBSP: char = '\u{a0}';

/// A whole number as is, else one decimal, as the desktop's `num`.
fn num(v: f32) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v:.1}")
    }
}

/// Kilometres one pass (one cycle) walks at the saved speeds; none with no
/// steps or any open-ended step.
fn pass_km(p: &Program) -> Option<f32> {
    if p.steps.is_empty() || p.steps.iter().any(|s| s.duration_minutes.is_none()) {
        return None;
    }
    Some(
        p.steps
            .iter()
            .map(|s| s.speed_kmh * s.duration_minutes.unwrap_or(0.0) / 60.0)
            .sum(),
    )
}

/// "≈0.7 km", or none when it rounds to 0.0.
fn distance_label(p: &Program) -> Option<String> {
    let text = format!("{:.1}", pass_km(p)?);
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
        parts.push(format!("{:.1}{NBSP}km/h", first.speed_kmh));
        parts.push(format!("{:.1}%", first.incline_pct));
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
