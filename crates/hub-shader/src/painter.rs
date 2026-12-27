//! Drawing with OpenGL into a frame that someone else is drawing too.

use std::ffi::{CStr, c_void};

use glow::HasContext;
use resvg::{tiny_skia, usvg};

use crate::gl::{Error, Picture, Shape, State, UNITS, compile, open, texture};
use crate::{Backdrop, Drawing};

const COMMON: &str = include_str!("../shaders/common.glsl");

/// The textures, in the order of their units. The drawing comes after those of [`Layer`].
const TEXTURES: [&str; UNITS] = ["first", "second", "frost_first", "frost_second", "drawing"];
const DRAWING_UNIT: usize = 4;

/// A picture that a backdrop is made of.
#[derive(Clone, Copy, Debug)]
pub enum Layer {
    /// One of the two that are faded between.
    First,
    /// The other.
    Second,
    /// The first, blurred.
    FrostFirst,
    /// The second, blurred.
    FrostSecond,
}

/// Everything about a frame that is not a picture. Colors are red, green and blue from 0
/// to 1, lengths logical pixels, and the rest goes from 0 to 1.
#[derive(Clone, Debug, Default)]
pub struct Uniforms {
    /// The size of the window in real pixels.
    pub pixels: (u32, u32),
    /// How many real pixels a logical one has.
    pub scale: f32,
    /// The theme's background.
    pub background: [f32; 3],
    /// The theme's surface color.
    pub surface: [f32; 3],
    /// How strongly the background covers the pictures.
    pub scrim: f32,
    /// From the first picture to the second.
    pub blend: f32,
    /// How much larger than the window the first picture is; 1 for not at all.
    pub zoom_first: f32,
    /// The same for the second.
    pub zoom_second: f32,
    /// How far there is a picture.
    pub presence: f32,
    /// How far something is over the backdrop that has to be legible.
    pub covered: f32,
    /// How far the theme's background still hides everything above `top`.
    pub veil: f32,
    /// How far down that reaches.
    pub top: f32,
    /// Where there is glass over it, behind which it is blurred.
    pub glass: [Shape; 2],
}

/// A backdrop that is ready to be drawn.
struct Program {
    backdrop: &'static Backdrop,
    program: glow::Program,
    drawing: Option<(usvg::Tree, &'static Drawing)>,
    /// The drawing at the size of the window it was last drawn for.
    drawn: Option<(glow::Texture, (u32, u32))>,
}

/// Draws backdrops with one OpenGL context.
pub struct Painter {
    gl: glow::Context,
    /// The first lines of every shader.
    header: &'static str,
    vertices: glow::VertexArray,
    layers: [glow::Texture; DRAWING_UNIT],
    programs: Vec<Program>,
}

impl Painter {
    /// Sets up what all backdrops need. `load` finds the functions of OpenGL.
    ///
    /// # Safety
    ///
    /// `load` has to return the functions of the current OpenGL context, or null. The same
    /// context has to be current whenever another method is called.
    pub unsafe fn new(load: impl FnMut(&CStr) -> *const c_void) -> Result<Self, Error> {
        // SAFETY: the context is current and `load` is right, as the caller promises.
        unsafe {
            let (gl, header) = open(load)?;
            let vertices = gl.create_vertex_array().map_err(Error::OpenGl)?;
            let black = Picture {
                width: 1,
                height: 1,
                bytes: &[0, 0, 0],
            };
            let mut layers = Vec::new();
            for _ in 0..DRAWING_UNIT {
                layers.push(texture(&gl, black)?);
            }
            let layers = <[_; DRAWING_UNIT]>::try_from(layers)
                .map_err(|_| Error::OpenGl("textures are missing".into()))?;
            Ok(Self {
                gl,
                header,
                vertices,
                layers,
                programs: Vec::new(),
            })
        }
    }

