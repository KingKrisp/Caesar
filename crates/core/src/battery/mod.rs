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

pub fn estimate(status: Status, minutes: Option<u32>) -> String {
    match status {
        Status::Charging => return "Charging".into(),
        Status::Charged => return "Plugged in".into(),
        _ => (),
    }
    let Some(m) = minutes else { return "Estimating…".into() };
    match (m / 60, m % 60) {
        (0, m) => format!("About {m} min left"),
        (h, 0) => format!("About {h} h left"),
        (h, m) => format!("About {h} h {m} min left"),
    }
}

pub trait Battery {
    fn remaining_minutes(&self, _level: f32) -> Option<u32> { None }
    fn capacity(&mut self) -> Result<Vec<f32>, Error>;
    fn status(&mut self) -> Result<Vec<Status>, Error>;
}
