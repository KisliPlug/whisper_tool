//! The processor of the computer.

use std::num::NonZero;
use std::thread;

/// Cores that the program may use. For heavy arithmetic they count more than hardware threads: it does not get faster
/// on the second thread of a core. At least 1 of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cores {
    pub all: usize,
    /// Without the slow cores that some processors have beside the fast ones.
    pub fast: usize,
}

impl Cores {
    fn limited_to(self, threads: usize) -> Self {
        let limit = |cores: usize| cores.clamp(1, threads);
        Self { all: limit(self.all), fast: limit(self.fast) }
    }
}

pub fn cores() -> Cores {
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    count_cores().unwrap_or(Cores { all: threads, fast: threads }).limited_to(threads)
}

/// `None` when the system does not tell.
#[cfg(windows)]
fn count_cores() -> Option<Cores> {
    count_classes(&classes_of_cores())
}

#[cfg(windows)]
fn count_classes(classes: &[u8]) -> Option<Cores> {
    let highest = classes.iter().max()?;
    Some(Cores { all: classes.len(), fast: classes.iter().filter(|class| *class == highest).count() })
}

/// One number for every core, the same for all of them on most processors. Faster cores have a higher one.
#[cfg(windows)]
fn classes_of_cores() -> Vec<u8> {
    use std::ptr;

    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore,
        SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX as Record,
    };

    let mut size = 0;
    // SAFETY: with a size of 0 the call writes nothing but the size it needs.
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, ptr::null_mut(), &raw mut size) };
    // The records have different lengths. Words of 8 bytes give them the alignment they need.
    let mut memory = vec![0_u64; (size as usize).div_ceil(size_of::<u64>())];
    let records = memory.as_mut_ptr().cast::<Record>();
    // SAFETY: the memory has at least `size` bytes.
    let filled = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, records, &raw mut size) };
    let mut classes = Vec::new();
    let mut position = 0;
    while filled != 0 && position < size as usize {
        // SAFETY: the records lie one after the other in the first `size` bytes, and all of them describe a core.
        let (length, class) = unsafe {
            let record = records.byte_add(position);
            ((*record).Size, (*record).Anonymous.Processor.EfficiencyClass)
        };
        classes.push(class);
        position += length as usize;
    }
    classes
}

/// `None` when the system does not tell.
#[cfg(not(windows))]
fn count_cores() -> Option<Cores> {
    let all = count_cores_in("/sys/devices/system/cpu/online")?;
    // Intel's processors with slow cores have this list of the fast ones. On others all cores count as fast.
    let fast = count_cores_in("/sys/devices/cpu_core/cpus").unwrap_or(all);
    Some(Cores { all, fast })
}

/// The file is a list of hardware threads.
#[cfg(not(windows))]
fn count_cores_in(file: &str) -> Option<usize> {
    use std::collections::HashSet;
    use std::fs;

    // Every hardware thread names all threads of its core, so the threads of one core have the same text.
    let cores: HashSet<String> = numbers_in(&fs::read_to_string(file).ok()?)
        .map(|thread| format!("/sys/devices/system/cpu/cpu{thread}/topology/core_cpus_list"))
        .filter_map(|file| fs::read_to_string(file).ok())
        .collect();
    (!cores.is_empty()).then_some(cores.len())
}

/// Reads a list of the system such as `0-3,8`.
#[cfg(any(not(windows), test))]
fn numbers_in(list: &str) -> impl Iterator<Item = usize> {
    let range = |part: &str| {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        Some(first.parse().ok()?..=last.parse().ok()?)
    };
    list.trim().split(',').filter_map(range).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cores_of_this_computer_are_counted() {
        let counted = count_cores().unwrap();
        assert!(1 <= counted.fast && counted.fast <= counted.all, "{counted:?}");
        assert_eq!(cores(), counted.limited_to(thread::available_parallelism().unwrap().get()));
    }

    #[test]
    fn no_more_cores_count_than_the_program_may_have() {
        let cores = Cores { all: 14, fast: 6 };
        assert_eq!(cores.limited_to(20), cores);
        assert_eq!(cores.limited_to(8), Cores { all: 8, fast: 6 });
        assert_eq!(cores.limited_to(1), Cores { all: 1, fast: 1 });
        assert_eq!(Cores { all: 0, fast: 0 }.limited_to(4), Cores { all: 1, fast: 1 });
    }

    #[test]
    #[cfg(windows)]
    fn faster_cores_have_a_higher_class() {
        assert_eq!(count_classes(&[1, 1, 0, 0, 0]), Some(Cores { all: 5, fast: 2 }));
        assert_eq!(count_classes(&[0, 0, 0]), Some(Cores { all: 3, fast: 3 }));
        assert_eq!(count_classes(&[]), None);
    }

    #[test]
    fn lists_of_the_system_are_read() {
        let numbers = |list| numbers_in(list).collect::<Vec<_>>();
        assert_eq!(numbers("0-3,8\n"), [0, 1, 2, 3, 8]);
        assert_eq!(numbers("5"), [5]);
        assert!(numbers("\n").is_empty());
    }
}