    /// Makes `backdrop` ready to be drawn, with the text of its drawing if it has one.
    pub fn prepare(
        &mut self,
        backdrop: &'static Backdrop,
        drawing: Option<&str>,
    ) -> Result<(), Error> {
        if self.program(backdrop).is_some() {
            return Ok(());
        }
        let broken = |reason: String| Error::Drawing {
            name: backdrop.name,
            reason,
        };
        let drawing = match (&backdrop.drawing, drawing) {
            (None, _) => None,
            (Some(_), None) => return Err(broken("it is missing".into())),
            (Some(how), Some(text)) => {
                let tree = usvg::Tree::from_str(text, &usvg::Options::default());
                Some((tree.map_err(|error| broken(error.to_string()))?, how))
            }
        };
        // SAFETY: the context is current, as promised in `new`.
        let program = unsafe {
            let parts = [COMMON, backdrop.source];
            compile(&self.gl, self.header, backdrop.name, parts)?
        };
        self.programs.push(Program {
            backdrop,
            program,
            drawing,
            drawn: None,
        });
        Ok(())
    }

    fn program(&self, backdrop: &Backdrop) -> Option<usize> {
        let mut programs = self.programs.iter();
        programs.position(|program| std::ptr::eq(program.backdrop, backdrop))
    }

    /// Uses `picture` as `layer` from now on.
    pub fn set_picture(&mut self, layer: Layer, picture: Picture) -> Result<(), Error> {
        // SAFETY: the context is current, as promised in `new`.
        unsafe {
            let new = texture(&self.gl, picture)?;
            let old = std::mem::replace(&mut self.layers[layer as usize], new);
            self.gl.delete_texture(old);
        }
        Ok(())
    }

    /// Fills the window with `backdrop`, which has to be prepared. All state of OpenGL is
    /// left as it was.
    pub fn draw(&mut self, backdrop: &Backdrop, uniforms: &Uniforms) -> Result<(), Error> {
        let Some(index) = self.program(backdrop) else {
            return Err(Error::OpenGl(format!("{} is not ready", backdrop.name)));
        };
        let (gl, program) = (&self.gl, &mut self.programs[index]);
        let (width, height) = uniforms.pixels;
        if width == 0 || height == 0 {
            return Ok(());
        }
        // SAFETY: the context is current, as promised in `new`.
        unsafe {
            let mut textures = self.layers.to_vec();
            textures.extend(program.drawing_for(gl, uniforms.pixels)?);
            let state = State::save(gl);
            gl.use_program(Some(program.program));
            gl.bind_vertex_array(Some(self.vertices));
            gl.viewport(0, 0, width as i32, height as i32);
            for (unit, texture) in textures.into_iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            }
            set(gl, program, uniforms);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            state.restore(gl);
        }
        Ok(())
    }

    /// Frees what it has in OpenGL.
    pub fn release(self) {
        let gl = &self.gl;
        // SAFETY: the context is current, as promised in `new`.
        unsafe {
            for program in &self.programs {
                gl.delete_program(program.program);
                if let Some((texture, _)) = program.drawn {
                    gl.delete_texture(texture);
                }
            }
            for texture in self.layers {
                gl.delete_texture(texture);
            }
            gl.delete_vertex_array(self.vertices);
        }
    }
}

