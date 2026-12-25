//! Draws the 16-bit shark of the Minimal design, `assets/sprites/shark.png`, from the shark's own
//! model: each picture of it in a few fat pixels and [`COLOURS`], with an ink line round it.
//!
//! After a change of the model or of a pose:
//!
//!     WRITE_SPRITES=1 cargo test the_sprites_are_the_sharks

use super::*;
use crate::scene::models::Models;
use crate::ui::sprite::{Act, CELL, FEET};

/// The model's unit in fat pixels.
const SIZE: f32 = 28.0;
/// Looked at from a little above.
const PITCH: f32 = 0.16;
/// Points tried in each fat pixel, each way.
const TRIES: usize = 5;

/// How far down a lid is ink.
const LASH: f32 = -0.06;

const INK: u32 = 0x0B2350;
/// The sprite's colours in families from light to dark. The model's colours fall into the family
/// that is nearest to them, and the light picks one of it.
const COLOURS: [&[u32]; 9] = [
    &[0xFF6B57, 0xEE2B33, 0xB8121F, 0x7C0C22],
    &[0xFFF6E8, 0xFFF1E4, 0xE8BC9C],
    &[0x5D0B22],
    &[0xFF7D8C],
    &[0x6BE0F7, 0x22C3EE, 0x1577B5],
    &[0xFFE66B, 0xFFD21F, 0xD98E0C],
    &[0xB8743A, 0x7C4A22],
    &[INK],
    &[0xD4F779, 0xB7F03C, 0x5FA82B],
];

/// Asleep, or with its eyes shut for a moment.
#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    Open,
    Shut,
}

struct Shot {
    joints: Vec<(J, f32)>,
    air: Option<Air>,
    stance: Stance,
    /// How it is turned: 0 to the player, a quarter to the right.
    yaw: f32,
    /// The time in seconds, for what moves by itself.
    t: f32,
    eyes: Eyes,
    pocketed: bool,
    empty_handed: bool,
    wave: Option<f32>,
    /// How far to the right of its place and under it it is drawn, in fat pixels.
    by: (f32, f32),
}

const STANDS: Shot = Shot {
    joints: Vec::new(),
    air: None,
    stance: Stance::Stroll,
    yaw: -0.42,
    t: 0.0,
    eyes: Eyes::Open,
    pocketed: false,
    empty_handed: false,
    wave: None,
    by: (0.0, 0.0),
};
const SIDE: f32 = 1.12;

/// What the shark does in picture `i` of `act`.
fn shot(act: Act, i: usize) -> Shot {
    let n = act.frames();
    let k = i as f32 / n as f32;
    // Its tail goes there and back once in this time, and it breathes twice.
    let sway = std::f32::consts::TAU / 2.6 * k;
    let pocketed = Shot {
        pocketed: true,
        ..STANDS
    };
    match act {
        Act::Stand => Shot { t: sway, ..STANDS },
        Act::Blink => Shot {
            eyes: Eyes::Shut,
            ..STANDS
        },
        Act::Wave => Shot {
            t: sway,
            wave: Some(k),
            ..STANDS
        },
        Act::Run => {
            let step = |k: f32| {
                let (s, c) = (k * std::f32::consts::TAU).sin_cos();
                (
                    c * 0.52,
                    (s * 0.42).max(0.0),
                    if s > 0.0 { 0.8 * s } else { 0.25 * s },
                )
            };
            let (left, right) = (step(k), step(k + 0.5));
            let bounce = (k * 2.0 * std::f32::consts::TAU).cos();
            Shot {
                joints: vec![
                    (J::Up, 0.68 + 0.05 * bounce),
                    (J::Lean, 0.3),
                    (J::HeadX, -0.22),
                    (J::LeftZ, left.0),
                    (J::LeftY, left.1),
                    (J::LeftTilt, left.2),
                    (J::RightZ, right.0),
                    (J::RightY, right.1),
                    (J::RightTilt, right.2),
                    (J::HandX, -0.62),
                    (J::HandY, 0.85),
                    (J::HandZ, -left.0 * 1.1 + 0.1),
                    (J::TailY, 0.5 + 0.12 * bounce),
                ],
                yaw: SIDE,
                t: k * 0.6,
                ..pocketed
            }
        }
        Act::Crouch => Shot {
            joints: vec![
                (J::Up, 0.44),
                (J::Squash, 0.84),
                (J::Lean, 0.3),
                (J::HandY, 0.5),
                (J::HandZ, -0.4),
            ],
            yaw: SIDE * 0.7,
            ..pocketed
        },
        Act::Leap => Shot {
            air: Some(Air::during(0.08 + 0.84 * i as f32 / (n - 1) as f32)),
            yaw: SIDE,
            ..pocketed
        },
        Act::Hop => Shot {
            air: Some(TUCK),
            t: sway,
            ..pocketed
        },
        Act::Fly => Shot {
            air: Some(GLIDE),
            yaw: SIDE,
            t: k * 1.2,
            by: (-7.0, 0.0),
            ..pocketed
        },
        Act::Sleep => Shot {
            joints: [
                NAP.as_slice(),
                &[
                    (J::HeadX, 0.02),
                    (J::Squash, 1.0 + 0.035 * (k * std::f32::consts::TAU).sin()),
                ],
            ]
            .concat(),
            stance: Stance::Sit,
            empty_handed: true,
            eyes: Eyes::Shut,
            // The feet of its stretched legs are where it would stand.
            by: (0.0, -6.0),
            ..STANDS
        },
    }
}

