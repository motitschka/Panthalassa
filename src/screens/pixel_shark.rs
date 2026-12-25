//! The 16-bit shark of the Minimal design: where it stands on each page, and how it runs, jumps and
//! flies there as the player goes on.

use super::behind::middle_dy;
use super::flat;
use crate::scene::Subject;
use crate::scene::math::follow;
use crate::systems::SYSTEMS;
use crate::ui::bay::{self, Palette};
use crate::ui::gfx::{Gfx, Layer};
use crate::ui::sprite::{Act, PIXEL, Sprite};
use crate::ui::{Rect, anim::lerp};

/// How long it runs on the spot after the last move along a row, in seconds, and its pictures a second.
const RUNS_FOR: f32 = 0.42;
const RUN_FPS: f32 = 17.0;
/// How long a jump takes, and how much of that it crouches before and after.
const JUMP: f32 = 0.46;
const CROUCH: f32 = 0.06;
/// Systems that follow each other faster than this it passes in the air.
const FAST: f32 = 0.3;
/// How long it still flies after the last of them, and how high.
const FLIES_FOR: f32 = 0.24;
const FLIES_AT: f32 = 46.0;
/// How long it takes from there down to the ground.
const LANDS: f32 = 0.16;
/// How long it takes to bump into the end of a row and back, and how far it goes.
const STUMBLE: f32 = 0.22;
const BUMPS: f32 = 22.0;
/// Its tail goes there and back in this time.
const SWAY: f32 = std::f32::consts::TAU / 2.6;
/// It blinks this often, for this long, and waves this often, for three times to and fro.
const BLINKS: (f32, f32) = (3.7, 0.12);
const WAVES: (f32, f32) = (11.0, 1.44);
const BREATH: f32 = 3.2;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Moves {
    /// It stands, or sleeps.
    #[default]
    Rests,
    Runs {
        left: f32,
    },
    /// From a spot to where it belongs, `high` at the top; `t` seconds so far.
    Jumps {
        act: Act,
        from: (f32, f32),
        high: f32,
        t: f32,
    },
    /// To the left (-1) or right (1), where the row doesn't go on, or on the spot (0).
    Stumbles {
        by: i32,
        t: f32,
    },
    /// On the spot, over the Systems that rush by.
    Flies {
        left: f32,
    },
    /// Down from there, from `height`; `t` seconds so far.
    Lands {
        height: f32,
        t: f32,
    },
}

/// The shark, in the canvas's own lengths.
#[derive(Debug, Default)]
pub struct PixelShark {
    was: Option<Subject>,
    moves: Moves,
    at: (f32, f32),
    /// The ground under it.
    ground: f32,
    on_tile: bool,
    flipped: bool,
    asleep: bool,
    /// Seconds since it began to rest, and since the last other System was chosen.
    rests: f32,
    since: f32,
    clock: f32,
}

impl PixelShark {
    /// Moves on by `dt` seconds, to where it belongs beside `subject`; at once when `still`.
    pub fn step(&mut self, subject: &Subject, asleep: bool, still: bool, dt: f32) {
        let (x, y) = flat::stand(subject);
        let to = (x, y + middle_dy());
        let was = self.was.replace(subject.clone());
        self.clock += dt;
        self.since += dt;
        self.rests += dt;
        self.on_tile = matches!(subject, Subject::Systems(_));
        if self.asleep != asleep {
            (self.asleep, self.rests) = (asleep, 0.0);
        }
        let Some(was) = was.filter(|_| !still) else {
            // It is there at first, too.
            (self.moves, self.at, self.ground) = (Moves::Rests, to, to.1);
            self.flipped = faces_right(subject);
            if still {
                (self.clock, self.rests) = (0.0, 0.0);
            }
            return;
        };
        if was != *subject {
            self.go_on(&was, subject, to);
        }
        self.advance(dt, subject, to);
    }

    /// It doesn't go on to the left (-1) or right (1), or up or down (0).
    pub fn stumble(&mut self, by: i32) {
        // Not before it is there, nor in the air.
        if self.was.is_none() || !matches!(self.moves, Moves::Rests | Moves::Runs { .. }) {
            return;
        }
        if by != 0 {
            self.flipped = by < 0;
        }
        self.moves = Moves::Stumbles { by, t: 0.0 };
    }

