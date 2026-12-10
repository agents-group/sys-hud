use std::mem::size_of;
use windows::core::PCWSTR;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhExpandWildCardPathW, PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
    PDH_MORE_DATA,
};

pub struct Query {
    handle: isize,
}

impl Query {
    pub fn open() -> Option<Self> {
        let mut handle = 0isize;
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut handle) };
        (status == 0).then_some(Self { handle })
    }

    pub fn add(&self, path: &str) -> Option<Counter> {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut handle = 0isize;
        let status = unsafe {
            PdhAddEnglishCounterW(self.handle, PCWSTR(wide.as_ptr()), 0, &mut handle)
        };
        (status == 0).then_some(Counter { handle })
    }

    pub fn collect(&self) -> bool {
        unsafe { PdhCollectQueryData(self.handle) == 0 }
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.handle);
        }
    }
}

#[derive(Clone, Copy)]
pub struct Counter {
    handle: isize,
}

impl Counter {
    pub fn read(&self) -> Vec<(String, f64)> {
        let mut size = 0u32;
        let mut count = 0u32;
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                self.handle,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                None,
            )
        };
        if status != PDH_MORE_DATA || size == 0 {
            return Vec::new();
        }

        let words = (size as usize + size_of::<u64>() - 1) / size_of::<u64>();
        let mut buffer = vec![0u64; words.max(1)];
        let mut size = size;
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                self.handle,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                Some(buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W),
            )
        };
        if status != 0 {
            return Vec::new();
        }

        let mut result = Vec::with_capacity(count as usize);
        let items = buffer.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W;
        for index in 0..count as usize {
            unsafe {
                let item = &*items.add(index);
                let name = pwstr_to_string(item.szName);
                let value = item.FmtValue.Anonymous.doubleValue;
                if !name.is_empty() && value.is_finite() {
                    result.push((name, value));
                }
            }
        }
        result
    }
}

pub fn debug_counter(path: &str) {
    println!("path={path:?} expand={}", expand_count(path));
    let Some(query) = Query::open() else {
        println!("query open failed");
        return;
    };
    let Some(counter) = query.add(path) else {
        println!("add counter failed: {path}");
        return;
    };
    query.collect();
    std::thread::sleep(std::time::Duration::from_millis(200));
    query.collect();

    let mut size = 0u32;
    let mut count = 0u32;
    let status = unsafe {
        PdhGetFormattedCounterArrayW(counter.handle, PDH_FMT_DOUBLE, &mut size, &mut count, None)
    };
    println!(
        "first status=0x{status:08X} size={size} count={count} item_size={}",
        size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
    );
    if status != PDH_MORE_DATA {
        return;
    }
    let words = (size as usize + size_of::<u64>() - 1) / size_of::<u64>();
    let mut buffer = vec![0u64; words.max(1)];
    let mut size2 = size;
    let mut count2 = 0u32;
    let status2 = unsafe {
        PdhGetFormattedCounterArrayW(
            counter.handle,
            PDH_FMT_DOUBLE,
            &mut size2,
            &mut count2,
            Some(buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W),
        )
    };
    println!("second status=0x{status2:08X} size={size2} count={count2}");
    let items = buffer.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W;
    for index in 0..count2.min(20) as usize {
        unsafe {
            let item = &*items.add(index);
            let name = pwstr_to_string(item.szName);
            let value = item.FmtValue.Anonymous.doubleValue;
            println!("  [{index}] {name:?} = {value}");
        }
    }
}

pub fn expand_count(path: &str) -> usize {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut length = 0u32;
    let status = unsafe {
        PdhExpandWildCardPathW(
            PCWSTR::null(),
            PCWSTR(wide.as_ptr()),
            windows::core::PWSTR::null(),
            &mut length,
            0,
        )
    };
    if status != PDH_MORE_DATA || length == 0 {
        return 0;
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let status = unsafe {
        PdhExpandWildCardPathW(
            PCWSTR::null(),
            PCWSTR(wide.as_ptr()),
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut length,
            0,
        )
    };
    if status != 0 {
        return 0;
    }
    let mut count = 0usize;
    let mut index = 0usize;
    while index < buffer.len() && buffer[index] != 0 {
        let mut end = index;
        while end < buffer.len() && buffer[end] != 0 {
            end += 1;
        }
        count += 1;
        index = end + 1;
    }
    count
}

unsafe fn pwstr_to_string(value: windows::core::PWSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    let mut length = 0usize;
    while *value.0.add(length) != 0 {
        length += 1;
    }
    let slice = std::slice::from_raw_parts(value.0, length);
    String::from_utf16_lossy(slice)
}

