use std::num::{NonZeroIsize, NonZeroU32};

use glutin::{
    config::{ConfigSurfaceTypes, ConfigTemplateBuilder},
    context::{
        ContextApi, ContextAttributesBuilder, GlProfile, NotCurrentGlContext,
        PossiblyCurrentContext, PossiblyCurrentGlContext, Version,
    },
    display::{Display, DisplayApiPreference, GlDisplay},
    surface::{Surface, SurfaceAttributesBuilder, WindowSurface},
};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
use windows::{
    Win32::{
        Foundation::HWND,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP},
    },
    core::w,
};

const ONE_PIXEL: NonZeroU32 = NonZeroU32::MIN;

pub struct PreviewContext {
    current: PossiblyCurrentContext,
    _surface: Surface<WindowSurface>,
    _window: NativeWindow,
}

impl Drop for PreviewContext {
    fn drop(&mut self) {
        let _ = self.current.make_not_current_in_place();
    }
}

struct NativeWindow(HWND);

impl Drop for NativeWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn attributes(window: RawWindowHandle) -> glutin::context::ContextAttributes {
    ContextAttributesBuilder::new()
        .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
        .with_profile(GlProfile::Core)
        .build(Some(window))
}

fn load_gl(display: &Display) -> glow::Context {
    unsafe { glow::Context::from_loader_function_cstr(|name| display.get_proc_address(name)) }
}

pub fn create() -> Result<(PreviewContext, glow::Context), Box<dyn std::error::Error>> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        // WGL needs its own drawable. GPUI owns the editor window and its Direct3D swap chain.
        let window = NativeWindow(CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(module.into()),
            None,
        )?);
        let mut handle = Win32WindowHandle::new(NonZeroIsize::new(window.0.0 as isize).unwrap());
        handle.hinstance = NonZeroIsize::new(module.0 as isize);
        let handle = RawWindowHandle::Win32(handle);
        let display = Display::new(
            RawDisplayHandle::Windows(WindowsDisplayHandle::new()),
            DisplayApiPreference::Wgl(Some(handle)),
        )?;
        let template = ConfigTemplateBuilder::new()
            .with_surface_type(ConfigSurfaceTypes::WINDOW)
            .compatible_with_native_window(handle)
            .build();
        let config = display
            .find_configs(template)?
            .next()
            .ok_or("没有可用的 WGL 像素格式")?;
        let context = display.create_context(&config, &attributes(handle))?;
        let surface = display.create_window_surface(
            &config,
            &SurfaceAttributesBuilder::<WindowSurface>::new().build(handle, ONE_PIXEL, ONE_PIXEL),
        )?;
        let current = context.make_current(&surface)?;
        let gl = load_gl(&display);
        Ok((
            PreviewContext {
                current,
                _surface: surface,
                _window: window,
            },
            gl,
        ))
    }
}