    /// Starts what it does for the way from `was` to `now`, where it belongs at `to`.
    fn go_on(&mut self, was: &Subject, now: &Subject, to: (f32, f32)) {
        let jump = |act, high| Moves::Jumps {
            act,
            from: self.at,
            high,
            t: 0.0,
        };
        match (was, now) {
            (Subject::Systems(a), Subject::Systems(b)) => {
                let n = SYSTEMS.len();
                self.flipped = (b + n - a) % n > n / 2;
                let is_fast =
                    self.since < FAST || matches!(self.moves, Moves::Flies { .. } | Moves::Lands { .. });
                self.moves = if is_fast {
                    Moves::Flies { left: FLIES_FOR }
                } else {
                    jump(Act::Leap, 80.0)
                };
                self.since = 0.0;
            }
            (
                Subject::Row {
                    shelf: a,
                    system: s,
                    chosen: i,
                    ..
                },
                Subject::Row {
                    shelf: b,
                    system: t,
                    chosen: k,
                    ..
                },
            ) => {
                let same = a == b && (a.is_some() || s == t);
                if !same {
                    self.flipped = false;
                    self.moves = jump(Act::Hop, 80.0);
                } else if i != k && !matches!(self.moves, Moves::Jumps { .. }) {
                    self.flipped = k < i;
                    self.moves = Moves::Runs { left: RUNS_FOR };
                }
            }
            _ if near(self.at, to) => {}
            _ => {
                self.flipped = to.0 < self.at.0;
                self.moves = jump(Act::Leap, 150.0);
            }
        }
    }

    fn advance(&mut self, dt: f32, subject: &Subject, to: (f32, f32)) {
        self.ground = to.1;
        match &mut self.moves {
            Moves::Rests => self.at = to,
            Moves::Runs { left } => {
                self.at = to;
                *left -= dt;
                if *left <= 0.0 {
                    self.rest(subject);
                }
            }
            Moves::Stumbles { by, t } => {
                *t += dt;
                let k = (*t / STUMBLE).min(1.0);
                let far = BUMPS * (k * std::f32::consts::PI).sin();
                self.at = (to.0 + *by as f32 * far, to.1);
                if *t >= STUMBLE {
                    self.at = to;
                    self.rest(subject);
                }
            }
            Moves::Jumps { from, high, t, .. } => {
                *t += dt;
                let k = airborne(*t);
                let up = 1.0 - (2.0 * k - 1.0).powi(2);
                self.at = (lerp(from.0, to.0, k), lerp(from.1, to.1, k) - *high * up);
                if *t >= JUMP {
                    self.at = to;
                    self.rest(subject);
                }
            }
            Moves::Flies { left } => {
                *left -= dt;
                let bob = (self.clock * 9.0).sin() * 6.0;
                self.at = (to.0, follow(self.at.1, to.1 - FLIES_AT + bob, 14.0, dt));
                if *left <= 0.0 {
                    self.moves = Moves::Lands {
                        height: to.1 - self.at.1,
                        t: 0.0,
                    };
                }
            }
            Moves::Lands { height, t } => {
                *t += dt;
                let k = (*t / LANDS).min(1.0);
                self.at = (to.0, to.1 - *height * (1.0 - k * k));
                if *t >= LANDS + CROUCH {
                    self.rest(subject);
                }
            }
        }
    }

    fn rest(&mut self, subject: &Subject) {
        self.moves = Moves::Rests;
        self.rests = 0.0;
        self.flipped = faces_right(subject);
    }