/// One picture: a place in [`COLOURS`]' colours, or nothing, for each fat pixel.
type Cell = Vec<Option<u32>>;

fn take(models: &Models, shot: &Shot) -> Cell {
    let mut shark = Shark::new(Place::default(), shot.stance);
    for &(joint, x) in &shot.joints {
        shark.joint(joint).set(x);
    }
    if let Some(air) = shot.air {
        (shark.air, shark.airborne) = (1.0, air);
    }
    shark.turn.set(shot.yaw);
    shark.empty_handed = shot.empty_handed;
    shark.asleep = shot.eyes == Eyes::Shut;
    shark.handheld.pocketed = if shot.pocketed { 1.0 } else { 0.0 };
    if let Some(k) = shot.wave {
        shark.waving = 0.8 + k * std::f32::consts::TAU / 13.0;
    }
    let mut list = DrawList::default();
    let held = shark.in_hand();
    shark.draw(&mut list, held, shot.t, 1.0, false);
    if shot.stance == Stance::Sit {
        // What stands on the ground isn't held.
        list.draws
            .retain(|d| !matches!(d.part, Part::HandheldTop | Part::HandheldBottom));
    }
    draw(models, &list, shot.by)
}

/// What is seen at a point: how near it is, its family and shade, and the part it is of.
#[derive(Clone, Copy)]
struct Seen {
    near: f32,
    family: usize,
    shade: usize,
    part: Part,
}

fn family(c: V3) -> usize {
    let far = |hex: u32| {
        let d = sub(c, crate::scene::models::rgb(hex));
        dot(d, d)
    };
    let nearest = |f: &[u32]| f.iter().map(|&h| far(h)).fold(f32::INFINITY, f32::min);
    (0..COLOURS.len())
        .min_by(|&a, &b| nearest(COLOURS[a]).total_cmp(&nearest(COLOURS[b])))
        .unwrap()
}

fn draw(models: &Models, list: &DrawList, by: (f32, f32)) -> Cell {
    let across = CELL * TRIES;
    let mut seen: Vec<Option<Seen>> = vec![None; across * across];
    let view = mm([
        shift(FEET.0 as f32 + by.0, FEET.1 as f32 - 2.0 + by.1, 0.0),
        stretch(SIZE, -SIZE, SIZE),
        turn_x(PITCH),
    ]);
    let light = unit([-0.45, 0.8, 0.55]);
    for d in &list.draws {
        let here = mul(&view, &d.at);
        for corners in models.corners[models.range(d.part)].as_chunks::<3>().0 {
            let world: [V3; 3] =
                std::array::from_fn(|i| at(&d.at, [corners[i][0], corners[i][1], corners[i][2]]));
            let p: [V3; 3] = std::array::from_fn(|i| {
                let [x, y, z] = at(&here, [corners[i][0], corners[i][1], corners[i][2]]);
                [x * TRIES as f32, y * TRIES as f32, z]
            });
            let mut normal = unit(cross(sub(world[1], world[0]), sub(world[2], world[0])));
            // Faces look either way round: the side that is seen counts.
            if at(&turn_x(PITCH), normal)[2] < 0.0 {
                normal = normal.map(|v| -v);
            }
            let colour = [corners[0][3], corners[0][4], corners[0][5]];
            // Shut eyes are a line in ink, or they wouldn't show.
            let is_lash = d.part == Part::Lid && corners.iter().map(|c| c[1]).sum::<f32>() / 3.0 < LASH;
            let family = if is_lash { 7 } else { family(colour) };
            let lit = dot(normal, light);
            let base = COLOURS[family];
            // What the model has darker by itself stays darker.
            let own = base
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    let far = |hex: u32| len(sub(colour, crate::scene::models::rgb(hex)));
                    far(**a).total_cmp(&far(**b))
                })
                .unwrap()
                .0;
            let shade = own as i32
                + if lit > 0.86 {
                    -1
                } else if lit > 0.18 {
                    0
                } else {
                    1
                };
            let shade = shade.clamp(0, base.len() as i32 - 1) as usize;
            let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
            if area.abs() < 1e-6 {
                continue;
            }
            let range = |i: usize| {
                let (a, b) = p
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q[i]), b.max(q[i])));
                (a.floor().max(0.0) as usize)..(b.ceil().clamp(0.0, across as f32) as usize)
            };
            for y in range(1) {
                for x in range(0) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let edge =
                        |a: V3, b: V3| ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area;
                    let (u, v, w) = (edge(p[1], p[2]), edge(p[2], p[0]), edge(p[0], p[1]));
                    if u < 0.0 || v < 0.0 || w < 0.0 {
                        continue;
                    }
                    let near = u * p[0][2] + v * p[1][2] + w * p[2][2];
                    let was = &mut seen[y * across + x];
                    if was.is_none_or(|s| s.near < near) {
                        *was = Some(Seen {
                            near,
                            family,
                            shade,
                            part: d.part,
                        });
                    }
                }
            }
        }
    }
    let fat: Vec<Option<Seen>> = (0..CELL * CELL)
        .map(|i| {
            let (x, y) = (i % CELL, i / CELL);
            let tried =
                (0..TRIES * TRIES).map(|j| seen[(y * TRIES + j / TRIES) * across + x * TRIES + j % TRIES]);
            vote(tried)
        })
        .collect();
    outline(&fat)
}

