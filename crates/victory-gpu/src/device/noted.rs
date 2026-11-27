//! The device's creating methods as the title calls them, each with a note
//! ([`crate::calls`]) of what was asked for and what it gave back: the last
//! of them are in a crash's report.

use std::ffi::c_void;

use crate::calls::{What, note};
use crate::object::{HRESULT, Iid, This};
use crate::pipeline::{self, ComputeHead, GraphicsHead, StreamDesc};
use crate::resource::{self, HeapDesc, HeapProperties, ResourceDesc};

/// A resource description's width (bytes for a buffer), format and
/// dimension, read where D3D12 lays them out.
fn described(desc: *const ResourceDesc) -> [u64; 3] {
    let d = desc.cast::<u8>();
    if d.is_null() {
        return [0; 3];
    }
    // SAFETY: the title's D3D12_RESOURCE_DESC: dimension at 0, width at 16, format at 32.
    unsafe {
        [
            d.add(16).cast::<u64>().read_unaligned(),
            u64::from(d.add(32).cast::<u32>().read_unaligned()),
            u64::from(d.cast::<u32>().read_unaligned()),
        ]
    }
}

/// The object a creation handed out, as an address.
fn made(out: *mut This) -> u64 {
    // SAFETY: the title's out pointer, read only when given.
    if out.is_null() {
        0
    } else {
        unsafe { out.read() as u64 }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) extern "system" fn create_committed(
    this: This,
    heap: *const HeapProperties,
    heap_flags: u32,
    desc: *const ResourceDesc,
    state: u32,
    clear: *const c_void,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let hr = resource::create_committed(this, heap, heap_flags, desc, state, clear, iid, out);
    note(What::Committed, hr as u32, described(desc));
    hr
}

#[allow(clippy::too_many_arguments)]
pub(super) extern "system" fn create_committed3(
    this: This,
    heap: *const HeapProperties,
    heap_flags: u32,
    desc: *const ResourceDesc,
    layout: u32,
    clear: *const c_void,
    protected: This,
    castable_count: u32,
    castable: *const u32,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let hr = resource::create_committed3(
        this,
        heap,
        heap_flags,
        desc,
        layout,
        clear,
        protected,
        castable_count,
        castable,
        iid,
        out,
    );
    note(What::Committed, hr as u32, described(desc));
    hr
}

#[allow(clippy::too_many_arguments)]
pub(super) extern "system" fn create_placed(
    this: This,
    heap: This,
    offset: u64,
    desc: *const ResourceDesc,
    state: u32,
    clear: *const c_void,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let hr = resource::create_placed(this, heap, offset, desc, state, clear, iid, out);
    let [bytes, format, _] = described(desc);
    note(What::Placed, hr as u32, [bytes, format, offset]);
    hr
}

pub(super) extern "system" fn create_at_address(
    this: This,
    address: u64,
    desc: *const ResourceDesc,
    layout: u32,
    clear: *const c_void,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let hr = resource::create_at_address(this, address, desc, layout, clear, iid, out);
    let [bytes, format, _] = described(desc);
    note(What::AtAddress, hr as u32, [bytes, format, address]);
    hr
}

pub(super) extern "system" fn create_heap(
    this: This,
    desc: *const HeapDesc,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let hr = resource::create_heap(this, desc, iid, out);
    let d = desc.cast::<u8>();
    // SAFETY: the title's D3D12_HEAP_DESC, read when given: size at 0, flags at 40.
    let (bytes, flags) = if d.is_null() {
        (0, 0)
    } else {
        unsafe {
            (
                d.cast::<u64>().read_unaligned(),
                u64::from(d.add(40).cast::<u32>().read_unaligned()),
            )
        }
    };
    note(What::Heap, hr as u32, [bytes, flags, 0]);
    hr
}

pub(super) extern "system" fn create_graphics(
    this: This,
    desc: *const GraphicsHead,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let hr = pipeline::create_graphics(this, desc, iid, out);
    note(What::Pipeline, hr as u32, [0, made(out), 0]);
    hr
}

pub(super) extern "system" fn create_compute(
    this: This,
    desc: *const ComputeHead,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let hr = pipeline::create_compute(this, desc, iid, out);
    note(What::Pipeline, hr as u32, [1, made(out), 0]);
    hr
}

pub(super) extern "system" fn create_compute_x(
    this: This,
    desc: *const ComputeHead,
    extensions: u32,
    extended: *const u8,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let hr = pipeline::create_compute_x(this, desc, extensions, extended, iid, out);
    note(What::Pipeline, hr as u32, [1, made(out), 0]);
    hr
}

pub(super) extern "system" fn create_stream(
    this: This,
    desc: *const StreamDesc,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let hr = pipeline::create_stream(this, desc, iid, out);
    note(What::Pipeline, hr as u32, [2, made(out), 0]);
    hr
}