impl Program {
    /// The drawing for a window of this size, if the backdrop has one.
    ///
    /// # Safety
    ///
    /// The context has to be current.
    unsafe fn drawing_for(
        &mut self,
        gl: &glow::Context,
        size: (u32, u32),
    ) -> Result<Option<glow::Texture>, Error> {
        let Some((tree, how)) = &self.drawing else {
            return Ok(None);
        };
        if let Some((texture, of)) = self.drawn
            && of == size
        {
            return Ok(Some(texture));
        }
        let Some(mut pixels) = tiny_skia::Pixmap::new(size.0, size.1) else {
            return Err(Error::Drawing {
                name: self.backdrop.name,
                reason: format!("it cannot be {} x {} pixels large", size.0, size.1),
            });
        };
        resvg::render(tree, fit(tree.size(), size, how.cut), &mut pixels.as_mut());
        // SAFETY: the context is current, as the caller promises.
        unsafe {
            let picture = Picture {
                width: size.0,
                height: size.1,
                bytes: pixels.data(),
            };
            let new = texture(gl, picture)?;
            // Smaller versions of it, to blur it with.
            let before = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
            gl.bind_texture(glow::TEXTURE_2D, Some(new));
            gl.generate_mipmap(glow::TEXTURE_2D);
            let filter = glow::LINEAR_MIPMAP_LINEAR as i32;
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, filter);
            gl.bind_texture(glow::TEXTURE_2D, before);
            if let Some((old, _)) = self.drawn.replace((new, size)) {
                gl.delete_texture(old);
            }
            Ok(Some(new))
        }
    }
}

/// Makes something of the size `from` fill a window, stretched or cut to its shape.
fn fit(from: tiny_skia::Size, to: (u32, u32), cut: bool) -> tiny_skia::Transform {
    let (width, height) = (to.0 as f32, to.1 as f32);
    let (mut x, mut y) = (width / from.width(), height / from.height());
    if cut {
        x = x.max(y);
        y = x;
    }
    let left = (width - from.width() * x) / 2.0;
    let top = (height - from.height() * y) / 2.0;
    tiny_skia::Transform::from_row(x, 0.0, 0.0, y, left, top)
}

/// Passes `uniforms` to `program`, which is in use. A shader has only those it needs.
///
/// # Safety
///
/// The context has to be current.
unsafe fn set(gl: &glow::Context, program: &Program, uniforms: &Uniforms) {
    let Uniforms {
        pixels,
        scale,
        glass,
        ..
    } = *uniforms;
    let cover = program.drawing.as_ref().map_or(0.0, |(_, how)| how.cover);
    // SAFETY: the context is current, as the caller promises.
    unsafe {
        let at = |name| gl.get_uniform_location(program.program, name);
        for (unit, name) in TEXTURES.into_iter().enumerate() {
            gl.uniform_1_i32(at(name).as_ref(), unit as i32);
        }
        for (name, value) in [
            ("scale", scale),
            ("scrim", uniforms.scrim),
            ("blend", uniforms.blend),
            ("zoom_first", uniforms.zoom_first),
            ("zoom_second", uniforms.zoom_second),
            ("presence", uniforms.presence),
            ("covered", uniforms.covered),
            ("cover", cover),
            ("veil", uniforms.veil),
            ("top", uniforms.top),
        ] {
            gl.uniform_1_f32(at(name).as_ref(), value);
        }
        for (name, [red, green, blue]) in [
            ("background", uniforms.background),
            ("surface", uniforms.surface),
        ] {
            gl.uniform_3_f32(at(name).as_ref(), red, green, blue);
        }
        let (width, height) = (pixels.0 as f32 / scale, pixels.1 as f32 / scale);
        gl.uniform_2_f32(at("size").as_ref(), width, height);
        let place = at("glass");
        let panes = glass.map(|pane| [pane.x, pane.y, pane.width, pane.height]);
        gl.uniform_4_f32_slice(place.as_ref(), panes.as_flattened());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_stretched_or_cut_to_the_window() {
        let from = tiny_skia::Size::from_wh(100.0, 100.0).unwrap();
        let corners = |cut| {
            let mut points = [(0.0, 0.0), (100.0, 100.0)].map(tiny_skia::Point::from);
            fit(from, (400, 200), cut).map_points(&mut points);
            points.map(|point| (point.x, point.y))
        };
        assert_eq!(corners(false), [(0.0, 0.0), (400.0, 200.0)]);
        assert_eq!(corners(true), [(0.0, -100.0), (400.0, 300.0)]);
    }
}