    /// Its picture now.
    pub fn sprite(&self) -> Sprite {
        // `part` of a row that goes round and round.
        let of = |act: Act, part: f32| (act, (part.rem_euclid(1.0) * act.frames() as f32) as usize);
        let (act, frame) = match self.moves {
            Moves::Rests if self.asleep => of(Act::Sleep, self.rests / BREATH),
            Moves::Rests => {
                let every = |(often, long): (f32, f32)| {
                    let left = self.rests % often - (often - long);
                    (left >= 0.0).then_some(left / long)
                };
                if let Some(k) = every(WAVES) {
                    of(Act::Wave, k * 3.0)
                } else if every(BLINKS).is_some() {
                    (Act::Blink, 0)
                } else {
                    of(Act::Stand, self.rests / SWAY)
                }
            }
            Moves::Stumbles { .. } => (Act::Crouch, 0),
            Moves::Runs { .. } => of(Act::Run, self.clock * RUN_FPS / Act::Run.frames() as f32),
            Moves::Jumps { t, .. } if !(CROUCH..JUMP - CROUCH).contains(&t) => (Act::Crouch, 0),
            // A jump's pictures come once.
            Moves::Jumps { act, t, .. } => of(act, airborne(t).min(0.999)),
            Moves::Flies { .. } => of(Act::Fly, self.clock * 2.4),
            // The second half of a leap.
            Moves::Lands { t, .. } if t < LANDS => of(Act::Leap, 0.6 + 0.39 * t / LANDS),
            Moves::Lands { .. } => (Act::Crouch, 0),
        };
        Sprite {
            act,
            frame: frame.min(act.frames() - 1),
            at: self.at,
            flipped: self.flipped,
        }
    }

    /// Draws it and its shadow, unless a panel lies over it.
    pub fn draw(&self, gfx: &mut Gfx<'_>, look: Palette, covered: bool) {
        const PANEL: f32 = 1140.0;
        if covered && self.at.0 > PANEL {
            return;
        }
        if !self.on_tile {
            draw_shadow(gfx, look, (self.at.0, self.ground), self.ground - self.at.1);
        }
        gfx.draw_sprite(self.sprite());
        if self.asleep && self.moves == Moves::Rests {
            self.draw_zeds(gfx, look);
        }
    }

    /// Two Zs that rise from its head, one after the other.
    fn draw_zeds(&self, gfx: &mut Gfx<'_>, look: Palette) {
        const Z: [&str; 5] = ["#####", "...#.", "..#..", ".#...", "#####"];
        for late in [0.0, 0.5] {
            let k = (self.rests / BREATH + late).rem_euclid(1.0);
            let g = if k < 0.4 { PIXEL } else { PIXEL * 1.5 };
            let steps = |v: f32| (v / PIXEL).round() * PIXEL;
            // Beside its nose, clear of the fin.
            let (x, y) = (108.0 + steps(k * 40.0), self.at.1 - 236.0 - steps(k * 84.0));
            let x = if self.flipped {
                self.at.0 + x
            } else {
                self.at.0 - x - 5.0 * g
            };
            let layer = Layer {
                opacity: ((1.0 - k) * 4.0).min(1.0),
                ..Layer::NONE
            };
            gfx.with_layer(layer, |gfx| {
                for (j, row) in Z.iter().enumerate() {
                    for (i, _) in row.match_indices('#') {
                        let r = Rect::new(x + i as f32 * g, y + j as f32 * g, g, g);
                        gfx.fill_rect(r, look.ink);
                    }
                }
            });
        }
    }
}

/// How far through the air a jump is after `t` seconds, from 0 to 1.
fn airborne(t: f32) -> f32 {
    ((t - CROUCH) / (JUMP - 2.0 * CROUCH)).clamp(0.0, 1.0)
}

/// Whether it looks to the right while it stands: beside a list, at what is chosen there.
fn faces_right(subject: &Subject) -> bool {
    matches!(subject, Subject::Cover { .. })
}

fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 1.0 && (a.1 - b.1).abs() < 1.0
}

