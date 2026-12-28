//! Hands a Core's picture to the renderer on the graphics card, as an `EGLImage`: the one thing the
//! Core's OpenGL context and the renderer's have in common. Without EGL (SDL on X11 uses GLX), the
//! frames are read back instead.

use std::ffi::{CStr, c_int, c_void};
use std::sync::atomic::{AtomicU64, Ordering};

use sdl3::sys::video::{SDL_EGL_GetCurrentDisplay, SDL_GL_GetProcAddress};

use crate::libretro::{ProcAddress, SharedPicture, gl_functions};

const TEXTURE_2D: u32 = 0x0DE1;
const TEXTURE_BINDING_2D: u32 = 0x8069;
const VERSION: u32 = 0x1F02;
const NO_ERROR: u32 = 0;
const EGL_EXTENSIONS: c_int = 0x3055;
const EGL_GL_TEXTURE_2D: u32 = 0x30B1;
const EGL_NONE: c_int = 0x3038;

gl_functions! {
    bind_texture = c"glBindTexture": fn(u32, u32);
    delete_textures = c"glDeleteTextures": fn(c_int, *const u32);
    gen_textures = c"glGenTextures": fn(c_int, *mut u32);
    get_error = c"glGetError": fn() -> u32;
    get_integer_v = c"glGetIntegerv": fn(u32, *mut c_int);
    get_string = c"glGetString": fn(u32) -> *const std::ffi::c_char;
    image_target_texture = c"glEGLImageTargetTexture2DOES": fn(u32, *const c_void);
    create_image = c"eglCreateImageKHR": fn(*mut c_void, *mut c_void, u32, *mut c_void, *const c_int) -> *mut c_void;
    destroy_image = c"eglDestroyImageKHR": fn(*mut c_void, *mut c_void) -> u32;
    get_current_context = c"eglGetCurrentContext": fn() -> *mut c_void;
    query_string = c"eglQueryString": fn(*mut c_void, c_int) -> *const std::ffi::c_char;
}

/// A Core's texture as an `EGLImage`.
pub struct EglPicture {
    gl: Gl,
    display: *mut c_void,
    image: *mut c_void,
    number: u64,
}

impl EglPicture {
    /// The picture in `texture`, a complete texture of the current OpenGL context.
    pub fn new(texture: u32) -> Result<EglPicture, String> {
        // SAFETY: a plain query; null without EGL.
        let display = unsafe { SDL_EGL_GetCurrentDisplay() }.cast::<c_void>();
        if display.is_null() {
            return Err("no EGL".into());
        }
        // SAFETY: SDL returns OpenGL's or EGL's own function for each name, or null.
        let gl = unsafe { Gl::load(|name| SDL_GL_GetProcAddress(name.as_ptr()) as ProcAddress) }?;
        // SAFETY: a context and its display are current; the strings are static or null.
        let (version, extensions) = unsafe {
            (
                text((gl.get_string)(VERSION)),
                text((gl.query_string)(display, EGL_EXTENSIONS)),
            )
        };
        // Mesa puts the work of contexts that use a texture in turn in order by itself. With another
        // driver the renderer might draw a picture that isn't finished.
        if !version.contains("Mesa") {
            return Err(format!("not tried with this driver ({version})"));
        }
        if !extensions.split(' ').any(|e| e == "EGL_KHR_gl_texture_2D_image") {
            return Err("no EGL_KHR_gl_texture_2D_image".into());
        }
        // SAFETY: `texture` is a live texture of the current context (the caller's contract); the
        // attribute list ends at once.
        let image = unsafe {
            (gl.create_image)(
                display,
                (gl.get_current_context)(),
                EGL_GL_TEXTURE_2D,
                texture as usize as *mut c_void,
                &EGL_NONE,
            )
        };
        if image.is_null() {
            return Err("eglCreateImageKHR failed".into());
        }
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        Ok(EglPicture {
            gl,
            display,
            image,
            number: NUMBER.fetch_add(1, Ordering::Relaxed),
        })
    }

