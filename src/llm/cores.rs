use std::sync::OnceLock;

const MOST: usize = 4;

fn quick(speeds: &[(usize, u64)]) -> Vec<usize> {
    let slowest = speeds.iter().map(|(_, speed)| *speed).min().unwrap_or(0);
    let fast: Vec<usize> = speeds
        .iter()
        .filter(|(_, speed)| *speed > slowest)
        .map(|(core, _)| *core)
        .collect();
    if fast.len() >= 3 { fast } else { Vec::new() }
}

fn fast() -> &'static [usize] {
    static FAST: OnceLock<Vec<usize>> = OnceLock::new();
    FAST.get_or_init(|| {
        let speeds: Vec<(usize, u64)> = (0..64)
            .map_while(|core| {
                let path = format!("/sys/devices/system/cpu/cpu{core}/cpufreq/cpuinfo_max_freq");
                let speed = std::fs::read_to_string(path).ok()?.trim().parse().ok()?;
                Some((core, speed))
            })
            .collect();
        quick(&speeds)
    })
}

pub fn threads() -> i32 {
    let spare = fast().len().saturating_sub(1);
    if spare > 0 {
        return spare.clamp(3, MOST) as i32;
    }
    std::thread::available_parallelism().map_or(MOST, |n| n.get().clamp(2, MOST)) as i32
}

pub fn settle() {
    let cores = fast();
    if cores.is_empty() {
        return;
    }
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for &core in cores {
            libc::CPU_SET(core, &mut set);
        }
        libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set);
    }
}