/// Its shadow on the ground at `at`, smaller while it is `up` in the air.
pub fn draw_shadow(gfx: &mut Gfx<'_>, look: Palette, at: (f32, f32), up: f32) {
    let colour = bay::ground(look).mix(look.ink, 0.16);
    let size = (1.0 - up / 400.0).clamp(0.4, 1.0);
    for (row, half) in [15.0, 19.0, 21.0, 19.0, 15.0].into_iter().enumerate() {
        let half = (half * size).round() * PIXEL;
        let y = at.1 + (row as f32 - 3.0) * PIXEL;
        gfx.fill_rect(Rect::new(at.0 - half, y, 2.0 * half, PIXEL), colour);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn row(shelf: usize, chosen: usize) -> Subject {
        Subject::Row {
            shelf: Some(shelf),
            system: 0,
            covers: vec![1, 2, 3, 4],
            chosen,
        }
    }

    /// The shark at rest beside `subject`.
    fn at(subject: &Subject) -> PixelShark {
        let mut shark = PixelShark::default();
        shark.step(subject, false, false, DT);
        shark
    }

    /// What it does in the next `seconds` beside `subject`, picture by picture.
    fn run(shark: &mut PixelShark, subject: &Subject, seconds: f32) -> Vec<Sprite> {
        let pictures = (seconds / DT).round() as usize;
        let one = |_| {
            shark.step(subject, false, false, DT);
            shark.sprite()
        };
        (0..pictures).map(one).collect()
    }

    fn acts(sprites: &[Sprite]) -> Vec<Act> {
        let mut acts: Vec<Act> = sprites.iter().map(|s| s.act).collect();
        acts.dedup();
        acts
    }

    #[test]
    fn it_runs_along_a_row_the_way_the_player_goes_and_stands_again() {
        let mut shark = at(&row(0, 1));
        let stands = shark.sprite();
        assert_eq!((stands.act, stands.at), (Act::Stand, flat::stand(&row(0, 1))));
        for (chosen, flipped) in [(2, false), (1, true)] {
            let did = run(&mut shark, &row(0, chosen), 1.0);
            assert_eq!(acts(&did), [Act::Run, Act::Stand]);
            assert_eq!(did[0].flipped, flipped, "to {chosen}");
            assert!(did.iter().all(|s| s.at == stands.at));
        }
    }

    #[test]
    fn it_bumps_into_the_end_of_a_row_and_stands_again() {
        let subject = row(0, 3);
        for (by, flipped) in [(1, false), (-1, true)] {
            let mut shark = at(&subject);
            let ground = shark.sprite().at;
            shark.stumble(by);
            let did = run(&mut shark, &subject, 1.0);
            assert_eq!(acts(&did), [Act::Crouch, Act::Stand]);
            assert_eq!(did[0].flipped, flipped);
            let far = did.iter().map(|s| (s.at.0 - ground.0) * by as f32);
            assert!(far.fold(0.0, f32::max) > 15.0);
            assert_eq!(did.last().unwrap().at, ground);
        }
        // Up and down it does so on the spot, and never with Reduced motion.
        let mut shark = at(&subject);
        let ground = shark.sprite().at;
        shark.stumble(0);
        let did = run(&mut shark, &subject, 1.0);
        assert_eq!(acts(&did), [Act::Crouch, Act::Stand]);
        assert!(did.iter().all(|s| s.at == ground));
        shark.stumble(1);
        shark.step(&subject, false, true, DT);
        assert_eq!((shark.sprite().act, shark.sprite().at), (Act::Stand, ground));
    }

    #[test]
    fn it_hops_to_another_shelf_and_leaps_to_another_page() {
        let mut shark = at(&row(0, 1));
        let ground = shark.sprite().at;
        let did = run(&mut shark, &row(1, 0), 1.0);
        assert_eq!(acts(&did), [Act::Crouch, Act::Hop, Act::Crouch, Act::Stand]);
        assert!(did.iter().any(|s| s.at.1 < ground.1 - 60.0));
        assert_eq!(did.last().unwrap().at, ground);

        let systems = Subject::Systems(3);
        let did = run(&mut shark, &systems, 1.0);
        assert_eq!(acts(&did), [Act::Crouch, Act::Leap, Act::Crouch, Act::Stand]);
        assert!(did[0].flipped, "to the left");
        assert_eq!(did.last().unwrap().at, flat::stand(&systems));
        let steps = did.windows(2).map(|w| (w[1].at.0 - w[0].at.0).abs());
        assert!(steps.fold(0.0, f32::max) < 80.0, "without a gap");
    }

    #[test]
    fn it_leaps_from_one_system_to_the_next_the_short_way() {
        let last = SYSTEMS.len() - 1;
        for (from, to, flipped) in [(0, 1, false), (1, 0, true), (0, last, true), (last, 0, false)] {
            let mut shark = at(&Subject::Systems(from));
            run(&mut shark, &Subject::Systems(from), 1.0);
            let did = run(&mut shark, &Subject::Systems(to), 0.2);
            assert_eq!(acts(&did), [Act::Crouch, Act::Leap]);
            assert_eq!(did[0].flipped, flipped, "{from} to {to}");
        }
    }

    #[test]
    fn it_flies_over_systems_that_rush_by_and_lands_on_the_last() {
        let mut shark = at(&Subject::Systems(0));
        run(&mut shark, &Subject::Systems(0), 1.0);
        let mut did = Vec::new();
        for system in 1..9 {
            did.extend(run(&mut shark, &Subject::Systems(system), 0.1));
        }
        assert_eq!(acts(&did), [Act::Crouch, Act::Leap, Act::Fly]);
        let last = Subject::Systems(8);
        let did = run(&mut shark, &last, 1.2);
        assert_eq!(acts(&did), [Act::Fly, Act::Leap, Act::Crouch, Act::Stand]);
        assert_eq!(did.last().unwrap().at, flat::stand(&last));
        let jumps = did.windows(2).map(|w| (w[1].at.1 - w[0].at.1).abs());
        assert!(jumps.fold(0.0, f32::max) < 12.0, "down without a jolt");
    }

    #[test]
    fn it_sleeps_while_a_game_is_paused_and_blinks_and_waves_while_it_waits() {
        let game = Subject::Cover {
            cover: 1,
            at_desk: false,
        };
        let mut shark = at(&game);
        let did = run(&mut shark, &game, 12.0);
        for act in [Act::Stand, Act::Blink, Act::Wave] {
            assert!(did.iter().any(|s| s.act == act), "{act:?}");
        }
        shark.step(&game, true, false, DT);
        assert_eq!(shark.sprite().act, Act::Sleep);
    }

    #[test]
    fn with_reduced_motion_it_is_there_at_once_and_stands_still() {
        let mut shark = PixelShark::default();
        for subject in [row(0, 1), row(0, 2), Subject::Systems(4), row(1, 0)] {
            for _ in 0..300 {
                shark.step(&subject, false, true, DT);
                let sprite = shark.sprite();
                assert_eq!((sprite.act, sprite.frame), (Act::Stand, 0));
                assert_eq!(sprite.at, flat::stand(&subject));
            }
        }
        shark.step(&row(1, 0), true, true, DT);
        assert_eq!((shark.sprite().act, shark.sprite().frame), (Act::Sleep, 0));
    }

    /// On every page it stands clear of the covers, whatever the window's shape.
    #[test]
    fn it_stands_beside_what_is_shown() {
        use crate::scene::Scene;
        use crate::screens::behind;
        for h in [1080.0, 1200.0] {
            crate::ui::with_h(h, || {
                for subject in [
                    row(0, 1),
                    Subject::Cover {
                        cover: 1,
                        at_desk: false,
                    },
                    Subject::Cover {
                        cover: 1,
                        at_desk: true,
                    },
                ] {
                    let mut frame = Scene::new(vec![vec![1]], false, true).step(0.0);
                    flat::Flat::default().lay(&mut frame, &subject, true, 0.0);
                    let (x, y) = at(&subject).sprite().at;
                    // Its body; the tail and a hand may be over an edge.
                    let me = Rect::new(x - 100.0, y - 290.0, 200.0, 290.0);
                    for card in &frame.cards {
                        let r = behind::place(&frame, card);
                        let clear = r.x >= me.x + me.w
                            || me.x >= r.x + r.w
                            || r.y >= me.y + me.h
                            || me.y >= r.y + r.h;
                        assert!(clear, "{subject:?} at {h}: {r:?} {me:?}");
                    }
                    assert!(y <= h && x + 170.0 < 1920.0);
                }
            });
        }
    }
}