    /// Whether the current context, the renderer's, can show the picture.
    pub fn try_out(&self) -> Result<(), String> {
        let mut texture = 0;
        // SAFETY: an OpenGL context is current; the pointer is to a live local.
        unsafe { (self.gl.gen_textures)(1, &mut texture) };
        let shown = self.show_in(texture);
        // SAFETY: as above; the texture isn't bound.
        unsafe { (self.gl.delete_textures)(1, &texture) };
        shown
    }
}

/// A string of OpenGL's or EGL's; empty for null.
///
/// # Safety
/// `s` is null or NUL-terminated and stays as it is.
unsafe fn text(s: *const std::ffi::c_char) -> String {
    if s.is_null() {
        String::new()
    } else {
        // SAFETY: the caller's contract.
        unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned()
    }
}

impl SharedPicture for EglPicture {
    fn number(&self) -> u64 {
        self.number
    }

    fn show_in(&self, texture: u32) -> Result<(), String> {
        let gl = &self.gl;
        let mut bound = 0;
        // SAFETY: an OpenGL context is current, the image is alive, and what was bound is again.
        let error = unsafe {
            // Errors from before; a lost context has no end of them.
            (0..16).any(|_| (gl.get_error)() == NO_ERROR);
            (gl.get_integer_v)(TEXTURE_BINDING_2D, &mut bound);
            (gl.bind_texture)(TEXTURE_2D, texture);
            (gl.image_target_texture)(TEXTURE_2D, self.image);
            (gl.bind_texture)(TEXTURE_2D, bound as u32);
            (gl.get_error)()
        };
        if error == NO_ERROR {
            Ok(())
        } else {
            Err(format!("glEGLImageTargetTexture2DOES failed ({error:#x})"))
        }
    }
}

impl Drop for EglPicture {
    /// The textures that show the picture keep it.
    fn drop(&mut self) {
        // SAFETY: the image was made on this display, which SDL keeps while there is a window.
        unsafe { (self.gl.destroy_image)(self.display, self.image) };
    }
}

#[cfg(test)]
mod tests {
    use sdl3::render::create_renderer;
    use tempfile::TempDir;

    use super::*;
    use crate::libretro::{GlHost, GlRequest};
    use crate::session::gl::SdlGl;
    use crate::ui::Rect;
    use crate::ui::gfx::Gfx;
    use crate::ui::text::Fonts;

    gl_functions! {
        bind_texture = c"glBindTexture": fn(u32, u32);
        gen_textures = c"glGenTextures": fn(c_int, *mut u32);
        tex_image_2d = c"glTexImage2D":
            fn(u32, c_int, c_int, c_int, c_int, c_int, u32, u32, *const c_void);
        tex_parameter_i = c"glTexParameteri": fn(u32, u32, c_int);
        tex_sub_image_2d = c"glTexSubImage2D":
            fn(u32, c_int, c_int, c_int, c_int, c_int, u32, u32, *const c_void);
    }

    const RGBA: u32 = 0x1908;
    const RGBA8: c_int = 0x8058;
    const UNSIGNED_BYTE: u32 = 0x1401;
    const TEXTURE_MIN_FILTER: u32 = 0x2801;
    const NEAREST: c_int = 0x2600;

