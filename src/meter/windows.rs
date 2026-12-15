use std::collections::HashMap;
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows_sys::w;

const WINDOW: Duration = Duration::from_millis(250);

struct Query(PDH_HQUERY);

impl Drop for Query {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.0) };
    }
}

unsafe fn text(start: *const u16) -> String {
    let mut length = 0;
    while unsafe { *start.add(length) } != 0 {
        length += 1;
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(start, length) })
}

pub fn gpu() -> Option<f32> {
    let mut handle: PDH_HQUERY = null_mut();
    if unsafe { PdhOpenQueryW(null(), 0, &mut handle) } != 0 {
        return None;
    }
    let query = Query(handle);
    let mut counter: PDH_HCOUNTER = null_mut();
    let path = w!("\\GPU Engine(*)\\Utilization Percentage");
    unsafe {
        if PdhAddEnglishCounterW(query.0, path, 0, &mut counter) != 0
            || PdhCollectQueryData(query.0) != 0
        {
            return None;
        }
        std::thread::sleep(WINDOW);
        if PdhCollectQueryData(query.0) != 0 {
            return None;
        }
    }
    let (mut bytes, mut count) = (0u32, 0u32);
    let asked = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, null_mut())
    };
    if asked != PDH_MORE_DATA || bytes == 0 {
        return None;
    }
    let room = (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
    let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); room];
    let filled = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut bytes,
            &mut count,
            items.as_mut_ptr(),
        )
    };
    if filled != 0 {
        return None;
    }
    let mut engines: HashMap<String, f64> = HashMap::new();
    for item in items.iter().take(count as usize) {
        if item.szName.is_null() || item.FmtValue.CStatus > 1 {
            continue;
        }
        let name = unsafe { text(item.szName) };
        let engine = name
            .find("luid_")
            .map_or(name.as_str(), |at| &name[at..])
            .to_string();
        *engines.entry(engine).or_default() += unsafe { item.FmtValue.Anonymous.doubleValue };
    }
    engines
        .into_values()
        .reduce(f64::max)
        .map(|value| value as f32)
}
