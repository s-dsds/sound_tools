//! Shows a picture with OpenGL: one texture, copied to the window as large as it is to be.
//!
//! Copying (`glBlitFramebuffer`) needs no shader, no vertices and no blending, and takes the nearest pixel, so what
//! is on the glass is the picture, pixel for pixel.

use super::picture::{News, Picture};
use glow::HasContext;
use std::ffi::{c_void, CStr};

pub struct Painter {
    gl: glow::Context,
    texture: glow::Texture,
    /// The picture as something to copy from.
    source: glow::Framebuffer,
    size: (i32, i32),
}

impl Painter {
    /// # Safety
    /// An OpenGL context of version 3.0 or later has to be current on this thread, `load` has to give the functions
    /// of that context, and it has to be current again whenever another function of the painter is called.
    pub unsafe fn new(load: impl FnMut(&CStr) -> *const c_void) -> Result<Self, String> {
        // SAFETY: the context is current and the functions are its own, as the caller promised.
        unsafe {
            let gl = glow::Context::from_loader_function_cstr(load);
            let texture = gl.create_texture()?;
            let source = gl.create_framebuffer()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (what, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                // There are no smaller copies of it for a distance.
                (glow::TEXTURE_MAX_LEVEL, 0),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, what, value as i32);
            }
            gl.disable(glow::SCISSOR_TEST);
            Ok(Self { gl, texture, source, size: (0, 0) })
        }
    }

    /// Brings what is new of the picture into the texture.
    ///
    /// # Safety
    /// As for [`new`](Self::new).
    pub unsafe fn upload(&mut self, picture: &Picture, news: News) {
        let size = (picture.width as i32, picture.height as i32);
        let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
        // SAFETY: the context is current. The slices hold exactly width times rows pixels of four bytes, which is what
        // OpenGL reads with the alignment of four that it has from the start.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            match news {
                News::Nothing => {}
                News::Rows(rows) if size == self.size => {
                    let pixels = glow::PixelUnpackData::Slice(Some(picture.rows(rows.clone())));
                    let (from, count) = (rows.start as i32, rows.len() as i32);
                    self.gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, from, size.0, count, format, kind, pixels);
                }
                _ if size.0 > 0 && size.1 > 0 => {
                    let pixels = glow::PixelUnpackData::Slice(Some(&picture.pixels));
                    self.gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, size.0, size.1, 0, format, kind, pixels);
                    self.gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.source));
                    let (target, point) = (glow::READ_FRAMEBUFFER, glow::COLOR_ATTACHMENT0);
                    self.gl.framebuffer_texture_2d(target, point, glow::TEXTURE_2D, Some(self.texture), 0);
                }
                _ => {}
            }
        }
        self.size = size;
    }

    /// Fills the window with the texture, from its top left corner. What the picture does not cover is black.
    ///
    /// # Safety
    /// As for [`new`](Self::new).
    pub unsafe fn show(&self, window: (i32, i32), scale: i32) {
        let (w, h) = self.size;
        // SAFETY: the context is current; the source has a texture of the size given here, or nothing is copied.
        unsafe {
            self.gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
            if w * scale < window.0 || h * scale < window.1 {
                self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
                self.gl.clear(glow::COLOR_BUFFER_BIT);
            }
            if w > 0 && h > 0 {
                self.gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.source));
                // The window counts its rows from the bottom.
                let (top, bottom) = (window.1, window.1 - h * scale);
                self.gl.blit_framebuffer(0, 0, w, h, 0, top, w * scale, bottom, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            }
        }
    }

    /// What is in the window's back buffer now, row by row from the top.
    ///
    /// # Safety
    /// As for [`new`](Self::new).
    pub unsafe fn read(&self, window: (i32, i32)) -> Vec<u8> {
        let stride = window.0.max(0) as usize * 4;
        let mut pixels = vec![0; stride * window.1.max(0) as usize];
        // SAFETY: the context is current; the buffer has room for every pixel of the window at four bytes each.
        unsafe {
            self.gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
            let into = glow::PixelPackData::Slice(Some(&mut pixels));
            self.gl.read_pixels(0, 0, window.0, window.1, glow::RGBA, glow::UNSIGNED_BYTE, into);
        }
        pixels.chunks(stride.max(1)).rev().flatten().copied().collect()
    }

    /// What OpenGL has to complain about since it was asked last.
    ///
    /// # Safety
    /// As for [`new`](Self::new).
    pub unsafe fn error(&self) -> Option<u32> {
        // SAFETY: the context is current.
        Some(unsafe { self.gl.get_error() }).filter(|error| *error != glow::NO_ERROR)
    }
}
