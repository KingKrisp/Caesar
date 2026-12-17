mod kobo;
mod fake;

use anyhow::Error;

pub use self::kobo::KoboBattery;
pub use self::fake::FakeBattery;

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Status {
    Discharging,
    Charging,
    Charged,
    Unknown
    // Full,
}

impl Status {
    pub fn is_wired(self) -> bool {
        matches!(self, Status::Charging | Status::Charged)
    }
}

// Initial estimate until the gauge reports time or we observe enough drain.
fn nominal_minutes(level: f32) -> u32 {
    (level.clamp(0.0, 100.0) * 12.0).round() as u32
}

pub trait Battery {
    fn remaining_minutes(&self, level: f32) -> u32 { nominal_minutes(level) }
    fn capacity(&mut self) -> Result<Vec<f32>, Error>;
    fn status(&mut self) -> Result<Vec<Status>, Error>;
}
