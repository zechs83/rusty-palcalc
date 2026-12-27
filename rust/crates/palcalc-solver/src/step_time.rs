//! How one step's time came about, for the window's explanation. It's worked out again
//! with the search's own formulas ([`crate::effort`]) and only returned when it gives
//! exactly the time the search found, so an explanation can't disagree with its path.

use crate::effort::{
    self, EggSize, ParentEffort, avg_breeding_time, avg_required_breedings, combine_parent_effort,
    incubation_time, self_breeding_effort,
};
use crate::game_data::PalData;
use crate::native::{BredStep, Solution, SolverData, Step, StepKind};
use crate::protocol::{GameSettings, Gender};
use crate::ticks::Ticks;

#[derive(Debug, Clone, PartialEq)]
pub enum StepTime {
    Bred(BredTime),
    Wild {
        /// One catch, with at most `random_passives` passives nobody asked for.
        catch: Ticks,
        random_passives: usize,
        /// More than one when its gender matters.
        captures: i32,
        total: Ticks,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct BredTime {
    pub passives: f32,
    pub ivs: f32,
    /// Without wanted attacks, 1.
    pub attacks: f32,
    /// Eggs for all of those, before the gender.
    pub eggs_before_gender: i32,
    /// Set when its gender takes more eggs.
    pub gender: Option<GenderNeed>,
    pub eggs: i32,
    /// Between two eggs.
    pub per_egg: Ticks,
    /// How many parents breed at double speed (Philanthropist).
    pub fast_parents: u32,
    pub laying: Ticks,
    /// One egg's incubation.
    pub incubation: Ticks,
    /// What hatching adds after the laying.
    pub hatching: Ticks,
    /// `laying + hatching`.
    pub own: Ticks,
    pub parents: Wait,
    /// `own` and the wait for the parents.
    pub total: Ticks,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GenderNeed {
    pub gender: Gender,
    pub chance: f32,
}

/// How long until both parents are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wait {
    pub parent1: Ticks,
    pub parent2: Ticks,
    pub together: Ticks,
    pub multiple_farms: bool,
}

impl SolverData {
    /// `None` for an owned or surgery Pal, which take no time of their own, and when
    /// `settings` aren't the ones the search used.
    pub fn step_time(
        &self,
        settings: &GameSettings,
        solution: &Solution,
        step: usize,
    ) -> Option<StepTime> {
        let step = solution.steps.get(step)?;
        match &step.kind {
            StepKind::Wild {
                random_passives,
                captures,
                ..
            } => {
                let total = step.self_effort.mul_f64(f64::from(*captures));
                (total == step.effort).then_some(StepTime::Wild {
                    catch: step.self_effort,
                    random_passives: *random_passives,
                    captures: *captures,
                    total,
                })
            }
            StepKind::Bred(bred) => {
                let parents = [
                    solution.steps.get(bred.parent1)?,
                    solution.steps.get(bred.parent2)?,
                ];
                let time = self.bred_time(settings, step, bred, parents)?;
                (time.own == step.self_effort && time.total == step.effort)
                    .then_some(StepTime::Bred(time))
            }
            _ => None,
        }
    }

    fn bred_time(
        &self,
        settings: &GameSettings,
        step: &Step,
        bred: &BredStep,
        parents: [&Step; 2],
    ) -> Option<BredTime> {
        let pal = self.pal_data(step.pal);
        let attacks = bred
            .inheritance
            .as_ref()
            .map_or(1.0, |i| i.attack_probability);
        let passives_and_ivs = bred.passives_probability * bred.ivs_probability;
        let eggs_before_gender = avg_required_breedings(passives_and_ivs, attacks);
        let gender = gender_need(pal, step.gender.into(), eggs_before_gender, bred.eggs)?;

        // The path doesn't record whether a parent breeds fast, but the time tells.
        let own = |fast: u32| {
            let factor = |parent: u32| effort::time_factor(fast >= parent);
            self_breeding_effort(settings, pal.egg_size, factor(1), factor(2), bred.eggs)
        };
        let fast_parents = (0..=2).find(|&fast| own(fast) == step.self_effort)?;
        let own = own(fast_parents);
        let mut per_egg = avg_breeding_time(settings);
        for _ in 0..fast_parents {
            per_egg = per_egg.mul_f64(0.5);
        }
        let incubation = incubation_time(pal.egg_size, settings);
        // Either the eggs hold it up or, one incubator at a time, the hatching does.
        let all_laid = per_egg.mul_f64(f64::from(bred.eggs));
        let laying = if own == all_laid + incubation {
            all_laid
        } else {
            per_egg
        };

        let parent = |step: &Step| ParentEffort {
            bred_egg: self.bred_egg(step),
            effort: step.effort,
        };
        let [parent1, parent2] = parents.map(parent);
        let together = combine_parent_effort(settings, parent1, parent2);
        Some(BredTime {
            passives: bred.passives_probability,
            ivs: bred.ivs_probability,
            attacks,
            eggs_before_gender,
            gender,
            eggs: bred.eggs,
            per_egg,
            fast_parents,
            laying,
            incubation,
            hatching: own - laying,
            own,
            parents: Wait {
                parent1: parent1.effort,
                parent2: parent2.effort,
                together,
                multiple_farms: settings.multiple_breeding_farms,
            },
            total: together + own,
        })
    }

    fn bred_egg(&self, step: &Step) -> Option<EggSize> {
        matches!(step.kind, StepKind::Bred(_)).then(|| self.pal_data(step.pal).egg_size)
    }
}

/// Whether the gender is why there are more eggs. `None` when nothing explains them.
fn gender_need(
    pal: &PalData,
    gender: Gender,
    before: i32,
    eggs: i32,
) -> Option<Option<GenderNeed>> {
    if eggs == before {
        return Some(None);
    }
    let odds = pal.gender_odds();
    if effort::with_guaranteed_gender(odds, before, gender, false) != eggs {
        return None;
    }
    let chance = match gender {
        Gender::Male => odds.male,
        Gender::Female => odds.female,
        // The partner got the likelier one.
        _ if odds.male == odds.female => 0.5,
        _ => odds.male.min(odds.female),
    };
    Some(Some(GenderNeed { gender, chance }))
}
