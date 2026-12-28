//! libretro OpenGL hardware rendering (ADR 0003): a Core that asks for it with `SET_HW_RENDER`
//! draws into a framebuffer object of the host's, in an OpenGL context of its own, which shares
//! nothing with the frontend's. Each frame it draws is copied into a texture that the host hands to
//! the frontend ([`SharedPicture`], ADR 0026). Where the host can't, the frame is read back into a
//! [`Frame`] (`Rgba32`), which the frontend shows like any other.
//!
//! Windows and contexts are the frontend's, behind [`GlHost`]; this module makes the few OpenGL
//! calls the libretro protocol needs (the FBO, reading a frame back) through function pointers
//! the host looks up.

use std::ffi::{CStr, c_void};
use std::fmt;

use super::callbacks;
use super::ffi::{HwContextResetFn, HwGetProcAddressFn, ProcAddress};
use super::{AvInfo, Frame, PixelFormat, Video};

/// The OpenGL context a Core asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlRequest {
    /// A core profile context (`RETRO_HW_CONTEXT_OPENGL_CORE`); else a compatibility one.
    pub core_profile: bool,
    /// The version of a core profile context; 0.0 for a compatibility one, which gets the
    /// newest version the driver has.
    pub major: u32,
    pub minor: u32,
}

impl fmt::Display for GlRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.core_profile {
            write!(f, "OpenGL {}.{} core", self.major, self.minor)
        } else {
            write!(f, "OpenGL compatibility")
        }
    }
}

/// The frontend's side of OpenGL rendering: the Core's context and the frontend's own. Without
/// one, Cores are refused hardware rendering.
pub trait GlHost {
    /// Creates the Core's context as `request` asks; it needn't share objects with the frontend's.
    fn create_context(&mut self, request: GlRequest) -> Result<(), String>;
    /// Makes the Core's context current.
    fn make_core_current(&mut self);
    /// Makes the frontend's own context current again.
    fn make_frontend_current(&mut self);
    /// The platform's OpenGL loader (`SDL_GL_GetProcAddress`, `glXGetProcAddressARB`): callable
    /// from any thread, for as long as the host lives.
    fn loader(&self) -> HwGetProcAddressFn;
    /// The address of the OpenGL function `name`, `None` if there is none.
    fn proc_address(&self, name: &CStr) -> ProcAddress {
        // SAFETY: `name` is NUL-terminated, all the loader asks.
        unsafe { self.loader()(name.as_ptr()) }
    }
    /// Hands `texture`, a texture of the Core's context, which is current, to the frontend. `Err`
    /// says why this host can't: the Core's frames are read back then.
    fn share(&mut self, _texture: u32) -> Result<Box<dyn SharedPicture>, String> {
        Err("this host reads frames back".into())
    }
    /// Destroys the Core's context, leaving the frontend's current.
    fn destroy_context(&mut self);
}

/// A texture of the Core's context that the frontend can draw from its own.
pub trait SharedPicture {
    /// No two pictures have the same.
    fn number(&self) -> u64;
    /// Makes `texture`, a texture of the current context, show this picture from now on, with
    /// everything the Core draws into it later.
    fn show_in(&self, texture: u32) -> Result<(), String>;
}

/// What a Core asked for in `SET_HW_RENDER`.
#[derive(Clone, Copy, Debug)]
pub(super) struct HwRequest {
    pub gl: GlRequest,
    pub depth: bool,
    pub stencil: bool,
    pub bottom_left_origin: bool,
    pub context_reset: Option<HwContextResetFn>,
    pub context_destroy: Option<HwContextResetFn>,
}

type GLenum = u32;
type GLuint = u32;
type GLint = i32;
type GLsizei = i32;

const GL_TEXTURE_2D: GLenum = 0x0DE1;
const GL_RGBA: GLenum = 0x1908;
const GL_RGBA8: GLint = 0x8058;
const GL_UNSIGNED_BYTE: GLenum = 0x1401;
const GL_TEXTURE_MAG_FILTER: GLenum = 0x2800;
const GL_TEXTURE_MIN_FILTER: GLenum = 0x2801;
const GL_TEXTURE_WRAP_S: GLenum = 0x2802;
const GL_TEXTURE_WRAP_T: GLenum = 0x2803;
const GL_LINEAR: GLint = 0x2601;
const GL_CLAMP_TO_EDGE: GLint = 0x812F;
const GL_FRAMEBUFFER: GLenum = 0x8D40;
const GL_READ_FRAMEBUFFER: GLenum = 0x8CA8;
const GL_READ_FRAMEBUFFER_BINDING: GLenum = 0x8CAA;
const GL_DRAW_FRAMEBUFFER: GLenum = 0x8CA9;
const GL_DRAW_FRAMEBUFFER_BINDING: GLenum = 0x8CA6;
const GL_TEXTURE_BINDING_2D: GLenum = 0x8069;
const GL_NEAREST: GLenum = 0x2600;
const GL_SCISSOR_TEST: GLenum = 0x0C11;
const GL_PIXEL_UNPACK_BUFFER: GLenum = 0x88EC;
const GL_PIXEL_UNPACK_BUFFER_BINDING: GLenum = 0x88EF;
const GL_FRAMEBUFFER_COMPLETE: GLenum = 0x8CD5;
const GL_COLOR_ATTACHMENT0: GLenum = 0x8CE0;
const GL_DEPTH_ATTACHMENT: GLenum = 0x8D00;
const GL_DEPTH_STENCIL_ATTACHMENT: GLenum = 0x821A;
const GL_RENDERBUFFER: GLenum = 0x8D41;
const GL_DEPTH_COMPONENT24: GLenum = 0x81A6;
const GL_DEPTH24_STENCIL8: GLenum = 0x88F0;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_PIXEL_PACK_BUFFER: GLenum = 0x88EB;
const GL_PIXEL_PACK_BUFFER_BINDING: GLenum = 0x88ED;
const GL_PACK_ROW_LENGTH: GLenum = 0x0D02;
const GL_PACK_SKIP_ROWS: GLenum = 0x0D03;
const GL_PACK_SKIP_PIXELS: GLenum = 0x0D04;
const GL_PACK_ALIGNMENT: GLenum = 0x0D05;

