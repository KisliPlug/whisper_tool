//! The processor of the computer.

use std::num::NonZero;
use std::thread;

/// Cores for heavy arithmetic, which does not get faster on the second hardware thread of a core. At least 1.
pub fn physical_cores() -> usize {
    let hardware_threads = thread::available_parallelism().map_or(1, NonZero::get);
    count_cores().map_or(hardware_threads, |cores| cores.clamp(1, hardware_threads))
}

/// `None` when the system does not tell.
#[cfg(windows)]
fn count_cores() -> Option<usize> {
    use std::ptr;

    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformation, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
    };

    let mut size = 0;
    // SAFETY: with a size of 0 the call writes nothing but the size it needs.
    unsafe { GetLogicalProcessorInformation(ptr::null_mut(), &raw mut size) };
    let length = size as usize / size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
    let mut records = vec![SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default(); length];
    // SAFETY: `size` is the size of `records` in bytes.
    let filled = unsafe { GetLogicalProcessorInformation(records.as_mut_ptr(), &raw mut size) };
    let cores = records.iter().filter(|record| record.Relationship == RelationProcessorCore).count();
    (filled != 0).then_some(cores)
}

/// `None` when the system does not tell.
#[cfg(not(windows))]
fn count_cores() -> Option<usize> {
    use std::collections::HashSet;
    use std::fs;

    let processors = fs::read_dir("/sys/devices/system/cpu").ok()?;
    // Every hardware thread names all threads of its core, so the threads of one core have the same text.
    let cores: HashSet<String> = processors
        .filter_map(|entry| fs::read_to_string(entry.ok()?.path().join("topology/core_cpus_list")).ok())
        .collect();
    (!cores.is_empty()).then_some(cores.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_threads_of_a_core_count_once() {
        let cores = count_cores().unwrap();
        let hardware_threads = thread::available_parallelism().unwrap().get();
        assert_eq!(physical_cores(), cores.min(hardware_threads));
        assert!(cores >= 1);
    }
}
