//! The "How long this takes" window: a tree card's time, taken apart. The numbers come from
//! the solver ([`SolverData::step_time`]); this puts them into words. The original has no
//! such window.

use palcalc_data::GameData;
use palcalc_solver::native::{Solution, SolverData};
use palcalc_solver::protocol::{GameSettings, Gender};
use palcalc_solver::step_time::{BredTime, StepTime, Wait};
use palcalc_solver::ticks::Ticks;

use crate::thousands;
use crate::tree::{clock, rounded_minutes};

/// For paths without the game settings they were found with.
pub const RUN_AGAIN: &str = "These paths were saved by an older version, without the settings this needs. Run the search again to see it.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub note: String,
    /// A sum of the times above it.
    pub total: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub title: String,
    /// Shown instead of rows.
    pub message: String,
    pub rows: Vec<Row>,
}

/// The window for one step. `settings`: the ones its search used, if known.
pub fn view(
    db: &GameData,
    solver: &SolverData,
    settings: Option<&GameSettings>,
    solution: &Solution,
    step: usize,
) -> View {
    let name = solution.steps.get(step).map(|s| db.pal(s.pal).name.clone());
    let time = settings.and_then(|settings| solver.step_time(settings, solution, step));
    View {
        title: format!("How long {} takes", name.unwrap_or_default()),
        message: if time.is_none() {
            RUN_AGAIN.into()
        } else {
            String::new()
        },
        rows: time.map_or_else(Vec::new, |time| rows(&time)),
    }
}

fn rows(time: &StepTime) -> Vec<Row> {
    match time {
        StepTime::Bred(time) => bred_rows(time),
        StepTime::Wild {
            catch,
            random_passives,
            captures,
            total,
        } => {
            let mut rows = vec![row(
                "One catch",
                exact(*catch),
                match random_passives {
                    0 => "On average, for one without passives you don't need.".into(),
                    1 => "On average, for one with at most 1 passive you don't need.".into(),
                    n => format!("On average, for one with at most {n} passives you don't need."),
                },
            )];
            if *captures > 1 {
                let note = "On average, to also get the right gender.".into();
                rows.push(row("Catches", thousands((*captures).into()), note));
            }
            rows.push(sum("Total", clock(*total), String::new()));
            rows
        }
    }
}

fn bred_rows(time: &BredTime) -> Vec<Row> {
    let mut rows = vec![
        row(
            "Passives",
            percent(time.passives),
            "Chance that an egg has the passives this step needs.".into(),
        ),
        row(
            "IVs",
            percent(time.ivs),
            "Chance that it has the IVs, too.".into(),
        ),
    ];
    if time.attacks < 1.0 {
        let note = "Chance that it also inherits the attacks.".into();
        rows.push(row("Attacks", percent(time.attacks), note));
    }
    if let Some(need) = time.gender {
        let label = match need.gender {
            Gender::Male => "Male",
            Gender::Female => "Female",
            _ => "Gender",
        };
        let note = match need.gender {
            Gender::Male | Gender::Female => "Chance of the gender this step needs.",
            _ => "Chance of the opposite gender of its partner.",
        };
        rows.push(row(label, percent(need.chance), note.into()));
    }
    rows.push(row(
        "Eggs",
        thousands(time.eggs.into()),
        "Needed on average to get one with all of that.".into(),
    ));

    // Whole minutes, as on the card. Each line is the difference of two rounded sums, so
    // the lines add up to the times shown under them.
    let own = rounded_minutes(time.own);
    let laying = rounded_minutes(time.laying).min(own);
    let total = rounded_minutes(time.total);
    let mut note = format!("{} between eggs on average.", capital(&exact(time.per_egg)));
    match time.fast_parents {
        0 => {}
        1 => note.push_str(" One parent breeds twice as fast."),
        _ => note.push_str(" Both parents breed twice as fast."),
    }
    rows.push(row("Laying", clock_of(laying), note));
    let one = exact(time.incubation);
    rows.push(row(
        "Hatching",
        clock_of(own - laying),
        if time.hatching == time.incubation {
            format!(
                "{} for the last egg. The others hatch meanwhile.",
                capital(&one)
            )
        } else {
            format!("{} for each egg, one after another.", capital(&one))
        },
    ));
    rows.push(sum("This breeding", clock_of(own), String::new()));
    rows.push(row(
        "Parents",
        clock_of(total - own),
        wait_note(&time.parents),
    ));
    rows.push(sum(
        "Total",
        clock_of(total),
        "Until this Pal is ready, everything before it included.".into(),
    ));
    rows
}

fn wait_note(wait: &Wait) -> String {
    let (one, two) = (wait.parent1, wait.parent2);
    if wait.together == Ticks::ZERO {
        return "Both are ready.".into();
    }
    if one == Ticks::ZERO || two == Ticks::ZERO {
        return "One is ready. This is the time for the other.".into();
    }
    let (one, two) = (clock(one), clock(two));
    if wait.together == wait.parent1 + wait.parent2 {
        format!("One after the other: {one} and {two}.")
    } else if wait.multiple_farms {
        format!("At the same time on two farms, so the slower one counts: {one} and {two}.")
    } else {
        format!(
            "One farm for both, but the eggs of one hatch while the other is bred: {one} and {two}."
        )
    }
}

fn row(label: &str, value: String, note: String) -> Row {
    Row {
        label: label.into(),
        value,
        note,
        total: false,
    }
}

fn sum(label: &str, value: String, note: String) -> Row {
    Row {
        total: true,
        ..row(label, value, note)
    }
}

fn clock_of(minutes: i64) -> String {
    clock(Ticks(
        minutes.saturating_mul(palcalc_solver::ticks::TICKS_PER_MINUTE),
    ))
}