/// Declares `struct Gl`, the OpenGL functions a module calls, and how to look them up.
macro_rules! gl_functions {
    ($($field:ident = $name:literal: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        /// The OpenGL functions this module calls.
        struct Gl {
            $($field: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
        }

        impl Gl {
            /// Looks up every function, or names the first one missing.
            ///
            /// # Safety
            /// `lookup` returns OpenGL's own function for each name, or `None`.
            unsafe fn load(lookup: impl Fn(&CStr) -> ProcAddress) -> Result<Gl, String> {
                Ok(Gl {
                    $($field: {
                        let f = lookup($name).ok_or_else(|| format!("no {}", $name.to_string_lossy()))?;
                        // SAFETY: `lookup` returned OpenGL's `$name`, whose C signature this
                        // field's type spells out (the caller's contract).
                        unsafe {
                            std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn($($arg),*) $(-> $ret)?>(f)
                        }
                    },)*
                })
            }
        }
    };
}
pub(crate) use gl_functions;

gl_functions! {
    gen_textures = c"glGenTextures": fn(GLsizei, *mut GLuint);
    delete_textures = c"glDeleteTextures": fn(GLsizei, *const GLuint);
    bind_texture = c"glBindTexture": fn(GLenum, GLuint);
    tex_image_2d = c"glTexImage2D":
        fn(GLenum, GLint, GLint, GLsizei, GLsizei, GLint, GLenum, GLenum, *const c_void);
    tex_parameter_i = c"glTexParameteri": fn(GLenum, GLenum, GLint);
    gen_framebuffers = c"glGenFramebuffers": fn(GLsizei, *mut GLuint);
    delete_framebuffers = c"glDeleteFramebuffers": fn(GLsizei, *const GLuint);
    bind_framebuffer = c"glBindFramebuffer": fn(GLenum, GLuint);
    framebuffer_texture_2d = c"glFramebufferTexture2D": fn(GLenum, GLenum, GLenum, GLuint, GLint);
    check_framebuffer_status = c"glCheckFramebufferStatus": fn(GLenum) -> GLenum;
    gen_renderbuffers = c"glGenRenderbuffers": fn(GLsizei, *mut GLuint);
    delete_renderbuffers = c"glDeleteRenderbuffers": fn(GLsizei, *const GLuint);
    bind_renderbuffer = c"glBindRenderbuffer": fn(GLenum, GLuint);
    renderbuffer_storage = c"glRenderbufferStorage": fn(GLenum, GLenum, GLsizei, GLsizei);
    framebuffer_renderbuffer = c"glFramebufferRenderbuffer": fn(GLenum, GLenum, GLenum, GLuint);
    blit_framebuffer = c"glBlitFramebuffer":
        fn(GLint, GLint, GLint, GLint, GLint, GLint, GLint, GLint, u32, GLenum);
    is_enabled = c"glIsEnabled": fn(GLenum) -> u8;
    enable = c"glEnable": fn(GLenum);
    disable = c"glDisable": fn(GLenum);
    clear_color = c"glClearColor": fn(f32, f32, f32, f32);
    clear = c"glClear": fn(u32);
    get_integer_v = c"glGetIntegerv": fn(GLenum, *mut GLint);
    bind_buffer = c"glBindBuffer": fn(GLenum, GLuint);
    pixel_store_i = c"glPixelStorei": fn(GLenum, GLint);
    read_pixels = c"glReadPixels": fn(GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, *mut c_void);
}

/// Runs `f` on the installed host; `None` without one.
fn host<R>(f: impl FnOnce(&mut (dyn GlHost + 'static)) -> R) -> Option<R> {
    callbacks::with(|s| s.gl_host.as_mut().map(|h| f(h.as_mut()))).flatten()
}

/// A Core's running OpenGL rendering: its context (the host's), and the FBO it draws into.
pub(super) struct Hw {
    gl: Gl,
    request: HwRequest,
    fbo: Fbo,
    /// The size the FBO was last made, or tried, at.
    asked: (u32, u32),
    /// The last picture the Core drew, for the frontend.
    shown: Option<Shown>,
    /// The host can share pictures, as far as is known.
    can_share: bool,
}

/// The size of FBO a Core with geometry `av` draws into: its maximum size, else its base size.
pub(super) fn fbo_size(av: &AvInfo) -> (u32, u32) {
    let (w, h) = if av.max_width > 0 && av.max_height > 0 {
        (av.max_width, av.max_height)
    } else {
        (av.base_width, av.base_height)
    };
    (w.max(1), h.max(1))
}

/// The size an FBO made at `made` grows to once the Core's geometry is `av`, as RetroArch remakes
/// it when `SET_SYSTEM_AV_INFO` raises the maximum size; `None` while the picture fits. A
/// `SET_GEOMETRY` larger than the maximum size is clamped instead, unless the Core gave none.
fn grown(made: (u32, u32), av: &AvInfo) -> Option<(u32, u32)> {
    let (w, h) = fbo_size(av);
    (w > made.0 || h > made.1).then(|| (w.max(made.0), h.max(made.1)))
}

impl Hw {
    /// Creates the Core's context and a `width × height` FBO, and hands both to the Core
    /// (`context_reset`). Leaves the frontend's context current. Should the FBO fail once the
    /// context is made, the Core shuts down (`shut_down`) with its context current first.
    pub fn start(
        request: HwRequest,
        width: u32,
        height: u32,
        shut_down: impl FnOnce(),
    ) -> Result<Hw, String> {
        let loader =
            host(|h| h.create_context(request.gl).map(|()| h.loader())).ok_or("no OpenGL host")??;
        callbacks::set_loader(Some(loader));
        host(|h| h.make_core_current());
        let size = (width.max(1), height.max(1));
        // SAFETY: the platform's loader returns OpenGL's own function for each name, or `None`,
        // and asks only for a NUL-terminated name.
        let made = unsafe { Gl::load(|name| loader(name.as_ptr())) }.and_then(|gl| {
            let fbo = Fbo::new(&gl, &request, size)?;
            Ok(Hw {
                gl,
                request,
                fbo,
                asked: size,
                shown: None,
                can_share: true,
            })
        });
        let hw = match made {
            Ok(hw) => hw,
            Err(e) => {
                shut_down();
                callbacks::set_loader(None);
                host(|h| h.destroy_context());
                return Err(e);
            }
        };
        callbacks::set_fbo(hw.fbo.fbo);
        eprintln!(
            "panthalassa: the Core draws with {} into a {}×{} framebuffer",
            request.gl, size.0, size.1
        );
        if let Some(reset) = request.context_reset {
            // SAFETY: the Core's context is current with its FBO bound, as libretro.h promises
            // `context_reset`; the callbacks' state is not borrowed, so the Core may call back.
            unsafe { reset() };
        }
        host(|h| h.make_frontend_current());
        Ok(hw)
    }

    /// Runs `f` (a `retro_run`) with the Core's context current, then takes the frame it drew into
    /// the FBO, if it drew one: into the picture shared with the frontend, which returns true, or read
    /// back into the callbacks' frame. First the FBO grows if the Core's maximum size did.
    pub fn run(&mut self, f: impl FnOnce()) -> bool {
        host(|h| h.make_core_current());
        if let Some(size) = callbacks::with(|s| grown(self.asked, &s.av_info)).flatten() {
            self.resize(size);
        }
        f();
        let drawn = callbacks::with(|s| s.hw_size.take()).flatten();
        let size = drawn.map(|(w, h)| (w.min(self.fbo.width), h.min(self.fbo.height)));
        let shared = size.is_some_and(|size| self.share(size));
        if let Some(size) = size
            && !shared
        {
            let upright = !self.request.bottom_left_origin;
            callbacks::with(|s| read(&self.gl, self.fbo.fbo, size, upright, &mut s.frame));
        }
        host(|h| h.make_frontend_current());
        shared
    }

    /// The picture shared with the frontend, once [`Hw::run`] has returned true.
    pub fn shared(&self) -> Option<Video<'_>> {
        self.shown.as_ref().map(|shown| Video::Shared {
            picture: shown.picture.as_ref(),
            width: shown.size.0,
            height: shown.size.1,
        })
    }

    /// The pixels of the picture shared with the frontend.
    pub fn pixels(&self) -> Frame {
        let mut frame = Frame::default();
        if let Some(shown) = &self.shown {
            host(|h| h.make_core_current());
            read(&self.gl, shown.fbo, shown.size, true, &mut frame);
            host(|h| h.make_frontend_current());
        }
        frame
    }

    /// Copies the picture of `size` in the FBO into the one shared with the frontend, with the Core's
    /// context current. False if there can't be one.
    fn share(&mut self, size: (u32, u32)) -> bool {
        if !self.can_share || size.0 == 0 || size.1 == 0 {
            return false;
        }
        if self.shown.as_ref().is_none_or(|shown| shown.size != size) {
            if let Some(old) = self.shown.take() {
                old.delete(&self.gl);
            }
            match Shown::new(&self.gl, size) {
                Ok(shown) => self.shown = Some(shown),
                Err(e) => {
                    eprintln!("panthalassa: the Core's frames are read back: {e}");
                    self.can_share = false;
                    return false;
                }
            }
        }
        let Some(shown) = &self.shown else { return false };
        let gl = &self.gl;
        let (w, h) = (size.0 as GLint, size.1 as GLint);
        // The shared picture has its top row first.
        let (first, last) = if self.request.bottom_left_origin {
            (h, 0)
        } else {
            (0, h)
        };
        // SAFETY: the Core's context is current and both framebuffers are its own, live and at least
        // `w × h` big. The bindings and the scissor test, all that a blit heeds, are put back.
        unsafe {
            let bound = Bound::framebuffers(gl);
            let scissor = (gl.is_enabled)(GL_SCISSOR_TEST) != 0;
            if scissor {
                (gl.disable)(GL_SCISSOR_TEST);
            }
            (gl.bind_framebuffer)(GL_READ_FRAMEBUFFER, self.fbo.fbo);
            (gl.bind_framebuffer)(GL_DRAW_FRAMEBUFFER, shown.fbo);
            (gl.blit_framebuffer)(0, 0, w, h, 0, first, w, last, GL_COLOR_BUFFER_BIT, GL_NEAREST);
            if scissor {
                (gl.enable)(GL_SCISSOR_TEST);
            }
            bound.restore(gl);
        }
        true
    }

    /// Runs `f`, a call into the Core outside `retro_run` (serializing, unserializing, a reset), with
    /// the Core's context current, then makes the frontend's current again. A Core may draw or read
    /// its framebuffers in any call; with the frontend's context current that would clobber the
    /// frontend's state.
    pub fn with_context<R>(&mut self, f: impl FnOnce() -> R) -> R {
        host(|h| h.make_core_current());
        let result = f();
        host(|h| h.make_frontend_current());
        result
    }

    /// Remakes the FBO at `size` with the Core's context current, between `context_destroy` and
    /// `context_reset` as RetroArch does. Should it fail, the Core keeps drawing into the old one.
    fn resize(&mut self, size: (u32, u32)) {
        self.asked = size;
        if let Some(destroy) = self.request.context_destroy {
            // SAFETY: the Core's context is current, as libretro.h promises `context_destroy`; the
            // callbacks' state is not borrowed.
            unsafe { destroy() };
        }
        match Fbo::new(&self.gl, &self.request, size) {
            Ok(fbo) => {
                std::mem::replace(&mut self.fbo, fbo).delete(&self.gl);
                eprintln!(
                    "panthalassa: the Core's framebuffer grew to {}×{}",
                    size.0, size.1
                );
            }
            Err(e) => eprintln!(
                "panthalassa: can't grow the Core's framebuffer to {}×{}: {e}",
                size.0, size.1
            ),
        }
        // SAFETY: the Core's context is current and the FBO is its own, live.
        unsafe { (self.gl.bind_framebuffer)(GL_FRAMEBUFFER, self.fbo.fbo) };
        callbacks::set_fbo(self.fbo.fbo);
        if let Some(reset) = self.request.context_reset {
            // SAFETY: as in `start`: the Core's context is current with its FBO bound.
            unsafe { reset() };
        }
    }

    /// Runs `f` (the Core's shutdown: unload and deinit) with the Core's context current, after
    /// `context_destroy`, then frees the FBO and the context.
    pub fn stop(mut self, f: impl FnOnce()) {
        host(|h| h.make_core_current());
        if let Some(destroy) = self.request.context_destroy {
            // SAFETY: the Core's context is current, as libretro.h promises `context_destroy`.
            unsafe { destroy() };
        }
        f();
        if let Some(shown) = self.shown.take() {
            shown.delete(&self.gl);
        }
        self.fbo.delete(&self.gl);
        callbacks::set_fbo(0);
        callbacks::set_loader(None);
        host(|h| h.destroy_context());
    }
}

/// Reads the picture of `size` in the framebuffer `fbo` into `frame`, top row first, with the Core's
/// context current. `upright` says that the framebuffer has its top row first too.
fn read(gl: &Gl, fbo: GLuint, (w, h): (u32, u32), upright: bool, frame: &mut Frame) {
    let pitch = w as usize * 4;
    frame.data.resize(pitch * h as usize, 0);
    // SAFETY: the Core's context is current. `frame.data` holds `w × h` RGBA pixels, which is
    // what `glReadPixels` writes with no pack buffer bound and the pack state set here: rows
    // packed (no row length), 4-byte aligned, none skipped. The Core's bindings and pack state
    // are put back as they were.
    unsafe {
        let (mut read_fbo, mut pack_buffer) = (0, 0);
        (gl.get_integer_v)(GL_READ_FRAMEBUFFER_BINDING, &mut read_fbo);
        (gl.get_integer_v)(GL_PIXEL_PACK_BUFFER_BINDING, &mut pack_buffer);
        // Each pack parameter with the value it reads with; swapped for the Core's below.
        let mut pack = [
            (GL_PACK_ROW_LENGTH, 0),
            (GL_PACK_SKIP_ROWS, 0),
            (GL_PACK_SKIP_PIXELS, 0),
            (GL_PACK_ALIGNMENT, 4),
        ];
        for (name, value) in &mut pack {
            let ours = *value;
            (gl.get_integer_v)(*name, value);
            (gl.pixel_store_i)(*name, ours);
        }
        (gl.bind_framebuffer)(GL_READ_FRAMEBUFFER, fbo);
        (gl.bind_buffer)(GL_PIXEL_PACK_BUFFER, 0);
        (gl.read_pixels)(
            0,
            0,
            w as GLsizei,
            h as GLsizei,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            frame.data.as_mut_ptr().cast(),
        );
        for (name, core) in pack {
            (gl.pixel_store_i)(name, core);
        }
        (gl.bind_buffer)(GL_PIXEL_PACK_BUFFER, pack_buffer as GLuint);
        (gl.bind_framebuffer)(GL_READ_FRAMEBUFFER, read_fbo as GLuint);
    }
    if !upright {
        flip_rows(&mut frame.data, pitch);
    }
    frame.width = w;
    frame.height = h;
    frame.pitch = pitch;
    frame.format = PixelFormat::Rgba32;
}

/// The framebuffers a Core has bound, to be put back.
struct Bound {
    read: GLint,
    draw: GLint,
}

impl Bound {
    /// # Safety
    /// The Core's context is current.
    unsafe fn framebuffers(gl: &Gl) -> Bound {
        let mut bound = Bound { read: 0, draw: 0 };
        // SAFETY: the caller's contract; the pointers are to live fields.
        unsafe {
            (gl.get_integer_v)(GL_READ_FRAMEBUFFER_BINDING, &mut bound.read);
            (gl.get_integer_v)(GL_DRAW_FRAMEBUFFER_BINDING, &mut bound.draw);
        }
        bound
    }

    /// # Safety
    /// As for [`Bound::framebuffers`], with the same context.
    unsafe fn restore(self, gl: &Gl) {
        // SAFETY: the caller's contract.
        unsafe {
            (gl.bind_framebuffer)(GL_READ_FRAMEBUFFER, self.read as GLuint);
            (gl.bind_framebuffer)(GL_DRAW_FRAMEBUFFER, self.draw as GLuint);
        }
    }
}

/// The picture shared with the frontend: a texture as big as the picture, its top row first, in a
/// framebuffer to copy into.
struct Shown {
    size: (u32, u32),
    fbo: GLuint,
    texture: GLuint,
    picture: Box<dyn SharedPicture>,
}

impl Shown {
    /// Makes one of `size` with the Core's context current, in the middle of the Game: the Core's
    /// bindings stay as they are.
    fn new(gl: &Gl, size: (u32, u32)) -> Result<Shown, String> {
        let (mut fbo, mut texture) = (0, 0);
        // SAFETY: the Core's context is current; every pointer is to a live local, or null, which
        // with no unpack buffer bound leaves the texture's pixels undefined until the first copy.
        let status = unsafe {
            let bound = Bound::framebuffers(gl);
            let (mut bound_texture, mut unpack_buffer) = (0, 0);
            (gl.get_integer_v)(GL_TEXTURE_BINDING_2D, &mut bound_texture);
            (gl.get_integer_v)(GL_PIXEL_UNPACK_BUFFER_BINDING, &mut unpack_buffer);
            (gl.bind_buffer)(GL_PIXEL_UNPACK_BUFFER, 0);
            (gl.gen_textures)(1, &mut texture);
            (gl.bind_texture)(GL_TEXTURE_2D, texture);
            color_texture(gl, size);
            (gl.bind_texture)(GL_TEXTURE_2D, bound_texture as GLuint);
            (gl.bind_buffer)(GL_PIXEL_UNPACK_BUFFER, unpack_buffer as GLuint);
            (gl.gen_framebuffers)(1, &mut fbo);
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, fbo);
            (gl.framebuffer_texture_2d)(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, texture, 0);
            let status = (gl.check_framebuffer_status)(GL_FRAMEBUFFER);
            bound.restore(gl);
            status
        };
        let picture = if status == GL_FRAMEBUFFER_COMPLETE {
            host(|h| h.share(texture)).unwrap_or_else(|| Err("no OpenGL host".into()))
        } else {
            Err(format!("the framebuffer is incomplete ({status:#x})"))
        };
        match picture {
            Ok(picture) => Ok(Shown {
                size,
                fbo,
                texture,
                picture,
            }),
            Err(e) => {
                delete_picture(gl, fbo, texture);
                Err(e)
            }
        }
    }

    /// Deletes it, with the Core's context current. The frontend's texture keeps the picture.
    fn delete(self, gl: &Gl) {
        delete_picture(gl, self.fbo, self.texture);
    }
}

/// Deletes a framebuffer and its texture, neither of them bound, with the Core's context current.
fn delete_picture(gl: &Gl, fbo: GLuint, texture: GLuint) {
    // SAFETY: the Core's context is current and both names are live locals.
    unsafe {
        (gl.delete_framebuffers)(1, &fbo);
        (gl.delete_textures)(1, &texture);
    }
}

/// Gives the bound texture room for `width × height` RGBA pixels, undefined ones, and smooth scaling.
///
/// # Safety
/// The Core's context is current, with a texture of its own bound and no unpack buffer.
unsafe fn color_texture(gl: &Gl, (width, height): (u32, u32)) {
    // SAFETY: the caller's contract.
    unsafe {
        (gl.tex_image_2d)(
            GL_TEXTURE_2D,
            0,
            GL_RGBA8,
            width as GLsizei,
            height as GLsizei,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            std::ptr::null(),
        );
        for (param, value) in [
            (GL_TEXTURE_MIN_FILTER, GL_LINEAR),
            (GL_TEXTURE_MAG_FILTER, GL_LINEAR),
            (GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE),
            (GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE),
        ] {
            (gl.tex_parameter_i)(GL_TEXTURE_2D, param, value);
        }
    }
}

/// The FBO a Core draws into, with its attachments.
struct Fbo {
    fbo: GLuint,
    texture: GLuint,
    /// The depth (and stencil) renderbuffer, 0 when the Core asked for neither.
    depth: GLuint,
    width: u32,
    height: u32,
}

impl Fbo {
    /// Makes a `width × height` FBO as `request` asks, with the Core's context current, leaving it
    /// bound.
    fn new(gl: &Gl, request: &HwRequest, (width, height): (u32, u32)) -> Result<Fbo, String> {
        let (w, h) = (width as GLsizei, height as GLsizei);
        let mut fbo = Fbo {
            fbo: 0,
            texture: 0,
            depth: 0,
            width,
            height,
        };
        // SAFETY: the Core's context is current and these are its OpenGL functions; every pointer
        // passed points at a live local or field, or is null where OpenGL allows it.
        unsafe {
            (gl.gen_textures)(1, &mut fbo.texture);
            (gl.bind_texture)(GL_TEXTURE_2D, fbo.texture);
            color_texture(gl, (width, height));
            (gl.bind_texture)(GL_TEXTURE_2D, 0);
            (gl.gen_framebuffers)(1, &mut fbo.fbo);
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, fbo.fbo);
            (gl.framebuffer_texture_2d)(
                GL_FRAMEBUFFER,
                GL_COLOR_ATTACHMENT0,
                GL_TEXTURE_2D,
                fbo.texture,
                0,
            );
            if request.depth || request.stencil {
                let (format, attachment) = if request.stencil {
                    (GL_DEPTH24_STENCIL8, GL_DEPTH_STENCIL_ATTACHMENT)
                } else {
                    (GL_DEPTH_COMPONENT24, GL_DEPTH_ATTACHMENT)
                };
                (gl.gen_renderbuffers)(1, &mut fbo.depth);
                (gl.bind_renderbuffer)(GL_RENDERBUFFER, fbo.depth);
                (gl.renderbuffer_storage)(GL_RENDERBUFFER, format, w, h);
                (gl.framebuffer_renderbuffer)(GL_FRAMEBUFFER, attachment, GL_RENDERBUFFER, fbo.depth);
                (gl.bind_renderbuffer)(GL_RENDERBUFFER, 0);
            }
            let status = (gl.check_framebuffer_status)(GL_FRAMEBUFFER);
            if status != GL_FRAMEBUFFER_COMPLETE {
                fbo.delete(gl);
                return Err(format!("the framebuffer is incomplete ({status:#x})"));
            }
            (gl.clear_color)(0.0, 0.0, 0.0, 1.0);
            (gl.clear)(GL_COLOR_BUFFER_BIT);
        }
        Ok(fbo)
    }

    /// Deletes the FBO and its attachments, with the Core's context current.
    fn delete(&mut self, gl: &Gl) {
        // SAFETY: the Core's context is current; deleting the name 0 is ignored.
        unsafe {
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, 0);
            (gl.delete_framebuffers)(1, &self.fbo);
            (gl.delete_renderbuffers)(1, &self.depth);
            (gl.delete_textures)(1, &self.texture);
        }
        (self.fbo, self.depth, self.texture) = (0, 0, 0);
    }
}

