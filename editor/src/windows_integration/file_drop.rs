use std::{cell::RefCell, ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr};

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{DRAGDROP_E_NOTREGISTERED, E_HANDLE, HWND, POINTL},
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL},
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget,
                IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::Shell::{DragQueryFileW, HDROP},
    },
    core::{Error, Ref, Result, implement},
};

use crate::chart;

pub fn install_file_drop(window: &Window, open: impl Fn(PathBuf) + 'static) -> Result<()> {
    let handle = HasWindowHandle::window_handle(window).map_err(|_| Error::from(E_HANDLE))?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err(Error::from(E_HANDLE));
    };
    let hwnd = HWND(handle.hwnd.get() as _);
    let target: IDropTarget = FileDrop {
        path: RefCell::new(None),
        open: Box::new(open),
    }
    .into();
    unsafe {
        // GPUI 0.2.2 dereferences the shell's CF_HDROP handle before passing it to DragQueryFileW.
        if let Err(error) = RevokeDragDrop(hwnd)
            && error.code() != DRAGDROP_E_NOTREGISTERED
        {
            return Err(error);
        }
        RegisterDragDrop(hwnd, &target)
    }
}

#[implement(IDropTarget)]
struct FileDrop {
    path: RefCell<Option<PathBuf>>,
    open: Box<dyn Fn(PathBuf)>,
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for FileDrop_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.path.replace(first_chart(data.ok()?));
        unsafe { *effect = self.effect(*effect) };
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe { *effect = self.effect(*effect) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.path.take();
        Ok(())
    }

    fn Drop(
        &self,
        _: Ref<'_, IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe { *effect = self.effect(*effect) };
        let path = self.path.take();
        if unsafe { *effect } == DROPEFFECT_COPY
            && let Some(path) = path
        {
            (self.open)(path);
        }
        Ok(())
    }
}

impl FileDrop {
    fn effect(&self, allowed: DROPEFFECT) -> DROPEFFECT {
        if allowed.contains(DROPEFFECT_COPY) && self.path.borrow().is_some() {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    }
}

fn first_chart(data: &IDataObject) -> Option<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        let mut medium = data.GetData(&format).ok()?;
        let path = if medium.tymed == TYMED_HGLOBAL.0 as u32 && !medium.u.hGlobal.is_invalid() {
            let handle = HDROP(medium.u.hGlobal.0);
            (0..DragQueryFileW(handle, u32::MAX, None)).find_map(|index| {
                let length = DragQueryFileW(handle, index, None);
                let mut wide = vec![0; length as usize + 1];
                let read = DragQueryFileW(handle, index, Some(&mut wide)) as usize;
                let path = PathBuf::from(OsString::from_wide(&wide[..read]));
                chart::accepts_drop(&path).then_some(path)
            })
        } else {
            None
        };
        ReleaseStgMedium(&mut medium);
        path
    }
}
