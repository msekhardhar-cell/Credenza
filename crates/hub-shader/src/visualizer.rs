//! What moves with the music, drawn by a shader below the player's own scene.

use std::ffi::{CStr, c_void};

use glow::HasContext;

use crate::gl::{Error, Picture, Shape, State, compile, open, texture};

/// How many parts the spectrum has.
pub const BANDS: usize = 64;
/// How many points the wave has.
pub const WAVE: usize = 512;
/// How many moments the history has.
pub const ROWS: usize = 256;

const COMMON: &str = include_str!("../shaders/music.glsl");
/// Draws the picture that [`Visual::Warp`] shows.
const SPREAD: &str = include_str!("../shaders/spread.glsl");
/// Shows what was drawn smaller than the window.
const ENLARGE: &str = include_str!("../shaders/enlarge.glsl");
/// The textures with what is heard, in the order of their units.
const TEXTURES: [&str; 4] = ["spectrum", "wave", "peaks", "history"];
/// The unit after them, for the picture before.
const BEFORE: u32 = TEXTURES.len() as u32;
/// The most rows of pixels of what is not drawn into the window at once. More can hardly be told
/// apart there, as it is soft.
const MOST: u32 = 1080;

/// What there is to see.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Visual {
    /// A bar for each part of the spectrum, from the bottom up.
    Bars,
    /// The same around the cover, which has to be round.
    Ring,
    /// The wave itself.
    Wave,
    /// Colors that flow.
    Flow,
    /// The spectrum as columns of lights, with peaks that stay for a moment.
    Analyzer,
    /// Bars on both sides of the cover, up and down.
    Mirror,
    /// Flames as high as the spectrum.
    Fire,
    /// Stars that fly by, out of the cover, which has to be round.
    Stars,
    /// What was heard, on the walls of a tunnel out of the cover, which has to be round.
    Tunnel,
    /// What was heard, as lines one behind the other. There is no room for a cover.
    Ridges,
    /// What was heard, by time and tone. There is no room for a cover.
    Spectrogram,
    /// The wave, with each picture made of the one before. There is no room for a cover.
    Warp,
}

impl Visual {
    /// Those there are.
    pub const ALL: [Self; 12] = [
        Self::Bars,
        Self::Ring,
        Self::Wave,
        Self::Flow,
        Self::Analyzer,
        Self::Mirror,
        Self::Fire,
        Self::Stars,
        Self::Tunnel,
        Self::Ridges,
        Self::Spectrogram,
        Self::Warp,
    ];

    /// Whether an integrated GPU cannot draw it in time with all the pixels of a 4K screen.
    fn is_costly(self) -> bool {
        matches!(self, Self::Fire | Self::Stars | Self::Ridges)
    }

    fn source(self) -> (&'static str, &'static str) {
        match self {
            Self::Bars => ("bars", include_str!("../shaders/bars.glsl")),
            Self::Ring => ("ring", include_str!("../shaders/ring.glsl")),
            Self::Wave => ("wave", include_str!("../shaders/wave.glsl")),
            Self::Flow => ("flow", include_str!("../shaders/flow.glsl")),
            Self::Analyzer => ("analyzer", include_str!("../shaders/analyzer.glsl")),
            Self::Mirror => ("mirror", include_str!("../shaders/mirror.glsl")),
            Self::Fire => ("fire", include_str!("../shaders/fire.glsl")),
            Self::Stars => ("stars", include_str!("../shaders/stars.glsl")),
            Self::Tunnel => ("tunnel", include_str!("../shaders/tunnel.glsl")),
            Self::Ridges => ("ridges", include_str!("../shaders/ridges.glsl")),
            Self::Spectrogram => ("spectrogram", include_str!("../shaders/spectrogram.glsl")),
            Self::Warp => ("warp", include_str!("../shaders/warp.glsl")),
        }
    }
}

/// What is heard at one moment.
#[derive(Clone, Copy, Debug)]
pub struct Sound<'a> {
    /// How strong each part of the spectrum is, from low to high; each from 0 to 1.
    pub spectrum: &'a [f32; BANDS],
    /// The wave, each point from -1 to 1.
    pub wave: &'a [f32; WAVE],
    /// The highest each part of the spectrum was lately.
    pub peaks: &'a [f32; BANDS],
    /// The spectrum as it was at moments that are equally far apart, the latest first.
    pub history: &'a [[f32; BANDS]; ROWS],
    /// How many moments there have been, with the part of the next that is over. It may start
    /// over, at a multiple of 4.
    pub written: f32,
}

