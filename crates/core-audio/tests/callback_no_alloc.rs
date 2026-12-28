//! Kiểm chứng AC Phase 1: hàm xử lý callback âm thanh realtime (`push_interleaved_to_ring`)
//! **tuyệt đối không cấp phát heap** (đo bằng `#[global_allocator]` đếm số lần `alloc`).

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use core_audio::capture::push_interleaved_to_ring;
use rtrb::RingBuffer;

struct CountingAlloc;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

// SAFETY: Ủy quyền trực tiếp cho `System` allocator, chỉ tăng bộ đếm nguyên tử.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Forward đúng layout sang `System::alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: Forward đúng `ptr` và `layout` nhận từ `System::alloc`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[test]
fn audio_callback_performs_zero_heap_allocations() {
    let (mut producer, consumer) = RingBuffer::<f32>::new(4096);
    let dropped = AtomicU64::new(0);
    let stereo_f32 = [0.25_f32; 512];
    let stereo_i16 = [1024_i16; 512];

    let before = ALLOC_COUNT.load(Ordering::SeqCst);
    push_interleaved_to_ring(&stereo_f32, 2, &mut producer, &dropped, |s| s);
    push_interleaved_to_ring(&stereo_i16, 2, &mut producer, &dropped, |s| {
        f32::from(s) / 32768.0
    });
    let after = ALLOC_COUNT.load(Ordering::SeqCst);

    assert_eq!(
        before,
        after,
        "Audio callback must perform 0 heap allocations, saw {}",
        after - before
    );
    assert_eq!(dropped.load(Ordering::Relaxed), 0);
    assert_eq!(consumer.slots(), 512);
}
