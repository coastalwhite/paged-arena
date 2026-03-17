use std::alloc::{Layout, alloc, dealloc};
use std::cell::Cell;
use std::num::NonZeroUsize;
use std::ptr::NonNull;

#[derive(Default)]
pub struct Arena {
    current: Cell<Option<NonNull<PageHeader>>>,
    alloc_offset: Cell<usize>,
    alloc_num_units: Cell<usize>,
}

pub struct PageHeader {
    prev_page_ptr: Option<NonNull<PageHeader>>,
    num_units: NonZeroUsize,
}

const PAGE_UNIT_SIZE: usize = 4096;
const PAGE_ALIGN: usize = 4096;
const PAGE_MIN_UNITS: usize = 16;

impl Drop for Arena {
    fn drop(&mut self) {
        self.reset();
    }
}

impl Arena {
    pub fn new() -> Self {
        Self {
            current: Cell::new(None),
            alloc_offset: Cell::new(0),
            alloc_num_units: Cell::new(0),
        }
    }

    #[inline(never)]
    unsafe fn fresh_allocation(&self, num_units: NonZeroUsize) {
        let header = PageHeader {
            prev_page_ptr: self.current.get(),
            num_units,
        };

        let alloc_size = PAGE_UNIT_SIZE.strict_mul(num_units.get());
        let layout = Layout::from_size_align(alloc_size, PAGE_ALIGN).unwrap();
        let ptr = unsafe { alloc(layout) };

        let ptr = NonNull::new(ptr).unwrap().cast();
        unsafe { ptr.write(header) };
        self.current.set(Some(ptr));
        self.alloc_offset.set(size_of::<PageHeader>());
        self.alloc_num_units.set(num_units.get());
    }

    pub fn add<'a, T>(&'a self, item: T) -> &'a mut T {
        const {
            assert!(align_of::<T>() <= PAGE_ALIGN);
            assert!(size_of::<T>() <= usize::MAX / PAGE_UNIT_SIZE);
        }

        let mut alloc_offset = self.alloc_offset.get().next_multiple_of(align_of::<T>());
        if alloc_offset + size_of::<T>() > self.alloc_num_units.get() * PAGE_UNIT_SIZE {
            let num_units = const {
                let item_min_alloc_offset = size_of::<PageHeader>()
                    .checked_next_multiple_of(align_of::<T>())
                    .expect("Allocation overflow")
                    .checked_add(size_of::<T>())
                    .expect("Allocation overflow");
                let item_min_num_units = item_min_alloc_offset.div_ceil(PAGE_UNIT_SIZE);
                NonZeroUsize::new(if item_min_num_units > PAGE_MIN_UNITS {
                    item_min_num_units
                } else {
                    PAGE_MIN_UNITS
                })
                .unwrap()
            };
            unsafe { self.fresh_allocation(num_units) };
            alloc_offset = const {
                size_of::<PageHeader>()
                    .checked_next_multiple_of(align_of::<T>())
                    .expect("Allocation overflow")
            };
        }

        self.alloc_offset.set(alloc_offset + size_of::<T>());

        debug_assert!(self.alloc_offset.get() <= self.alloc_num_units.get() * PAGE_UNIT_SIZE);
        let page_header_ptr = unsafe { self.current.get().unwrap_unchecked() };
        let ptr = page_header_ptr.cast::<u8>();
        let ptr = unsafe { ptr.add(alloc_offset) };
        let mut ptr = ptr.cast::<T>();
        debug_assert!(ptr.is_aligned());
        unsafe { ptr.write(item) };
        unsafe { ptr.as_mut() }
    }

    pub fn extend<'a, T>(&'a self, items: Vec<T>) -> &'a mut [T] {
        const {
            assert!(align_of::<T>() <= PAGE_ALIGN);
            assert!(size_of::<T>() <= usize::MAX / PAGE_UNIT_SIZE);
        }

        let mut alloc_offset = self.alloc_offset.get().next_multiple_of(align_of::<T>());
        if alloc_offset + size_of::<T>().strict_mul(items.len())
            > self.alloc_num_units.get() * PAGE_UNIT_SIZE
        {
            let num_units = {
                let item_min_alloc_offset = size_of::<PageHeader>()
                    .checked_next_multiple_of(align_of::<T>())
                    .expect("Allocation overflow")
                    .checked_add(size_of::<T>() * items.len())
                    .expect("Allocation overflow");
                let item_min_num_units = item_min_alloc_offset.div_ceil(PAGE_UNIT_SIZE);
                NonZeroUsize::new(if item_min_num_units > PAGE_MIN_UNITS {
                    item_min_num_units
                } else {
                    PAGE_MIN_UNITS
                })
                .unwrap()
            };
            unsafe { self.fresh_allocation(num_units) };
            alloc_offset = const {
                size_of::<PageHeader>()
                    .checked_next_multiple_of(align_of::<T>())
                    .expect("Allocation overflow")
            };
        }

        self.alloc_offset
            .set(alloc_offset + size_of::<T>().strict_mul(items.len()));
        debug_assert!(self.alloc_offset.get() <= self.alloc_num_units.get() * PAGE_UNIT_SIZE);

        let len = items.len();
        let page_header_ptr = unsafe { self.current.get().unwrap_unchecked() };
        let ptr = page_header_ptr.cast::<u8>();
        let ptr = unsafe { ptr.add(alloc_offset) };
        let ptr = ptr.cast::<T>();
        debug_assert!(ptr.is_aligned());

        for (i, item) in items.into_iter().enumerate() {
            unsafe { ptr.add(i).write(item) };
        }

        unsafe { std::slice::from_raw_parts_mut(ptr.as_ptr(), len) }
    }

    pub fn reset(&mut self) {
        let mut ptr = self.current.get();
        while let Some(header_ptr) = ptr {
            let PageHeader {
                prev_page_ptr,
                num_units,
            } = *unsafe { header_ptr.as_ref() };

            let num_units = num_units.get();
            let alloc_size = unsafe { PAGE_UNIT_SIZE.unchecked_mul(num_units) };
            unsafe {
                dealloc(
                    header_ptr.as_ptr().cast::<u8>(),
                    Layout::from_size_align_unchecked(alloc_size, PAGE_ALIGN),
                )
            }
            ptr = prev_page_ptr;
        }
        self.current.set(None);
        self.alloc_offset.set(0);
        self.alloc_num_units.set(0);
    }
}