/// Everything else about a frame. Colors are red, green and blue from 0 to 1, lengths logical
/// pixels.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The size of the window in real pixels.
    pub pixels: (u32, u32),
    /// How many real pixels a logical one has.
    pub scale: f32,
    /// What everything is drawn on.
    pub background: [f32; 3],
    /// The color of what is quiet.
    pub low: [f32; 3],
    /// The color of what is loud.
    pub high: [f32; 3],
    /// Where the cover is.
    pub cover: Shape,
    /// How far the cover can be seen, from 0 to 1.
    pub shown: f32,
    /// How far everything has moved. It may run faster or slower than time.
    pub phase: f32,
    /// How strong the lowest tones are, from 0 to 1.
    pub beat: f32,
    /// How many seconds have passed since the last frame.
    pub passed: f32,
}

/// Draws visuals with one OpenGL context.
pub struct Visualizer {
    gl: glow::Context,
    vertices: glow::VertexArray,
    textures: [glow::Texture; TEXTURES.len()],
    programs: [glow::Program; Visual::ALL.len()],
    spread: glow::Program,
    enlarge: glow::Program,
    /// Nothing while all is drawn into the window at once.
    echo: Option<Echo>,
}

/// Two pictures to draw into by turns, so that each can be made of the other.
#[derive(Clone, Copy)]
struct Echo {
    size: (u32, u32),
    /// The latest one is first.
    pictures: [(glow::Framebuffer, glow::Texture); 2],
}

impl Visualizer {
    /// Gets every visual ready. `load` finds the functions of OpenGL.
    ///
    /// # Safety
    ///
    /// `load` has to return the functions of the current OpenGL context, or null. The same
    /// context has to be current whenever another method is called.
    pub unsafe fn new(load: impl FnMut(&CStr) -> *const c_void) -> Result<Self, Error> {
        // SAFETY: the context is current and `load` is right, as the caller promises.
        unsafe {
            let (gl, header) = open(load)?;
            let mut programs = Vec::new();
            for visual in Visual::ALL {
                let (name, source) = visual.source();
                programs.push(compile(&gl, header, name, [COMMON, source])?);
            }
            let programs = <[_; Visual::ALL.len()]>::try_from(programs)
                .map_err(|_| Error::OpenGl("shaders are missing".into()))?;
            let vertices = gl.create_vertex_array().map_err(Error::OpenGl)?;
            let spread = compile(&gl, header, "spread", [COMMON, SPREAD])?;
            let enlarge = compile(&gl, header, "enlarge", [COMMON, ENLARGE])?;
            let textures = [
                table(&gl, BANDS, 1)?,
                table(&gl, WAVE, 1)?,
                table(&gl, BANDS, 1)?,
                table(&gl, BANDS, ROWS)?,
            ];
            Ok(Self {
                gl,
                vertices,
                textures,
                programs,
                spread,
                enlarge,
                echo: None,
            })
        }
    }

    /// Fills the window with `visual`. All state of OpenGL is left as it was.
    pub fn draw(&mut self, visual: Visual, sound: Sound, scene: &Scene) -> Result<(), Error> {
        let (width, height) = scene.pixels;
        if width == 0 || height == 0 || scene.scale <= 0.0 {
            return Ok(());
        }
        // SAFETY: the context is current, as promised in `new`.
        unsafe {
            let state = State::save(&self.gl);
            let done = self.draw_over(visual, sound, scene);
            state.restore(&self.gl);
            done
        }
    }

