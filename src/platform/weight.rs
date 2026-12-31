#[cfg(target_os = "macos")]
pub fn of_group(group: u32) -> u64 {
    const MOST: usize = 1024;
    let mut members = [0 as libc::pid_t; MOST];
    let room = std::mem::size_of_val(&members) as libc::c_int;
    let found = unsafe { libc::proc_listpgrppids(group as libc::pid_t, members.as_mut_ptr().cast(), room) };
    let found = usize::try_from(found).unwrap_or(0).min(MOST);
    members[..found].iter().filter(|member| **member > 0).map(|member| of_one(*member)).sum()
}

#[cfg(target_os = "macos")]
fn of_one(process: libc::pid_t) -> u64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v2>::zeroed();
    let read = unsafe { libc::proc_pid_rusage(process, libc::RUSAGE_INFO_V2, usage.as_mut_ptr().cast()) };
    if read == 0 { unsafe { usage.assume_init() }.ri_phys_footprint } else { 0 }
}

#[cfg(not(target_os = "macos"))]
pub fn of_group(group: u32) -> u64 {
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(0) as u64;
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return 0;
    };
    let numbers = processes.flatten().filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok());
    let pages = numbers.filter_map(|process| {
        let stat = std::fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
        let after_name = stat.rsplit_once(')')?.1;
        let its_group: u32 = after_name.split_whitespace().nth(2)?.parse().ok()?;
        (its_group == group).then_some(())?;
        let sizes = std::fs::read_to_string(format!("/proc/{process}/statm")).ok()?;
        sizes.split_whitespace().nth(1)?.parse::<u64>().ok()
    });
    pages.sum::<u64>() * page
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_group_weighs_what_its_programs_use() {
        let own = unsafe { libc::getpgrp() } as u32;
        assert!(super::of_group(own) > 1 << 20);
        assert_eq!(super::of_group(u32::MAX / 4), 0);
    }
}
