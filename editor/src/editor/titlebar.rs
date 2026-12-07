use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, Div, Pixels, Stateful, Window, WindowControlArea, canvas, point, prelude::*, px,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            HTCAPTION, HTCLIENT, HTCLOSE, HTMAXBUTTON, HTMINBUTTON, WM_NCDESTROY, WM_NCHITTEST,
        },
    },
};

type Regions = Cell<[Option<Bounds<Pixels>>; 4]>;

pub(super) struct NativeTitlebar {
    window: Option<HWND>,
    regions: Rc<Regions>,
}

impl NativeTitlebar {
    pub(super) fn new(window: &Window) -> Self {
        let regions = Rc::new(Cell::new([None; 4]));
        let window = HasWindowHandle::window_handle(window)
            .ok()
            .and_then(|handle| {
                let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                    return None;
                };
                let hwnd = HWND(handle.hwnd.get() as _);
                crate::windows_integration::set_window_icon(hwnd);
                let id = Rc::into_raw(regions.clone()) as usize;
                // GPUI creates the window and this view on the same UI thread.
                if unsafe { SetWindowSubclass(hwnd, Some(hit_test_titlebar), id, 0) }.as_bool() {
                    return Some(hwnd);
                }
                unsafe { drop(Rc::from_raw(id as *const Regions)) };
                None
            });
        Self { window, regions }
    }

    pub(super) fn area(&self, element: Stateful<Div>, area: WindowControlArea) -> Stateful<Div> {
        // GPUI's parent focus handler can cancel native caption mouse-down events.
        let element = element.occlude();
        if self.window.is_none() {
            return element.window_control_area(area);
        }
        let index = match area {
            WindowControlArea::Drag => 0,
            WindowControlArea::Min => 1,
            WindowControlArea::Max => 2,
            WindowControlArea::Close => 3,
        };
        let regions = self.regions.clone();
        element.relative().child(
            canvas(
                move |bounds, _, _| {
                    let mut current = regions.get();
                    current[index] = Some(bounds);
                    regions.set(current);
                },
                |_, (), _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }
}

impl Drop for NativeTitlebar {
    fn drop(&mut self) {
        if let Some(window) = self.window {
            unregister(window, Rc::as_ptr(&self.regions) as usize);
        }
    }
}

fn unregister(window: HWND, id: usize) {
    if unsafe { RemoveWindowSubclass(window, Some(hit_test_titlebar), id) }.as_bool() {
        // The subclass owns one strong reference until it is removed.
        unsafe { drop(Rc::from_raw(id as *const Regions)) };
    }
}

unsafe extern "system" fn hit_test_titlebar(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if message == WM_NCDESTROY {
        unregister(window, id);
    }
    if message != WM_NCHITTEST {
        return unsafe { DefSubclassProc(window, message, wparam, lparam) };
    }

    // The subclass ID points to its live regions. Copy them before
    // calling the next window procedure, which may reenter the app.
    let regions = unsafe { (&*(id as *const Regions)).get() };
    let default_hit = unsafe { DefSubclassProc(window, message, wparam, lparam) };
    if default_hit.0 != HTCLIENT as isize {
        return default_hit;
    }

    let mut pointer = POINT {
        x: i32::from(lparam.0 as i16),
        y: i32::from((lparam.0 >> 16) as i16),
    };
    let dpi = unsafe { GetDpiForWindow(window) };
    if dpi == 0 || !unsafe { ScreenToClient(window, &mut pointer) }.as_bool() {
        return default_hit;
    }
    let to_logical = 96.0 / dpi as f32;
    let pointer = point(
        px(pointer.x as f32 * to_logical),
        px(pointer.y as f32 * to_logical),
    );
    let codes = [HTCAPTION, HTMINBUTTON, HTMAXBUTTON, HTCLOSE];
    for (region, code) in regions.into_iter().zip(codes) {
        if region.is_some_and(|bounds| bounds.contains(&pointer)) {
            return LRESULT(code as isize);
        }
    }
    default_hit
}
