//! Awards for reaching goals. They are worked out from the save file, so there
//! is nothing extra to store, and progress from before an award existed counts.

use crate::levels;
use crate::save::SaveData;

pub struct Award {
    pub name: &'static str,
    pub how: &'static str,
    pub goal: u32,
    progress: fn(&SaveData) -> u32,
}

impl Award {
    /// How far along it is, up to `goal`.
    pub fn progress(&self, save: &SaveData) -> u32 {
        (self.progress)(save).min(self.goal)
    }

    pub fn earned(&self, save: &SaveData) -> bool {
        self.progress(save) >= self.goal
    }
}

fn beaten(save: &SaveData) -> u32 {
    save.level_stars.iter().filter(|&&s| s > 0).count() as u32
}

fn perfect(save: &SaveData) -> u32 {
    save.level_stars.iter().filter(|&&s| s == 3).count() as u32
}

fn worlds_beaten(save: &SaveData) -> u32 {
    let done = |w: &&levels::World| save.level_stars[w.first..w.first + w.count].iter().all(|&s| s > 0);
    levels::worlds().iter().filter(done).count() as u32
}

pub const ALL: [Award; 14] = [
    Award { name: "First steps", how: "Beat 5 levels", goal: 5, progress: beaten },
    Award { name: "Traveller", how: "Beat 3 whole worlds", goal: 3, progress: worlds_beaten },
    Award { name: "Globetrotter", how: "Beat all 9 worlds", goal: 9, progress: worlds_beaten },
    Award { name: "Sharp eye", how: "3 stars in 10 levels", goal: 10, progress: perfect },
    Award { name: "Perfectionist", how: "3 stars in 40 levels", goal: 40, progress: perfect },
    Award { name: "On a roll", how: "Hit 10 times in a row", goal: 10, progress: |s| s.totals.streak },
    Award { name: "Landslide", how: "Clear 30 with one shot", goal: 30, progress: |s| s.totals.biggest },
    Award { name: "Long hauler", how: "10,000 in Endless", goal: 10_000, progress: |s| s.endless_best },
    Award { name: "Unstoppable", how: "30,000 in Endless", goal: 30_000, progress: |s| s.endless_best },
    Award { name: "Quick hands", how: "10,000 in Rush", goal: 10_000, progress: |s| s.rush_best },
    Award { name: "Lightspeed", how: "20,000 in Rush", goal: 20_000, progress: |s| s.rush_best },
    Award { name: "Regular", how: "3 dailies in a row", goal: 3, progress: |s| s.longest_streak },
    Award { name: "Devoted", how: "14 dailies in a row", goal: 14, progress: |s| s.longest_streak },
    Award { name: "Bubble wrap", how: "Pop 5,000 bubbles", goal: 5_000, progress: |s| s.totals.popped },
];

/// Which awards are earned, to compare before and after a game.
pub fn earned(save: &SaveData) -> [bool; ALL.len()] {
    std::array::from_fn(|i| ALL[i].earned(save))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn awards_follow_the_save_and_match_the_levels() {
        let mut save = SaveData::new(levels::all().len());
        assert!(!earned(&save).contains(&true));
        save.level_stars[..5].fill(1);
        assert!(ALL[0].earned(&save) && !ALL[1].earned(&save));
        save.level_stars.fill(3);
        assert!(ALL[..5].iter().all(|a| a.earned(&save)));
        // Beating "all" worlds means every one there is.
        assert_eq!(ALL[2].goal as usize, levels::worlds().len());
        save.endless_best = 12_000;
        assert_eq!((ALL[7].progress(&save), ALL[8].progress(&save)), (10_000, 12_000));
    }
}