    /// The renderer shows what is drawn into a texture of a context that shares nothing with its own:
    /// the top row on top, whatever its alpha, and what is drawn later without another call.
    #[test]
    fn the_renderer_shows_a_picture_of_another_context_as_it_changes() {
        let _serial = crate::libretro::tests::serial();
        sdl3::hint::set("SDL_VIDEO_DRIVER", "offscreen");
        let sdl = sdl3::init().unwrap();
        let window = sdl
            .video()
            .unwrap()
            .window("egl", 640, 360)
            .hidden()
            .build()
            .unwrap();
        let canvas = create_renderer(window, Some(c"opengl")).unwrap();
        let creator = canvas.texture_creator();
        let mut gfx = Gfx::new(canvas, &creator, Fonts::new().unwrap());
        let (window, frontend) = gfx.gl_context().unwrap();
        let mut host = SdlGl::new(window, frontend);
        host.create_context(GlRequest {
            core_profile: true,
            major: 3,
            minor: 3,
        })
        .unwrap();

        // Red over blue, with no alpha, as PPSSPP leaves it.
        let rows = |top: [u8; 4], bottom: [u8; 4]| [top, top, bottom, bottom].concat();
        let (red, green, blue) = ([255, 0, 0, 0], [0, 255, 0, 0], [0, 0, 255, 0]);
        let mut texture = 0;
        host.make_core_current();
        // SAFETY: the Core's context is current and these are its functions; the pixels are 2 × 2 RGBA.
        let gl = unsafe {
            let gl = Gl::load(|name| host.proc_address(name)).unwrap();
            (gl.gen_textures)(1, &mut texture);
            (gl.bind_texture)(TEXTURE_2D, texture);
            let pixels = rows(red, blue);
            (gl.tex_image_2d)(
                TEXTURE_2D,
                0,
                RGBA8,
                2,
                2,
                0,
                RGBA,
                UNSIGNED_BYTE,
                pixels.as_ptr().cast(),
            );
            (gl.tex_parameter_i)(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
            gl
        };
        let shared = host.share(texture);
        host.make_frontend_current();
        let picture = match shared {
            Ok(picture) => picture,
            Err(e) => return eprintln!("skipped: this driver can't hand pictures over: {e}"),
        };

        let dir = TempDir::new().unwrap();
        let drawn = |gfx: &mut Gfx<'_>| {
            gfx.clear(crate::ui::theme::Colour::hex(0x000000));
            gfx.draw_game_frame(Rect::new(0.0, 0.0, 640.0, 360.0));
            let at = dir.path().join("shot.bmp");
            gfx.save_bmp(&at).unwrap();
            let shot = sdl3::surface::Surface::load_bmp(&at)
                .unwrap()
                .convert_format(sdl3::pixels::PixelFormat::RGBX32)
                .unwrap();
            let pitch = shot.pitch() as usize;
            shot.with_lock(|px| {
                [40, 320].map(|y| {
                    let at = y * pitch + 320 * 4;
                    [px[at], px[at + 1], px[at + 2]]
                })
            })
        };
        let top_and_bottom = |gfx: &mut Gfx<'_>| {
            gfx.show_game_picture(picture.as_ref(), 2, 2);
            drawn(gfx)
        };
        assert_eq!(top_and_bottom(&mut gfx), [[255, 0, 0], [0, 0, 255]]);

        // A frame from memory that looks the same to the renderer doesn't go into the Core's texture.
        gfx.upload_game_frame(&crate::libretro::Frame {
            width: 2,
            height: 2,
            pitch: 8,
            format: crate::libretro::PixelFormat::Rgba32,
            data: rows(blue, green),
        });
        assert_eq!(drawn(&mut gfx), [[0, 0, 255], [0, 255, 0]]);
        assert_eq!(top_and_bottom(&mut gfx), [[255, 0, 0], [0, 0, 255]]);

        host.make_core_current();
        // SAFETY: as above, with the same texture still bound.
        unsafe {
            let pixels = rows(green, red);
            (gl.tex_sub_image_2d)(
                TEXTURE_2D,
                0,
                0,
                0,
                2,
                2,
                RGBA,
                UNSIGNED_BYTE,
                pixels.as_ptr().cast(),
            );
        }
        host.make_frontend_current();
        assert_eq!(top_and_bottom(&mut gfx), [[0, 255, 0], [255, 0, 0]]);

        // The Core is gone, and its last picture still there.
        host.destroy_context();
        assert_eq!(top_and_bottom(&mut gfx), [[0, 255, 0], [255, 0, 0]]);
    }
}
