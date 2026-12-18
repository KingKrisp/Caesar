use super::{Context, Row, CURRENT_DEVICE};
use std::env;

fn capacity(title: &str, free: u64, total: u64) -> Row {
    let value = if total >= 1 << 30 {
        format!("{:.2} / {:.2} GiB free", free as f64 / 1073741824., total as f64 / 1073741824.)
    } else {
        format!("{} / {} MiB free", free / 1048576, total / 1048576)
    };
    let mut row = Row::info(title, value);
    row.free_fraction = Some(free as f32 / total.max(1) as f32);
    row
}

#[cfg(target_os = "macos")]
fn mac_value(key: &str) -> Option<String> {
    let out = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", key])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[cfg(target_os = "macos")]
fn memory(rows: &mut Vec<Row>) {
    let Some(total) = mac_value("hw.memsize").and_then(|v| v.parse().ok()) else { return };
    if let Ok(out) = std::process::Command::new("/usr/bin/vm_stat").output() {
        let text = String::from_utf8_lossy(&out.stdout);
        let page = text
            .split_once("page size of ")
            .and_then(|(_, s)| s.split_whitespace().next()?.parse::<u64>().ok());
        let free = text.lines().find_map(|l| {
            l.strip_prefix("Pages free:")?
                .trim()
                .trim_end_matches('.')
                .parse::<u64>()
                .ok()
        });
        if let Some((page, free)) = page.zip(free) {
            rows.push(capacity("Mac RAM", page * free, total));
        }
    }
}

#[cfg(target_os = "linux")]
fn memory(rows: &mut Vec<Row>) {
    if let Ok(info) = nix::sys::sysinfo::sysinfo() {
        rows.push(capacity("RAM",info.ram_unused(),info.ram_total()));
        let minutes = info.uptime().as_secs() / 60;
        rows.push(Row::info("Uptime", format!("{} h {} min", minutes / 60, minutes % 60)));
    }

}

pub(super) fn rows(context: &mut Context) -> Vec<Row> {
    let device = &*CURRENT_DEVICE;
    let mut rows = vec![
        Row::info("Device", format!("Kobo {}", device.model)),
        Row::info("Caesar", env!("CARGO_PKG_VERSION").into()),
    ];
    if cfg!(target_os = "macos") {
        rows.push(Row::info("Simulator", "macOS".into()));
    }
    for (label, key) in [
        ("Firmware", "FIRMWARE_VERSION"),
        ("Model number", "MODEL_NUMBER"),
        ("Code name", "PRODUCT"),
    ] {
        if let Ok(v) = env::var(key) {
            if !v.is_empty() {
                rows.push(Row::info(label, v));
            }
        }
    }
    rows.push(Row::info("Hardware", format!("Mark {}", device.mark())));
    let (w, h) = context.display.dims;
    rows.push(Row::info("Display", format!("{w} × {h} · {} dpi", device.dpi)));
    let levels = context.frontlight.levels();
    let light = if !context.settings.frontlight {
        "Off".into()
    } else if device.has_natural_light() {
        format!("{:.0}% · {:.0}% warmth", levels.intensity, levels.warmth)
    } else {
        format!("{:.0}%", levels.intensity)
    };
    rows.push(Row::info("Frontlight", light));
    if let Ok(levels) = context.battery.capacity() {
        if let Some(level) = levels.first() {
            let minutes = context.battery.remaining_minutes(*level);
            let estimate = match (minutes / 60, minutes % 60) {
                (0, m) => format!("{m} min"),
                (h, 0) => format!("{h} h"),
                (h, m) => format!("{h} h {m} min"),
            };
            rows.push(Row::info("Battery", format!("{level:.0}% · about {estimate} left")));
        }
    }
    if let Ok(stat) = nix::sys::statvfs::statvfs(&context.library.home) {
        let unit = stat.fragment_size() as u64;
        let total = stat.blocks() as u64 * unit;
        let free = stat.blocks_available() as u64 * unit;
        let host = cfg!(target_os = "macos");
        rows.push(capacity(if host { "Mac storage" } else { "Storage" },free,total));
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    memory(&mut rows);
    #[cfg(target_os = "linux")]
    if let Ok(cpu) = std::fs::read_to_string("/proc/cpuinfo") {
        if let Some(name) = cpu.lines().find_map(|l| {
            let (key, v) = l.split_once(':')?;
            matches!(key.trim(), "Processor" | "model name" | "Hardware").then(|| v.trim())
        }) {
            rows.push(Row::info("Processor", name.to_owned()));
        }
    }
    if !context.library.db.is_empty() {
        rows.push(Row::info("Library", format!("{} titles", context.library.db.len())));
    }
    rows
}
