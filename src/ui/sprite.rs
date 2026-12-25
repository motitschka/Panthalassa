//! The 16-bit shark of the Minimal design: a sheet of small pictures, which are the shark's own model in
//! a few fat pixels (`scene/shark/sheet.rs` draws them).

/// A picture's width and height in fat pixels, and where in it the shark stands.
pub const CELL: usize = 96;
pub const FEET: (usize, usize) = (48, 84);
/// The size of a fat pixel on the design.
pub const PIXEL: f32 = 4.0;

pub const SHEET: &[u8] = include_bytes!("../../assets/sprites/shark.png");

/// What the shark does: a row of pictures in the sheet. In the ones from the side it goes to the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Stand,
    Blink,
    Wave,
    Run,
    Crouch,
    /// Over to somewhere else, seen from the side.
    Leap,
    /// On the spot.
    Hop,
    Fly,
    Sleep,
}

impl Act {
    /// In the order of the sheet's rows.
    pub const ALL: [Act; 9] = [
        Act::Stand,
        Act::Blink,
        Act::Wave,
        Act::Run,
        Act::Crouch,
        Act::Leap,
        Act::Hop,
        Act::Fly,
        Act::Sleep,
    ];
    /// The most pictures a row has.
    pub const MOST: usize = 8;

    pub const fn frames(self) -> usize {
        match self {
            Act::Stand | Act::Run => 8,
            Act::Blink | Act::Crouch => 1,
            Act::Wave | Act::Hop | Act::Fly | Act::Sleep => 4,
            Act::Leap => 5,
        }
    }
}

/// One picture of the shark, standing at `at` on the canvas; turned round if `flipped`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    pub act: Act,
    pub frame: usize,
    pub at: (f32, f32),
    pub flipped: bool,
}