    /// Does so, and leaves the state of OpenGL to others.
    ///
    /// # Safety
    ///
    /// The context has to be current.
    unsafe fn draw_over(
        &mut self,
        visual: Visual,
        sound: Sound,
        scene: &Scene,
    ) -> Result<(), Error> {
        // SAFETY: the context is current, as the caller promises.
        unsafe {
            // What is drawn into a picture first, and what shows that.
            let program = self.programs[visual as usize];
            let (first, last) = if visual == Visual::Warp {
                (Some(self.spread), program)
            } else if visual.is_costly() && scene.pixels.1 > MOST {
                (Some(program), self.enlarge)
            } else {
                (None, program)
            };
            if first.is_some() {
                self.make_room(scene.pixels)?;
            } else {
                self.forget();
            }
            let gl = &self.gl;
            gl.bind_vertex_array(Some(self.vertices));
            let tables = [
                sound.spectrum.as_slice(),
                sound.wave,
                sound.peaks,
                sound.history.as_flattened(),
            ];
            let widths = [BANDS, WAVE, BANDS, BANDS];
            let tables = tables.into_iter().zip(widths);
            for (unit, (texture, (values, width))) in
                self.textures.into_iter().zip(tables).enumerate()
            {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                fill(gl, values, width);
            }
            if let (Some(first), Some(echo)) = (first, &mut self.echo) {
                let window = targets(gl);
                let [(_, before), (target, next)] = echo.pictures;
                gl.active_texture(glow::TEXTURE0 + BEFORE);
                gl.bind_texture(glow::TEXTURE_2D, Some(before));
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
                let smaller = Scene {
                    pixels: echo.size,
                    scale: scene.scale * echo.size.1 as f32 / scene.pixels.1 as f32,
                    ..*scene
                };
                cover_all(gl, first, &smaller, sound.written);
                bind_targets(gl, window);
                gl.bind_texture(glow::TEXTURE_2D, Some(next));
                echo.pictures.swap(0, 1);
            }
            cover_all(gl, last, scene, sound.written);
        }
        Ok(())
    }

    /// Sees to it that there are pictures to draw into, dark ones at first, for a window of so
    /// many `pixels`.
    ///
    /// # Safety
    ///
    /// The context has to be current.
    unsafe fn make_room(&mut self, (width, height): (u32, u32)) -> Result<(), Error> {
        let rows = height.min(MOST);
        let size = ((width * rows / height).max(1), rows);
        if self.echo.as_ref().is_some_and(|echo| echo.size == size) {
            return Ok(());
        }
        // SAFETY: the context is current, as the caller promises.
        unsafe {
            self.forget();
            let pictures = [picture(&self.gl, size)?, picture(&self.gl, size)?];
            self.echo = Some(Echo { size, pictures });
        }
        Ok(())
    }

    /// Frees the pictures to draw into. They are large, and begin anew the next time.
    ///
    /// # Safety
    ///
    /// The context has to be current.
    unsafe fn forget(&mut self) {
        let echo = self.echo.take().into_iter();
        for (target, texture) in echo.flat_map(|echo| echo.pictures) {
            // SAFETY: the context is current, as the caller promises.
            unsafe {
                self.gl.delete_framebuffer(target);
                self.gl.delete_texture(texture);
            }
        }
    }

    /// Frees what it has in OpenGL.
    pub fn release(mut self) {
        // SAFETY: the context is current, as promised in `new`.
        unsafe {
            self.forget();
            let gl = &self.gl;
            for program in self.programs.into_iter().chain([self.spread, self.enlarge]) {
                gl.delete_program(program);
            }
            for texture in self.textures {
                gl.delete_texture(texture);
            }
            gl.delete_vertex_array(self.vertices);
        }
    }
}

/// Draws one triangle with `program` over all of `scene`.
///
/// # Safety
///
/// The context has to be current.
unsafe fn cover_all(gl: &glow::Context, program: glow::Program, scene: &Scene, written: f32) {
    let (width, height) = scene.pixels;
    // SAFETY: the context is current, as the caller promises.
    unsafe {
        gl.use_program(Some(program));
        gl.viewport(0, 0, width as i32, height as i32);
        set(gl, program, scene, written);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
}

/// What is drawn into, and what is read from.
///
/// # Safety
///
/// The context has to be current.
unsafe fn targets(gl: &glow::Context) -> [Option<glow::Framebuffer>; 2] {
    let both = [
        glow::DRAW_FRAMEBUFFER_BINDING,
        glow::READ_FRAMEBUFFER_BINDING,
    ];
    // SAFETY: the context is current, as the caller promises.
    both.map(|one| unsafe { gl.get_parameter_framebuffer(one) })
}

/// Goes back to what [`targets`] said.
///
/// # Safety
///
/// The context has to be the one that was asked, and current.
unsafe fn bind_targets(gl: &glow::Context, [drawn, read]: [Option<glow::Framebuffer>; 2]) {
    // SAFETY: the context is current, as the caller promises.
    unsafe {
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, drawn);
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, read);
    }
}

