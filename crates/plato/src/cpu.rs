// Leave vendor power policies alone unless the CPU is pinned to performance.
// Use the kernel's load tracking rather than wake the reader to poll CPU use.
use std::fs;
use std::path::{Path, PathBuf};

pub struct Governor(PathBuf);

impl Governor {
    pub fn for_reader() -> Option<Self> {
        Self::select(Path::new("/sys/devices/system/cpu/cpu0/cpufreq"))
    }

    fn select(dir: &Path) -> Option<Self> {
        let path = dir.join("scaling_governor");
        if fs::read_to_string(&path).ok()?.trim() != "performance" {
            return None;
        }
        let read_khz = |name| {
            fs::read_to_string(dir.join(name))
                .ok()?
                .trim()
                .parse::<u32>()
                .ok()
        };
        if read_khz("scaling_min_freq")? >= read_khz("scaling_max_freq")? {
            return None;
        }
        let policies = fs::read_to_string(dir.join("scaling_available_governors")).ok()?;
        if !policies.split_whitespace().any(|p| p == "ondemand") {
            return None;
        }
        fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, b"ondemand\n"))
            .ok()?;
        Some(Self(path))
    }
}

impl Drop for Governor {
    fn drop(&mut self) {
        // Another service may have taken ownership during suspend or sharing.
        if fs::read_to_string(&self.0).is_ok_and(|s| s.trim() == "ondemand") {
            fs::write(&self.0, "performance\n").ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn respects_existing_policy_and_restores_only_our_change() {
        let root = std::env::temp_dir().join(format!("caesar-cpu-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        assert!(Governor::select(&root).is_none());
        let path = root.join("scaling_governor");
        fs::write(&path, "performance\n").unwrap();
        fs::write(root.join("scaling_min_freq"), "400000").unwrap();
        fs::write(root.join("scaling_max_freq"), "1000000").unwrap();
        let available = root.join("scaling_available_governors");
        fs::write(&available, "performance userspace").unwrap();
        assert!(Governor::select(&root).is_none());
        fs::write(&available, "performance ondemand").unwrap();
        let guard = Governor::select(&root).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap().trim(), "ondemand");
        drop(guard);
        assert_eq!(fs::read_to_string(&path).unwrap().trim(), "performance");
        let guard = Governor::select(&root).unwrap();
        fs::write(&path, "interactive").unwrap();
        drop(guard);
        assert!(Governor::select(&root).is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(), "interactive");
        fs::remove_dir_all(root).unwrap();
    }
}
