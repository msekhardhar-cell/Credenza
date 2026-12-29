//! The pointer where there is no desktop that draws one: an arrow, whatever a program calls it.

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::gles::{GlesError, GlesRenderer};
use smithay::utils::{Logical, Point, Transform};

/// White within a black line.
const LOOK: [&str; 17] = [
    "#...........",
    "##..........",
    "#o#.........",
    "#oo#........",
    "#ooo#.......",
    "#oooo#......",
    "#ooooo#.....",
    "#oooooo#....",
    "#ooooooo#...",
    "#oooooooo#..",
    "#ooooooooo#.",
    "#oooooo#####",
    "#ooo#oo#....",
    "#oo##oo#....",
    "#o#..#oo#...",
    "##...#oo#...",
    "......##....",
];
/// For every so many rows of the screen, a dot of it is one pixel larger.
const ROWS_PER_PIXEL: i32 = 800;

#[derive(Default)]
pub struct Arrow {
    /// How it is drawn, and how large each of its dots is there.
    drawn: Option<(i32, MemoryRenderBuffer)>,
}

impl Arrow {
    /// What to draw for it, with its tip `at` this place of a screen with so many `rows`.
    pub fn element(
        &mut self,
        renderer: &mut GlesRenderer,
        at: Point<f64, Logical>,
        rows: i32,
    ) -> Result<MemoryRenderBufferRenderElement<GlesRenderer>, GlesError> {
        let dot = 1 + rows / ROWS_PER_PIXEL;
        if self.drawn.as_ref().is_none_or(|(drawn, _)| *drawn != dot) {
            self.drawn = None;
        }
        let (_, buffer) = self.drawn.get_or_insert_with(|| (dot, draw(dot)));
        let at = at.to_physical(1.0).to_i32_round::<i32>().to_f64();
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            at,
            buffer,
            None,
            None,
            None,
            Kind::Cursor,
        )
    }
}

fn draw(dot: i32) -> MemoryRenderBuffer {
    let times = usize::try_from(dot).unwrap_or(1);
    let mut pixels = Vec::new();
    for row in LOOK {
        let row: Vec<u8> = row
            .bytes()
            .flat_map(|dot| {
                let color: [u8; 4] = match dot {
                    b'#' => [0, 0, 0, 255],
                    b'o' => [255; 4],
                    _ => [0; 4],
                };
                std::iter::repeat_n(color, times).flatten()
            })
            .collect();
        for _ in 0..times {
            pixels.extend_from_slice(&row);
        }
    }
    let size = (LOOK[0].len() as i32 * dot, LOOK.len() as i32 * dot);
    MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, size, 1, Transform::Normal, None)
}
