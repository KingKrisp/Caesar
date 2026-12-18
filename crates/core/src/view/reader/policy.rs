use crate::framebuffer::UpdateMode;
use crate::geom::CycleDir;

#[derive(Default)]
pub(super) struct Pace {
    direction: Option<CycleDir>,
    repeated: bool,
}

impl Pace {
    pub fn turn(&mut self, dir: CycleDir) {
        self.repeated = self.direction == Some(dir);
        self.direction = Some(dir);
    }

    pub fn plan(&self, small: bool) -> (bool, usize) {
        (
            self.direction != Some(CycleDir::Previous),
            if small && self.repeated { 2 } else { 1 },
        )
    }
}

// Sample once per turn. Count midtones and ink coverage without asking the
// document engine to extract images or allocating a second framebuffer.
fn dense(data: &[u8]) -> bool {
    let mut gray = 0;
    let mut ink = 0;
    let mut count = 0;
    for &v in data.iter().step_by((data.len() / 2048).max(1)) {
        count += 1;
        gray += usize::from((36..220).contains(&v));
        ink += usize::from(v < 220);
    }
    gray * 6 > count || ink * 3 > count
}

pub(super) fn refresh(turns: &mut usize, manual: u8, adaptive: bool, data: &[u8]) -> UpdateMode {
    *turns = turns.saturating_add(1);
    let limit = if adaptive && manual > 0 && dense(data) {
        manual.min(2)
    } else {
        manual
    };
    if limit != 0 && *turns >= limit as usize {
        *turns = 0;
        UpdateMode::Full
    } else {
        UpdateMode::Partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direction_changes_reset_speculation() {
        let mut p = Pace::default();
        p.turn(CycleDir::Next);
        assert_eq!(p.plan(true), (true, 1));
        p.turn(CycleDir::Next);
        assert_eq!(p.plan(true), (true, 2));
        assert_eq!(p.plan(false), (true, 1));
        p.turn(CycleDir::Previous);
        assert_eq!(p.plan(true), (false, 1));
        p.turn(CycleDir::Previous);
        assert_eq!(p.plan(true), (false, 2));
    }
    #[test]
    fn manual_and_adaptive_intervals() {
        let mut n = 0;
        for _ in 1..13 {
            assert_eq!(refresh(&mut n, 13, false, &[100; 64]), UpdateMode::Partial);
        }
        assert_eq!(refresh(&mut n, 13, false, &[100; 64]), UpdateMode::Full);
        for _ in 0..4 {
            assert_eq!(refresh(&mut n, 13, true, &[255; 64]), UpdateMode::Partial);
        }
        assert_eq!(refresh(&mut n, 13, true, &[100; 64]), UpdateMode::Full);
        assert_eq!(refresh(&mut n, 0, true, &[100; 64]), UpdateMode::Partial);
    }
}