/// What a fat pixel shows of the points `tried` in it: what most of them show, but teeth and eyes
/// count for more.
fn vote(tried: impl Iterator<Item = Option<Seen>>) -> Option<Seen> {
    let mut votes: Vec<(Seen, f32)> = Vec::new();
    let mut none = 0.0;
    for s in tried {
        let Some(s) = s else {
            none += 1.0;
            continue;
        };
        let weight = match s.part {
            Part::Lid if s.family == 7 => 2.0,
            Part::Spark => 3.0,
            Part::Eye | Part::Pupil => 1.6,
            Part::Head | Part::Jaw if s.family == 1 => 1.5,
            _ => 1.0,
        };
        match votes
            .iter_mut()
            .find(|(v, _)| (v.family, v.shade) == (s.family, s.shade))
        {
            Some((v, n)) => {
                *n += weight;
                if v.near < s.near {
                    *v = s;
                }
            }
            None => votes.push((s, weight)),
        }
    }
    let all: f32 = votes.iter().map(|(_, n)| n).sum();
    if all < none {
        return None;
    }
    votes
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(s, _)| s)
}

/// Gives each pixel its colour, with ink round the whole and a darker line where one part is well
/// in front of another.
fn outline(fat: &[Option<Seen>]) -> Cell {
    const STEP: f32 = 0.2 * SIZE;
    let get = |x: i32, y: i32| {
        let inside = |v: i32| (0..CELL as i32).contains(&v);
        if inside(x) && inside(y) {
            fat[y as usize * CELL + x as usize]
        } else {
            None
        }
    };
    (0..CELL * CELL)
        .map(|i| {
            let (x, y) = ((i % CELL) as i32, (i / CELL) as i32);
            let beside = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].map(|(x, y)| get(x, y));
            let Some(s) = get(x, y) else {
                return beside.iter().any(Option::is_some).then_some(INK);
            };
            let family = COLOURS[s.family];
            let behind = beside
                .iter()
                .flatten()
                .any(|b| b.near - s.near > STEP && b.part != s.part);
            let last = family.len() - 1;
            Some(if behind && s.family != 7 {
                family[last]
            } else {
                family[s.shade]
            })
        })
        .collect()
}

#[test]
fn the_sprites_are_the_sharks() {
    let models = Models::build();
    let (w, h) = (Act::MOST * CELL, Act::ALL.len() * CELL);
    let mut sheet = image::RgbaImage::new(w as u32, h as u32);
    for (row, act) in Act::ALL.into_iter().enumerate() {
        for i in 0..act.frames() {
            for (n, c) in take(&models, &shot(act, i)).into_iter().enumerate() {
                let Some(c) = c else { continue };
                let (x, y) = (i * CELL + n % CELL, row * CELL + n / CELL);
                let [_, r, g, b] = c.to_be_bytes();
                sheet.put_pixel(x as u32, y as u32, image::Rgba([r, g, b, 255]));
            }
        }
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/sprites/shark.png");
    if std::env::var_os("WRITE_SPRITES").is_some() {
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};
        let file = std::fs::File::create(path).unwrap();
        let png = PngEncoder::new_with_quality(file, CompressionType::Best, FilterType::NoFilter);
        sheet.write_with_encoder(png).unwrap();
    }
    let kept = image::open(path).unwrap().into_rgba8();
    assert_eq!(kept.dimensions(), sheet.dimensions());
    // Another computer's sines may move an edge by a pixel.
    let others = kept.pixels().zip(sheet.pixels()).filter(|(a, b)| a != b).count();
    assert!(
        others < 200,
        "{others} pixels aren't the model's any more: see WRITE_SPRITES"
    );
}
