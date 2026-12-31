use super::times::Times;

pub fn set(times: &Times) -> Result<(), String> {
    let at = times.next.map_or(0, |next| next.timestamp_millis());
    crate::platform::wake_for_routines(at)
}