/// "50%", "3.1%", "0.02%"
fn percent(chance: f32) -> String {
    let percent = f64::from(chance) * 100.0;
    let digits = match percent {
        p if p >= 10.0 => 0,
        p if p >= 1.0 => 1,
        p if p >= 0.01 => 2,
        _ => return "under 0.01%".into(),
    };
    let text = format!("{percent:.digits$}");
    let text = if digits > 0 {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    format!("{text}%")
}

/// "1 h 5 min", "9 min 30 s", "4 s"
fn exact(time: Ticks) -> String {
    let seconds = (time.0.max(0) as f64 / 1e7).round() as i64;
    let parts = [
        (seconds / 3600, "h"),
        (seconds / 60 % 60, "min"),
        (seconds % 60, "s"),
    ];
    let text: Vec<String> = parts
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, unit)| format!("{n} {unit}"))
        .collect();
    if text.is_empty() {
        "no time".into()
    } else {
        text.join(" ")
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use palcalc_solver::step_time::GenderNeed;

    fn minutes(n: f64) -> Ticks {
        Ticks::from_minutes_f64(n)
    }

    /// The minutes in "1.02:03:00" or "02:03:00".
    fn read(value: &str) -> i64 {
        let (days, clock) = value.split_once('.').unwrap_or(("0", value));
        let part: Vec<i64> = clock.split(':').map(|n| n.parse().unwrap()).collect();
        assert_eq!(part[2], 0, "{value}");
        days.parse::<i64>().unwrap() * 1440 + part[0] * 60 + part[1]
    }

    fn bred(laying: f64, hatching: f64, parents: f64) -> BredTime {
        let own = minutes(laying) + minutes(hatching);
        BredTime {
            passives: 0.25,
            ivs: 1.0,
            attacks: 1.0,
            eggs_before_gender: 4,
            gender: Some(GenderNeed {
                gender: Gender::Female,
                chance: 0.5,
            }),
            eggs: 8,
            per_egg: minutes(laying / 8.0),
            fast_parents: 1,
            laying: minutes(laying),
            incubation: minutes(hatching),
            hatching: minutes(hatching),
            own,
            parents: Wait {
                parent1: minutes(parents),
                parent2: Ticks::ZERO,
                together: minutes(parents),
                multiple_farms: false,
            },
            total: own + minutes(parents),
        }
    }

    #[test]
    fn the_lines_add_up_as_shown() {
        for laying in [0.0, 0.5, 3.4, 40.0, 2000.49] {
            for hatching in [0.0, 0.5, 10.26, 120.0] {
                for parents in [0.0, 0.3, 1.5, 7000.7] {
                    let time = bred(laying, hatching, parents);
                    let rows = bred_rows(&time);
                    let value =
                        |label: &str| read(&rows.iter().find(|r| r.label == label).unwrap().value);
                    let own = value("This breeding");
                    assert_eq!(value("Laying") + value("Hatching"), own);
                    assert_eq!(own + value("Parents"), value("Total"));
                    // The same text as on the card.
                    let shown =
                        |label: &str| &rows.iter().find(|r| r.label == label).unwrap().value;
                    assert_eq!(*shown("This breeding"), clock(time.own));
                    assert_eq!(*shown("Total"), clock(time.total));
                }
            }
        }
    }

    #[test]
    fn a_breeding_in_words() {
        let rows = bred_rows(&bred(40.0, 10.0, 30.0));
        let text: Vec<String> = rows
            .iter()
            .map(|r| format!("{} {}", r.label, r.value))
            .collect();
        let want = [
            "Passives 25%",
            "IVs 100%",
            "Female 50%",
            "Eggs 8",
            "Laying 00:40:00",
            "Hatching 00:10:00",
            "This breeding 00:50:00",
            "Parents 00:30:00",
            "Total 01:20:00",
        ];
        assert_eq!(text, want);
        assert_eq!(
            rows[4].note,
            "5 min between eggs on average. One parent breeds twice as fast."
        );
    }

    #[test]
    fn waiting_for_the_parents() {
        let note = |one: f64, two: f64, together: f64, multiple_farms| {
            wait_note(&Wait {
                parent1: minutes(one),
                parent2: minutes(two),
                together: minutes(together),
                multiple_farms,
            })
        };
        assert_eq!(note(0.0, 0.0, 0.0, false), "Both are ready.");
        assert!(note(0.0, 5.0, 5.0, true).starts_with("One is ready."));
        assert!(note(3.0, 5.0, 8.0, false).starts_with("One after the other: 00:03:00"));
        assert!(note(3.0, 5.0, 5.0, true).starts_with("At the same time"));
        assert!(note(3.0, 5.0, 6.0, false).starts_with("One farm for both"));
    }

    #[test]
    fn paths_from_an_older_version_ask_for_a_new_search() {
        let db = GameData::embedded();
        let solution = Solution {
            steps: Vec::new(),
            paths: Vec::new(),
            is_canceled: false,
        };
        let shown = view(db, &SolverData::new(db).unwrap(), None, &solution, 0);
        assert_eq!(shown.message, RUN_AGAIN);
        assert!(shown.rows.is_empty());
    }

    #[test]
    fn small_numbers() {
        assert_eq!(percent(1.0), "100%");
        assert_eq!(percent(0.031), "3.1%");
        assert_eq!(percent(0.02), "2%");
        assert_eq!(percent(0.0042), "0.42%");
        assert_eq!(percent(0.000_01), "under 0.01%");
        assert_eq!(exact(minutes(65.0)), "1 h 5 min");
        assert_eq!(exact(minutes(9.5)), "9 min 30 s");
        assert_eq!(exact(Ticks::ZERO), "no time");
    }
}
