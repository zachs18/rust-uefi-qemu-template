#![no_main]
#![no_std]
#![feature(abi_efiapi)]

extern crate alloc;

use core::arch::asm;

use log::{info, warn};
use uefi::{
    prelude::*,
    proto::console::gop::{GraphicsOutput, PixelFormat},
    table::boot::{OpenProtocolAttributes, OpenProtocolParams},
};

#[entry]
fn main(image_handle: Handle, system_table: SystemTable<Boot>) -> Status {
    real_main(image_handle, system_table) // rust-analyzer proc-macro shenanigans
}

unsafe fn write_fb(color: u32, ptr: *mut u32, stride: usize, height: usize) -> Option<()> {
    let size: u32 = stride.checked_mul(height)?.try_into().ok()?;
    asm!(
        "rep stosd",
        in("eax") color,
        inout("rdi") ptr => _,
        inout("ecx") size => _,
    );
    Some(())
}

unsafe fn copy_fb(src: *const u32, dst: *mut u32, stride: usize, height: usize) -> Option<()> {
    let size: u32 = stride.checked_mul(height)?.try_into().ok()?;
    asm!(
        "rep movsd",
        inout("rsi") src => _,
        inout("rdi") dst => _,
        inout("ecx") size => _,
    );
    Some(())
}

fn real_main(_image_handle: Handle, mut system_table: SystemTable<Boot>) -> Status {
    uefi_services::init(&mut system_table).unwrap();
    let x = alloc::vec![0u8; 102400];
    info!("Hello world!");

    let gop_handle = system_table
        .boot_services()
        .get_handle_for_protocol::<GraphicsOutput>()
        .expect("uefi graphics protocol not supported");

    let mut gop = unsafe {
        system_table
            .boot_services()
            .open_protocol::<GraphicsOutput>(
                OpenProtocolParams {
                    handle: gop_handle,
                    agent: _image_handle,
                    controller: None,
                },
                OpenProtocolAttributes::GetProtocol,
            )
            .expect("failed to open Graphics Output Protocol")
    };

    let mode = gop
        .modes()
        .find(|mode| {
            let info = mode.info();
            info.resolution().1 >= 640 && info.pixel_format() == PixelFormat::Bgr
        })
        .expect("No BGR mode at least 1024px wide");

    gop.set_mode(&mode).expect("failed to change mode");

    let mode = gop.current_mode_info();
    let mut fb = gop.frame_buffer();
    match mode.pixel_format() {
        PixelFormat::Bgr => { /* good */ }
        fmt => {
            warn!("pixel format must be Bgr, not {:?}", fmt);
            return Status::ABORTED;
        }
    }

    let ptr: *mut u32 = fb.as_mut_ptr().cast();
    let stride = mode.stride();
    let (width, height) = mode.resolution();
    let centerx = width / 2;
    let centery = height / 2;

    let mut back_buffer = alloc::vec![0u32; stride * height];

    for _ in 0..10 {
        let mut colors =
            core::iter::repeat([0x00_00_00_ff_u32, 0x00_00_ff_00, 0x00_ff_00_00]).flatten();

        for j in 1..=10 {
            back_buffer.fill(0);

            let startx = (centerx * (10 - j)) / 10;
            let endx = width - startx;

            let starty = (centery * (10 - j)) / 10;
            let endy = height - starty;

            let color = colors.next().unwrap();

            for y in starty..endy {
                let slice = &mut back_buffer[y * stride..][startx..endx];
                slice.fill(color);
            }

            unsafe {
                copy_fb(back_buffer.as_ptr(), ptr, stride, height);
            }
            system_table.boot_services().stall(100_000);
        }

        #[cfg(any())]
        for color in [] {
            #[cfg(any())]
            unsafe {
                for row in 0..height {
                    let ptr = ptr.add(stride * row);
                    for col in 0..width {
                        ptr.add(col).write(color);
                    }
                }
            }
            unsafe {
                let Some(..) = write_fb(color, ptr, stride, height) else {
                    warn!("screen too big");
                    return Status::ABORTED;
                };
            }
            info!("{width}x{height}");
            system_table.boot_services().stall(1_000_000);
        }
    }

    Status::SUCCESS
}