/// Reverses the order of `data`'s rows of `row` bytes each: OpenGL reads a picture bottom row
/// first, and a [`Frame`] is top row first.
fn flip_rows(data: &mut [u8], row: usize) {
    if row == 0 {
        return;
    }
    let rows = data.len() / row;
    for top in 0..rows / 2 {
        let (upper, lower) = data.split_at_mut((rows - 1 - top) * row);
        upper[top * row..(top + 1) * row].swap_with_slice(&mut lower[..row]);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    #[test]
    fn rows_are_flipped_top_to_bottom() {
        let mut odd = vec![1, 1, 2, 2, 3, 3];
        flip_rows(&mut odd, 2);
        assert_eq!(odd, [3, 3, 2, 2, 1, 1]);
        let mut even = vec![1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4];
        flip_rows(&mut even, 3);
        assert_eq!(even, [4, 4, 4, 3, 3, 3, 2, 2, 2, 1, 1, 1]);
        let mut one = vec![5, 6, 7, 8];
        flip_rows(&mut one, 4);
        assert_eq!(one, [5, 6, 7, 8]);
        let mut empty: Vec<u8> = Vec::new();
        flip_rows(&mut empty, 0);
        assert!(empty.is_empty());
    }

    fn av(base: (u32, u32), max: (u32, u32)) -> AvInfo {
        AvInfo {
            base_width: base.0,
            base_height: base.1,
            max_width: max.0,
            max_height: max.1,
            ..AvInfo::default()
        }
    }

    #[test]
    fn the_framebuffer_grows_with_the_cores_maximum_size_only() {
        let made = (480, 272);
        assert_eq!(grown(made, &av((480, 272), (480, 272))), None);
        assert_eq!(
            grown(made, &av((480, 272), (960, 544))),
            Some((960, 544)),
            "4× the pixels"
        );
        assert_eq!(grown(made, &av((240, 136), (240, 136))), None, "it never shrinks");
        assert_eq!(
            grown(made, &av((480, 272), (512, 240))),
            Some((512, 272)),
            "one side grows"
        );
        assert_eq!(
            grown(made, &av((960, 544), (480, 272))),
            None,
            "a base size past the maximum is clamped"
        );
        assert_eq!(
            grown(made, &av((640, 480), (0, 0))),
            Some((640, 480)),
            "without a maximum size, the base size"
        );
        assert_eq!(fbo_size(&av((0, 0), (0, 0))), (1, 1));
    }

    /// A host whose context is made but has no OpenGL functions; it notes each call.
    struct NoFunctions(Rc<RefCell<Vec<&'static str>>>);

    unsafe extern "C" fn no_functions(_: *const std::ffi::c_char) -> ProcAddress {
        None
    }

    impl GlHost for NoFunctions {
        fn create_context(&mut self, _: GlRequest) -> Result<(), String> {
            self.0.borrow_mut().push("create");
            Ok(())
        }
        fn make_core_current(&mut self) {
            self.0.borrow_mut().push("core current");
        }
        fn make_frontend_current(&mut self) {
            self.0.borrow_mut().push("frontend current");
        }
        fn loader(&self) -> HwGetProcAddressFn {
            no_functions
        }
        fn destroy_context(&mut self) {
            self.0.borrow_mut().push("destroy");
        }
    }

    #[test]
    fn a_core_whose_framebuffer_fails_shuts_down_with_its_context_current() {
        let _serial = crate::libretro::tests::serial();
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut state = callbacks::State::new(c"/sys".into(), c"/save".into());
        state.gl_host = Some(Box::new(NoFunctions(calls.clone())));
        callbacks::install(state);
        let request = HwRequest {
            gl: GlRequest {
                core_profile: true,
                major: 3,
                minor: 3,
            },
            depth: false,
            stencil: false,
            bottom_left_origin: true,
            context_reset: None,
            context_destroy: None,
        };
        let started = Hw::start(request, 480, 272, || calls.borrow_mut().push("shut down"));
        callbacks::remove();
        assert_eq!(started.err().as_deref(), Some("no glGenTextures"));
        assert_eq!(
            *calls.borrow(),
            ["create", "core current", "shut down", "destroy"]
        );
    }

    /// A host whose context is made, with one OpenGL function (`glGenTextures`) resolvable; the
    /// rest, including the next one `Gl::load` asks for, missing.
    struct OneFunction;

    unsafe extern "C" fn stub_fn() {}

    unsafe extern "C" fn one_function(sym: *const std::ffi::c_char) -> ProcAddress {
        // SAFETY: the loader's contract (`HwGetProcAddressFn`) promises a NUL-terminated name.
        let name = unsafe { CStr::from_ptr(sym) };
        if name.to_bytes() == b"glGenTextures" {
            Some(stub_fn)
        } else {
            None
        }
    }

    impl GlHost for OneFunction {
        fn create_context(&mut self, _: GlRequest) -> Result<(), String> {
            Ok(())
        }
        fn make_core_current(&mut self) {}
        fn make_frontend_current(&mut self) {}
        fn loader(&self) -> HwGetProcAddressFn {
            one_function
        }
        fn destroy_context(&mut self) {}
    }

    #[test]
    fn the_loader_is_cleared_after_a_failed_start() {
        let _serial = crate::libretro::tests::serial();
        // Other tests in this process leave the loader set; start from a known state.
        callbacks::set_loader(None);
        let mut state = callbacks::State::new(c"/sys".into(), c"/save".into());
        state.gl_host = Some(Box::new(OneFunction));
        callbacks::install(state);
        let request = HwRequest {
            gl: GlRequest {
                core_profile: true,
                major: 3,
                minor: 3,
            },
            depth: false,
            stencil: false,
            bottom_left_origin: true,
            context_reset: None,
            context_destroy: None,
        };
        // SAFETY: a NUL-terminated name.
        assert!(
            unsafe { callbacks::get_proc_address(c"glGenTextures".as_ptr()) }.is_none(),
            "no loader installed before start"
        );
        let resolved_while_running = Rc::new(RefCell::new(false));
        let resolved = resolved_while_running.clone();
        let started = Hw::start(request, 480, 272, move || {
            // SAFETY: as above; this runs before `set_loader(None)`, so the loader is still live.
            let addr = unsafe { callbacks::get_proc_address(c"glGenTextures".as_ptr()) };
            *resolved.borrow_mut() = addr.is_some();
        });
        callbacks::remove();
        assert!(started.is_err());
        assert!(
            *resolved_while_running.borrow(),
            "glGenTextures resolved while the Core was shutting down"
        );
        // SAFETY: as above.
        assert!(
            unsafe { callbacks::get_proc_address(c"glGenTextures".as_ptr()) }.is_none(),
            "the loader is cleared after the failed start"
        );
    }

    static FBO_BUILD_COUNT: AtomicU32 = AtomicU32::new(0);
    /// The 1-based FBO build (counted by calls to `glCheckFramebufferStatus`) that comes back
    /// incomplete; 0 means every build succeeds.
    static FBO_FAIL_AT: AtomicU32 = AtomicU32::new(0);
    static CONTEXT_RESET_CALLS: AtomicU32 = AtomicU32::new(0);
    static CONTEXT_DESTROY_CALLS: AtomicU32 = AtomicU32::new(0);

    /// The last name the fake OpenGL gave a texture, framebuffer or renderbuffer.
    static NAMES: AtomicU32 = AtomicU32::new(0);

    thread_local! {
        /// The names not deleted yet.
        static LIVE: RefCell<BTreeSet<GLuint>> = const { RefCell::new(BTreeSet::new()) };
        /// What is bound, by target.
        static BOUND: RefCell<BTreeMap<GLenum, GLuint>> = const { RefCell::new(BTreeMap::new()) };
        static SCISSOR: Cell<bool> = const { Cell::new(false) };
        /// Each copy's rows in the target and whether it was cut by the scissor test.
        static BLITS: RefCell<Vec<(GLint, GLint, bool)>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "C" fn stub_gen(n: GLsizei, out: *mut GLuint) {
        if n > 0 && !out.is_null() {
            let name = NAMES.fetch_add(1, Ordering::SeqCst) + 1;
            LIVE.with_borrow_mut(|live| live.insert(name));
            // SAFETY: the callers pass a pointer to one live `GLuint`.
            unsafe { *out = name };
        }
    }
    unsafe extern "C" fn stub_delete(_: GLsizei, name: *const GLuint) {
        // SAFETY: the callers pass a pointer to one live `GLuint`.
        LIVE.with_borrow_mut(|live| live.remove(unsafe { &*name }));
    }
    unsafe extern "C" fn stub_bind(target: GLenum, name: GLuint) {
        BOUND.with_borrow_mut(|bound| {
            if target == GL_FRAMEBUFFER {
                bound.insert(GL_READ_FRAMEBUFFER, name);
                bound.insert(GL_DRAW_FRAMEBUFFER, name);
            } else {
                bound.insert(target, name);
            }
        });
    }
    unsafe extern "C" fn stub_tex_image_2d(
        _: GLenum,
        _: GLint,
        _: GLint,
        _: GLsizei,
        _: GLsizei,
        _: GLint,
        _: GLenum,
        _: GLenum,
        _: *const c_void,
    ) {
    }
    unsafe extern "C" fn stub_tex_parameter_i(_: GLenum, _: GLenum, _: GLint) {}
    unsafe extern "C" fn stub_framebuffer_texture_2d(_: GLenum, _: GLenum, _: GLenum, _: GLuint, _: GLint) {}
    unsafe extern "C" fn stub_check_framebuffer_status(_: GLenum) -> GLenum {
        let build = FBO_BUILD_COUNT.fetch_add(1, Ordering::SeqCst) + 1;
        if build == FBO_FAIL_AT.load(Ordering::SeqCst) {
            0
        } else {
            GL_FRAMEBUFFER_COMPLETE
        }
    }
    unsafe extern "C" fn stub_renderbuffer_storage(_: GLenum, _: GLenum, _: GLsizei, _: GLsizei) {}
    unsafe extern "C" fn stub_framebuffer_renderbuffer(_: GLenum, _: GLenum, _: GLenum, _: GLuint) {}
    unsafe extern "C" fn stub_clear_color(_: f32, _: f32, _: f32, _: f32) {}
    unsafe extern "C" fn stub_clear(_: u32) {}
    unsafe extern "C" fn stub_get_integer_v(what: GLenum, out: *mut GLint) {
        let target = match what {
            GL_READ_FRAMEBUFFER_BINDING => GL_READ_FRAMEBUFFER,
            GL_DRAW_FRAMEBUFFER_BINDING => GL_DRAW_FRAMEBUFFER,
            GL_TEXTURE_BINDING_2D => GL_TEXTURE_2D,
            GL_PIXEL_UNPACK_BUFFER_BINDING => GL_PIXEL_UNPACK_BUFFER,
            _ => return,
        };
        let name = BOUND.with_borrow(|bound| bound.get(&target).copied().unwrap_or(0));
        // SAFETY: the callers pass a pointer to a live `GLint`.
        unsafe { *out = name as GLint };
    }
    unsafe extern "C" fn stub_pixel_store_i(_: GLenum, _: GLint) {}
    unsafe extern "C" fn stub_read_pixels(
        _: GLint,
        _: GLint,
        _: GLsizei,
        _: GLsizei,
        _: GLenum,
        _: GLenum,
        _: *mut c_void,
    ) {
    }

    unsafe extern "C" fn stub_blit_framebuffer(
        _: GLint,
        _: GLint,
        _: GLint,
        _: GLint,
        _: GLint,
        first: GLint,
        _: GLint,
        last: GLint,
        _: u32,
        _: GLenum,
    ) {
        BLITS.with_borrow_mut(|blits| blits.push((first, last, SCISSOR.get())));
    }
    unsafe extern "C" fn stub_is_enabled(_: GLenum) -> u8 {
        u8::from(SCISSOR.get())
    }
    unsafe extern "C" fn stub_enable(_: GLenum) {
        SCISSOR.set(true);
    }
    unsafe extern "C" fn stub_disable(_: GLenum) {
        SCISSOR.set(false);
    }

    unsafe extern "C" fn count_context_reset() {
        CONTEXT_RESET_CALLS.fetch_add(1, Ordering::SeqCst);
    }
    unsafe extern "C" fn count_context_destroy() {
        CONTEXT_DESTROY_CALLS.fetch_add(1, Ordering::SeqCst);
    }

    /// Every OpenGL function `Fbo::new` calls, resolved to a stub: real enough to build and tear
    /// an FBO down without a GPU, standing in for the platform's loader.
    unsafe extern "C" fn fake_gl_loader(sym: *const std::ffi::c_char) -> ProcAddress {
        // SAFETY: `sym` is NUL-terminated, the loader's contract.
        let name = unsafe { CStr::from_ptr(sym) };
        // SAFETY: each stub's signature below matches the OpenGL function of its name; `Gl::load`
        // transmutes it back to that signature before ever calling it.
        unsafe {
            match name.to_bytes() {
                b"glGenTextures" | b"glGenFramebuffers" | b"glGenRenderbuffers" => {
                    Some(std::mem::transmute::<
                        unsafe extern "C" fn(GLsizei, *mut GLuint),
                        unsafe extern "C" fn(),
                    >(stub_gen))
                }
                b"glDeleteTextures" | b"glDeleteFramebuffers" | b"glDeleteRenderbuffers" => {
                    Some(std::mem::transmute::<
                        unsafe extern "C" fn(GLsizei, *const GLuint),
                        unsafe extern "C" fn(),
                    >(stub_delete))
                }
                b"glBindTexture" | b"glBindFramebuffer" | b"glBindRenderbuffer" | b"glBindBuffer" => {
                    Some(std::mem::transmute::<
                        unsafe extern "C" fn(GLenum, GLuint),
                        unsafe extern "C" fn(),
                    >(stub_bind))
                }
                b"glTexImage2D" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(
                        GLenum,
                        GLint,
                        GLint,
                        GLsizei,
                        GLsizei,
                        GLint,
                        GLenum,
                        GLenum,
                        *const c_void,
                    ) -> (),
                    unsafe extern "C" fn(),
                >(stub_tex_image_2d)),
                b"glTexParameteri" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum, GLenum, GLint),
                    unsafe extern "C" fn(),
                >(stub_tex_parameter_i)),
                b"glFramebufferTexture2D" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum, GLenum, GLenum, GLuint, GLint),
                    unsafe extern "C" fn(),
                >(stub_framebuffer_texture_2d)),
                b"glCheckFramebufferStatus" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum) -> GLenum,
                    unsafe extern "C" fn(),
                >(stub_check_framebuffer_status)),
                b"glRenderbufferStorage" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum, GLenum, GLsizei, GLsizei),
                    unsafe extern "C" fn(),
                >(stub_renderbuffer_storage)),
                b"glFramebufferRenderbuffer" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum, GLenum, GLenum, GLuint),
                    unsafe extern "C" fn(),
                >(stub_framebuffer_renderbuffer)),
                b"glClearColor" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(f32, f32, f32, f32),
                    unsafe extern "C" fn(),
                >(stub_clear_color)),
                b"glClear" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(u32),
                    unsafe extern "C" fn(),
                >(stub_clear)),
                b"glGetIntegerv" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum, *mut GLint),
                    unsafe extern "C" fn(),
                >(stub_get_integer_v)),
                b"glPixelStorei" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum, GLint),
                    unsafe extern "C" fn(),
                >(stub_pixel_store_i)),
                b"glBlitFramebuffer" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLint, GLint, GLint, GLint, GLint, GLint, GLint, GLint, u32, GLenum),
                    unsafe extern "C" fn(),
                >(stub_blit_framebuffer)),
                b"glIsEnabled" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum) -> u8,
                    unsafe extern "C" fn(),
                >(stub_is_enabled)),
                b"glEnable" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum),
                    unsafe extern "C" fn(),
                >(stub_enable)),
                b"glDisable" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLenum),
                    unsafe extern "C" fn(),
                >(stub_disable)),
                b"glReadPixels" => Some(std::mem::transmute::<
                    unsafe extern "C" fn(GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, *mut c_void),
                    unsafe extern "C" fn(),
                >(stub_read_pixels)),
                _ => None,
            }
        }
    }

    /// A host whose context resolves every OpenGL function `Fbo::new` needs, through
    /// [`fake_gl_loader`].
    struct FakeGlHost;

    impl GlHost for FakeGlHost {
        fn create_context(&mut self, _: GlRequest) -> Result<(), String> {
            Ok(())
        }
        fn make_core_current(&mut self) {}
        fn make_frontend_current(&mut self) {}
        fn loader(&self) -> HwGetProcAddressFn {
            fake_gl_loader
        }
        fn destroy_context(&mut self) {}
    }

    /// [`FakeGlHost`], but it hands pictures over, each numbered as its texture.
    struct SharingHost;

    struct FakePicture(GLuint);

    impl SharedPicture for FakePicture {
        fn number(&self) -> u64 {
            self.0.into()
        }
        fn show_in(&self, _: u32) -> Result<(), String> {
            Ok(())
        }
    }

    impl GlHost for SharingHost {
        fn create_context(&mut self, _: GlRequest) -> Result<(), String> {
            Ok(())
        }
        fn make_core_current(&mut self) {}
        fn make_frontend_current(&mut self) {}
        fn loader(&self) -> HwGetProcAddressFn {
            fake_gl_loader
        }
        fn share(&mut self, texture: u32) -> Result<Box<dyn SharedPicture>, String> {
            Ok(Box::new(FakePicture(texture)))
        }
        fn destroy_context(&mut self) {}
    }

    /// Copying a picture for the frontend changes nothing the Core has set, a picture of another size is
    /// another picture, and none of them is left behind.
    #[test]
    fn a_shared_picture_leaves_the_cores_state_alone_and_nothing_behind() {
        let _serial = crate::libretro::tests::serial();
        FBO_FAIL_AT.store(0, Ordering::SeqCst);
        LIVE.with_borrow_mut(BTreeSet::clear);
        BLITS.with_borrow_mut(Vec::clear);
        let mut state = callbacks::State::new(c"/sys".into(), c"/save".into());
        state.gl_host = Some(Box::new(SharingHost));
        callbacks::install(state);
        let request = HwRequest {
            gl: GlRequest {
                core_profile: true,
                major: 3,
                minor: 3,
            },
            depth: true,
            stencil: false,
            bottom_left_origin: true,
            context_reset: None,
            context_destroy: None,
        };
        let mut hw = Hw::start(request, 640, 480, || panic!("the FBO builds")).expect("the FBO builds");
        let before = LIVE.with_borrow(BTreeSet::len);

        // The Core's own bindings, at the end of its frame.
        let cores = BTreeMap::from([
            (GL_READ_FRAMEBUFFER, 901),
            (GL_DRAW_FRAMEBUFFER, 902),
            (GL_TEXTURE_2D, 903),
            (GL_PIXEL_UNPACK_BUFFER, 904),
        ]);
        let mut draw = |size: (u32, u32), scissor: bool| {
            let shared = hw.run(|| {
                BOUND.set(cores.clone());
                SCISSOR.set(scissor);
                callbacks::with(|s| s.hw_size = Some(size));
            });
            assert!(shared);
            assert_eq!(BOUND.with_borrow(BTreeMap::clone), cores, "the Core's bindings");
            assert_eq!(SCISSOR.get(), scissor, "the Core's scissor test");
            match hw.shared() {
                Some(Video::Shared {
                    picture,
                    width,
                    height,
                }) => (picture.number(), (width, height)),
                _ => panic!("no shared picture"),
            }
        };
        let (first, size) = draw((320, 240), true);
        assert_eq!(size, (320, 240));
        assert_eq!(draw((320, 240), false).0, first, "the same picture goes on");
        let (second, size) = draw((640, 960), true);
        assert_ne!(second, first, "another size");
        assert_eq!(size, (640, 480), "at most the framebuffer's");
        assert_eq!(
            BLITS.with_borrow(Vec::clone),
            [(240, 0, false), (240, 0, false), (480, 0, false)],
            "upside down, and never cut"
        );
        assert_eq!(
            LIVE.with_borrow(BTreeSet::len),
            before + 2,
            "one picture's texture and framebuffer"
        );
        hw.stop(|| {});
        callbacks::remove();
        assert_eq!(LIVE.with_borrow(BTreeSet::len), 0, "nothing is left");
    }

    #[test]
    fn resize_destroys_and_resets_the_context_once_even_when_the_new_fbo_fails() {
        let _serial = crate::libretro::tests::serial();
        FBO_BUILD_COUNT.store(0, Ordering::SeqCst);
        FBO_FAIL_AT.store(2, Ordering::SeqCst);
        CONTEXT_RESET_CALLS.store(0, Ordering::SeqCst);
        CONTEXT_DESTROY_CALLS.store(0, Ordering::SeqCst);
        let mut state = callbacks::State::new(c"/sys".into(), c"/save".into());
        state.gl_host = Some(Box::new(FakeGlHost));
        callbacks::install(state);
        let request = HwRequest {
            gl: GlRequest {
                core_profile: true,
                major: 3,
                minor: 3,
            },
            depth: false,
            stencil: false,
            bottom_left_origin: true,
            context_reset: Some(count_context_reset),
            context_destroy: Some(count_context_destroy),
        };
        let mut hw = Hw::start(request, 480, 272, || panic!("the first FBO build succeeds"))
            .expect("the first FBO build succeeds");
        assert_eq!(
            CONTEXT_RESET_CALLS.load(Ordering::SeqCst),
            1,
            "start resets the context once"
        );
        let before = callbacks::get_current_framebuffer();
        hw.resize((960, 544));
        assert_eq!(
            FBO_BUILD_COUNT.load(Ordering::SeqCst),
            2,
            "resize tried to build a new FBO"
        );
        assert_eq!(
            (hw.fbo.width, hw.fbo.height),
            (480, 272),
            "the failed resize keeps the old FBO"
        );
        assert_eq!(
            callbacks::get_current_framebuffer(),
            before,
            "the Core keeps drawing into it"
        );
        assert_eq!(
            CONTEXT_DESTROY_CALLS.load(Ordering::SeqCst),
            1,
            "resize destroys the context exactly once"
        );
        assert_eq!(
            CONTEXT_RESET_CALLS.load(Ordering::SeqCst),
            2,
            "resize resets the context exactly once, even though the new FBO failed"
        );
        // Stopping clears the process-wide FBO and loader, so no later test inherits them.
        hw.stop(|| {});
        callbacks::remove();
    }

    thread_local! {
        /// Which context the [`Tracking`] host last made current.
        static CURRENT: std::cell::Cell<&'static str> = const { std::cell::Cell::new("frontend") };
        /// Each call into the fake Core, with the context current during it.
        static CORE_CALLS: RefCell<Vec<(&'static str, &'static str)>> = const { RefCell::new(Vec::new()) };
    }

    fn core_call(name: &'static str) {
        CORE_CALLS.with(|c| c.borrow_mut().push((name, CURRENT.get())));
    }

    /// A host with every OpenGL function `Fbo::new` needs, which notes the context made current.
    struct Tracking;

    impl GlHost for Tracking {
        fn create_context(&mut self, _: GlRequest) -> Result<(), String> {
            Ok(())
        }
        fn make_core_current(&mut self) {
            CURRENT.set("core");
        }
        fn make_frontend_current(&mut self) {
            CURRENT.set("frontend");
        }
        fn loader(&self) -> HwGetProcAddressFn {
            fake_gl_loader
        }
        fn destroy_context(&mut self) {}
    }

    unsafe extern "C" fn fake_set<T>(_: T) {}
    unsafe extern "C" fn fake_nothing() {}
    unsafe extern "C" fn fake_port_device(_: std::ffi::c_uint, _: std::ffi::c_uint) {}
    unsafe extern "C" fn fake_api_version() -> std::ffi::c_uint {
        1
    }
    unsafe extern "C" fn fake_system_info(_: *mut super::super::ffi::RetroSystemInfo) {}
    unsafe extern "C" fn fake_av_info(_: *mut super::super::ffi::RetroSystemAvInfo) {}
    unsafe extern "C" fn fake_load_game(_: *const super::super::ffi::RetroGameInfo) -> bool {
        true
    }
    unsafe extern "C" fn fake_memory_data(_: std::ffi::c_uint) -> *mut c_void {
        std::ptr::null_mut()
    }
    unsafe extern "C" fn fake_memory_size(_: std::ffi::c_uint) -> usize {
        0
    }
    unsafe extern "C" fn fake_serialize_size() -> usize {
        core_call("serialize_size");
        4
    }
    unsafe extern "C" fn fake_serialize(_: *mut c_void, _: usize) -> bool {
        core_call("serialize");
        true
    }
    unsafe extern "C" fn fake_unserialize(_: *const c_void, _: usize) -> bool {
        core_call("unserialize");
        true
    }
    unsafe extern "C" fn fake_reset() {
        core_call("reset");
    }

    unsafe extern "C" fn fake_run() {
        core_call("run");
    }
    unsafe extern "C" fn unload_noted() {
        core_call("unload");
    }
    unsafe extern "C" fn destroy_noted() {
        core_call("context_destroy");
    }

    /// A fake Core on [`Tracking`]'s OpenGL host with a Game loaded; [`CORE_CALLS`] starts empty.
    fn tracked_core(boot_before_unload: bool) -> super::super::Core {
        use super::super::{Claim, Core, ffi::Api};

        FBO_FAIL_AT.store(0, Ordering::SeqCst);
        CURRENT.set("frontend");
        CORE_CALLS.with(|c| c.borrow_mut().clear());
        let mut state = callbacks::State::new(c"/sys".into(), c"/save".into());
        state.gl_host = Some(Box::new(Tracking));
        callbacks::install(state);
        let request = HwRequest {
            gl: GlRequest {
                core_profile: true,
                major: 3,
                minor: 3,
            },
            depth: false,
            stencil: false,
            bottom_left_origin: true,
            context_reset: None,
            context_destroy: Some(destroy_noted),
        };
        let hw = Hw::start(request, 640, 480, || panic!("the FBO builds")).expect("the FBO builds");
        let api = Api {
            set_environment: fake_set,
            set_video_refresh: fake_set,
            set_audio_sample: fake_set,
            set_audio_sample_batch: fake_set,
            set_input_poll: fake_set,
            set_input_state: fake_set,
            set_controller_port_device: fake_port_device,
            init: fake_nothing,
            deinit: fake_nothing,
            api_version: fake_api_version,
            get_system_info: fake_system_info,
            get_system_av_info: fake_av_info,
            reset: fake_reset,
            run: fake_run,
            serialize_size: fake_serialize_size,
            serialize: fake_serialize,
            unserialize: fake_unserialize,
            load_game: fake_load_game,
            unload_game: unload_noted,
            get_memory_data: fake_memory_data,
            get_memory_size: fake_memory_size,
        };
        // Dropping it stops `hw` and removes the callbacks' state.
        Core {
            api,
            initialised: true,
            game_loaded: true,
            video: std::cell::OnceCell::new(),
            shared: false,
            hw: Some(hw),
            ran: 0,
            duped: false,
            reread_timing: false,
            boot_before_unload,
            leftover_thread: None,
            audio: Vec::new(),
            game_path: c"/game".into(),
            game_data: None,
            lib: None,
            claim: Claim::take().expect("no other Core is loaded"),
            _not_send: std::marker::PhantomData,
        }
    }

    /// PPSSPP crashes when its context goes while a Game still boots (`Core::finish_booting`).
    #[test]
    fn a_core_finishes_booting_before_its_context_goes() {
        let _serial = crate::libretro::tests::serial();
        drop(tracked_core(true));
        assert_eq!(
            CORE_CALLS.with(|c| c.take()),
            [("run", "core"), ("context_destroy", "core"), ("unload", "core")]
        );
        drop(tracked_core(false));
        assert_eq!(
            CORE_CALLS.with(|c| c.take()),
            [("context_destroy", "core"), ("unload", "core")]
        );
    }

    #[test]
    fn a_cores_state_and_reset_calls_run_with_its_context_current() {
        let _serial = crate::libretro::tests::serial();
        let mut core = tracked_core(false);

        let saved = core.serialize().expect("the fake Core serializes");
        assert_eq!(
            CURRENT.get(),
            "frontend",
            "the frontend's context is current after serialize"
        );
        core.unserialize(&saved).expect("the fake Core unserializes");
        assert_eq!(
            CURRENT.get(),
            "frontend",
            "the frontend's context is current after unserialize"
        );
        core.reset();
        assert_eq!(
            CURRENT.get(),
            "frontend",
            "the frontend's context is current after reset"
        );
        drop(core);
        assert_eq!(
            CORE_CALLS.with(|c| c.take()),
            [
                ("serialize_size", "core"),
                ("serialize", "core"),
                ("unserialize", "core"),
                ("reset", "core"),
                ("context_destroy", "core"),
                ("unload", "core"),
            ]
        );
    }

    #[test]
    fn requests_name_their_profile() {
        let core = GlRequest {
            core_profile: true,
            major: 3,
            minor: 3,
        };
        assert_eq!(core.to_string(), "OpenGL 3.3 core");
        let compatibility = GlRequest {
            core_profile: false,
            major: 0,
            minor: 0,
        };
        assert_eq!(compatibility.to_string(), "OpenGL compatibility");
    }
}