/// Makes a dark picture of this size that can be drawn into.
///
/// # Safety
///
/// The context has to be current. Changes what is bound to its current texture unit.
unsafe fn picture(
    gl: &glow::Context,
    (width, height): (u32, u32),
) -> Result<(glow::Framebuffer, glow::Texture), Error> {
    let dark = vec![0; width as usize * height as usize * 4];
    let dark = Picture {
        width,
        height,
        bytes: &dark,
    };
    // SAFETY: the context is current, as the caller promises.
    unsafe {
        let texture = texture(gl, dark)?;
        let window = targets(gl);
        let target = gl.create_framebuffer().map_err(Error::OpenGl)?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
        let (place, kind) = (glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D);
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, place, kind, Some(texture), 0);
        bind_targets(gl, window);
        Ok((target, texture))
    }
}

/// Makes a texture for rows of numbers.
///
/// # Safety
///
/// The context has to be current.
unsafe fn table(gl: &glow::Context, width: usize, rows: usize) -> Result<glow::Texture, Error> {
    // SAFETY: the context is current, as the caller promises.
    unsafe {
        let before = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
        let texture = gl.create_texture().map_err(Error::OpenGl)?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        // Those with 32 bits cannot be interpolated everywhere.
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::R16F as i32,
            width as i32,
            rows as i32,
            0,
            glow::RED,
            glow::FLOAT,
            glow::PixelUnpackData::Slice(None),
        );
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
        }
        gl.bind_texture(glow::TEXTURE_2D, before);
        Ok(texture)
    }
}

/// Puts `values` into the texture from [`table`] that is bound, in rows of this `width`.
///
/// # Safety
///
/// The context has to be current, and the texture has to be as large as that.
unsafe fn fill(gl: &glow::Context, values: &[f32], width: usize) {
    let bytes: Vec<u8> = values.iter().flat_map(|one| one.to_ne_bytes()).collect();
    // SAFETY: the context is current, as the caller promises, and there are four bytes for
    // each value. All rows have an even number of them, so their alignment does not matter.
    unsafe {
        gl.tex_sub_image_2d(
            glow::TEXTURE_2D,
            0,
            0,
            0,
            width as i32,
            (values.len() / width) as i32,
            glow::RED,
            glow::FLOAT,
            glow::PixelUnpackData::Slice(Some(&bytes)),
        );
    }
}

/// Passes `scene` to `program`, which is in use. A shader has only what it needs.
///
/// # Safety
///
/// The context has to be current.
unsafe fn set(gl: &glow::Context, program: glow::Program, scene: &Scene, written: f32) {
    let (width, height) = (scene.pixels.0 as f32, scene.pixels.1 as f32);
    let cover = scene.cover;
    // SAFETY: the context is current, as the caller promises.
    unsafe {
        let at = |name| gl.get_uniform_location(program, name);
        for (unit, name) in TEXTURES.into_iter().enumerate() {
            gl.uniform_1_i32(at(name).as_ref(), unit as i32);
        }
        gl.uniform_1_i32(at("before").as_ref(), BEFORE as i32);
        for (name, value) in [
            ("written", written),
            ("shown", scene.shown),
            ("passed", scene.passed),
            ("scale", scene.scale),
            ("phase", scene.phase),
            ("beat", scene.beat),
        ] {
            gl.uniform_1_f32(at(name).as_ref(), value);
        }
        for (name, [red, green, blue]) in [
            ("background", scene.background),
            ("low", scene.low),
            ("high", scene.high),
        ] {
            gl.uniform_3_f32(at(name).as_ref(), red, green, blue);
        }
        let size = (width / scene.scale, height / scene.scale);
        gl.uniform_2_f32(at("size").as_ref(), size.0, size.1);
        let place = at("cover");
        gl.uniform_4_f32(place.as_ref(), cover.x, cover.y, cover.width, cover.height);
    }
}
