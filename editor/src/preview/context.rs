use std::num::NonZeroU32;

use glutin::{
    config::{ConfigSurfaceTypes, ConfigTemplateBuilder},
    context::{
        ContextApi, ContextAttributesBuilder, GlProfile, NotCurrentGlContext,
        PossiblyCurrentContext, PossiblyCurrentGlContext, Version,
    },
    display::{Display, GlDisplay},
    surface::{Surface, SurfaceAttributesBuilder, SurfaceTypeTrait},
};
use raw_window_handle::RawWindowHandle;

const ONE_PIXEL: NonZeroU32 = NonZeroU32::MIN;

pub struct OffscreenContext<S: SurfaceTypeTrait> {
    current: PossiblyCurrentContext,
    _surface: Option<Surface<S>>,
    #[cfg(target_os = "windows")]
    _window: NativeWindow,
}

impl<S: SurfaceTypeTrait> Drop for OffscreenContext<S> {
    fn drop(&mut self) {
        let _ = self.current.make_not_current_in_place();
    }
}

fn attributes(window: Option<RawWindowHandle>) -> glutin::context::ContextAttributes {
    ContextAttributesBuilder::new()
        .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
        .with_profile(GlProfile::Core)
        .build(window)
}

fn load_gl(display: &Display) -> glow::Context {
    unsafe { glow::Context::from_loader_function_cstr(|name| display.get_proc_address(name)) }
}

#[cfg(target_os = "windows")]
use {
    glutin::{display::DisplayApiPreference, surface::WindowSurface},
    raw_window_handle::{RawDisplayHandle, Win32WindowHandle, WindowsDisplayHandle},
    std::num::NonZeroIsize,
    windows::{
        Win32::{
            Foundation::HWND,
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP},
        },
        core::w,
    },
};

#[cfg(target_os = "windows")]
struct NativeWindow(HWND);

#[cfg(target_os = "windows")]
impl Drop for NativeWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[cfg(target_os = "windows")]
pub type PreviewContext = OffscreenContext<WindowSurface>;

#[cfg(target_os = "windows")]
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
        let context = display.create_context(&config, &attributes(Some(handle)))?;
        let surface = display.create_window_surface(
            &config,
            &SurfaceAttributesBuilder::<WindowSurface>::new().build(handle, ONE_PIXEL, ONE_PIXEL),
        )?;
        let current = context.make_current(&surface)?;
        let gl = load_gl(&display);
        Ok((
            OffscreenContext {
                current,
                _surface: Some(surface),
                _window: window,
            },
            gl,
        ))
    }
}

#[cfg(not(target_os = "windows"))]
pub type PreviewContext = OffscreenContext<glutin::surface::PbufferSurface>;

#[cfg(target_os = "linux")]
pub fn create() -> Result<(PreviewContext, glow::Context), Box<dyn std::error::Error>> {
    use glutin::{
        api::egl::{device::Device, display::Display as EglDisplay},
        surface::PbufferSurface,
    };

    let devices = Device::query_devices()?;
    let mut error: Box<dyn std::error::Error> = "没有可用的 EGL 设备".into();
    for device in devices {
        let context = (|| unsafe {
            let display = Display::Egl(EglDisplay::with_device(&device, None)?);
            let template = ConfigTemplateBuilder::new()
                .with_surface_type(ConfigSurfaceTypes::PBUFFER)
                .build();
            let config = display
                .find_configs(template)?
                .next()
                .ok_or("没有可用的 EGL 像素格式")?;
            let context = display.create_context(&config, &attributes(None))?;
            let surface = display.create_pbuffer_surface(
                &config,
                &SurfaceAttributesBuilder::<PbufferSurface>::new().build(ONE_PIXEL, ONE_PIXEL),
            )?;
            let current = context.make_current(&surface)?;
            let gl = load_gl(&display);
            Ok((
                OffscreenContext {
                    current,
                    _surface: Some(surface),
                },
                gl,
            ))
        })();
        match context {
            Ok(context) => return Ok(context),
            Err(reason) => error = reason,
        }
    }
    Err(error)
}

#[cfg(target_os = "macos")]
pub fn create() -> Result<(PreviewContext, glow::Context), Box<dyn std::error::Error>> {
    use glutin::{context::NotCurrentContext, display::DisplayApiPreference};
    use raw_window_handle::{AppKitDisplayHandle, RawDisplayHandle};

    unsafe {
        let display = Display::new(
            RawDisplayHandle::AppKit(AppKitDisplayHandle::new()),
            DisplayApiPreference::Cgl,
        )?;
        let template = ConfigTemplateBuilder::new().build();
        let config = display
            .find_configs(template)?
            .next()
            .ok_or("没有可用的 CGL 像素格式")?;
        let NotCurrentContext::Cgl(context) = display.create_context(&config, &attributes(None))?
        else {
            return Err("无法创建 CGL 上下文".into());
        };
        let current = PossiblyCurrentContext::Cgl(context.make_current_surfaceless()?);
        let gl = load_gl(&display);
        Ok((
            OffscreenContext {
                current,
                _surface: None,
            },
            gl,
        ))
    }
}
