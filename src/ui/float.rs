use std::time::Instant;

use rune::{
    Display, DisplayTarget, Drag, NativeDisplayId, OverlayHandle, OverlayPlacement, Phase, displays,
};

use crate::screen::pointer::{Area, Spot};
use crate::screen::show;
use crate::screen::spot::{self, Share};

const WINDOWS: bool = cfg!(target_os = "windows");
pub const PAD: f32 = 28.0;
const SIDE: f32 = 12.0;
const FOOT: f32 = 16.0;
const SLIP: f32 = 3.0;
const HOLDS: f32 = 44.0;
const SWIFT: f32 = 17.0;
const LONGEST: f32 = 0.05;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Room {
    pub id: i64,
    pub whole: Area,
    pub free: Area,
    pub inset: f32,
    scale: f32,
}

fn number(display: &Display) -> i64 {
    match display.native_id() {
        Some(NativeDisplayId::MacOS(id)) => i64::from(id),
        Some(NativeDisplayId::Windows(id)) => id as i64,
        _ => 0,
    }
}

fn points((x, y): (i32, i32), (wide, high): (u32, u32), scale: f32) -> Area {
    [x as f32 / scale, y as f32 / scale, wide as f32 / scale, high as f32 / scale]
}

impl Room {
    fn of(display: &Display) -> Self {
        let scale = display.scale.max(0.1) as f32;
        let whole = points(display.position, display.size, scale);
        let (at, size) = display.work_area();
        let work = points(at, size, scale);
        let menu = (work[1] - whole[1]).max(0.0);
        let inset = if WINDOWS { 0.0 } else { menu.max(crate::platform::notch(whole[2], whole[3])) };
        let top = menu.max(inset) + if inset > 0.0 { 8.0 } else { SIDE };
        let left = work[0] - whole[0] + SIDE;
        let bottom = work[1] - whole[1] + work[3] - if WINDOWS { FOOT } else { SIDE };
        Self { id: number(display), whole, free: [left, top, work[2] - 2.0 * SIDE, bottom - top], inset, scale }
    }

    pub fn find(id: i64) -> Option<Self> {
        let all = displays();
        let mouse = crate::platform::pointed();
        let under = |display: &&Display| {
            let [left, top, wide, high] = display.native_bounds();
            mouse.is_some_and(|[x, y]| (left..left + wide).contains(&x) && (top..top + high).contains(&y))
        };
        let named = all.iter().find(|display| id != 0 && number(display) == id);
        let known = named.or_else(|| all.iter().find(under)).or_else(|| all.iter().find(|one| one.primary));
        known.or(all.first()).map(Self::of)
    }

    pub fn target(&self) -> DisplayTarget {
        match self.id {
            0 => DisplayTarget::Primary,
            id if WINDOWS => DisplayTarget::Native(NativeDisplayId::Windows(id as isize)),
            id => DisplayTarget::Native(NativeDisplayId::MacOS(id as u32)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Grip {
    from: (i32, i32),
    at: Spot,
    moved: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Spring {
    at: Spot,
    to: Spot,
    speed: Spot,
}

impl Spring {
    fn still(at: Spot) -> Self {
        Self { at, to: at, speed: [0.0; 2] }
    }

    fn moves(&self) -> bool {
        (0..2).any(|side| (self.at[side] - self.to[side]).abs() > 0.4 || self.speed[side].abs() > 6.0)
    }

    fn pass(&mut self, time: f32) {
        for side in 0..2 {
            let away = self.at[side] - self.to[side];
            let pull = self.speed[side] + SWIFT * away;
            let fades = (-SWIFT * time).exp();
            self.at[side] = self.to[side] + (away + pull * time) * fades;
            self.speed[side] = (pull - SWIFT * (away + pull * time)) * fades;
        }
        if !self.moves() {
            *self = Self::still(self.to);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Float {
    pub room: Room,
    window: Spot,
    size: Spot,
    place: Option<Share>,
    aside: Option<Spot>,
    spring: Spring,
    seen: Option<Instant>,
    grip: Option<Grip>,
    put: Option<Area>,
}

impl Float {
    pub fn new(window: Spot, size: Spot) -> Self {
        Self { window, size, ..Self::default() }
    }

    pub fn enter(&mut self, room: Room) {
        *self = Self { room, place: show::place(), ..Self::new(self.window, self.size) };
        self.spring = Spring::still(self.edge(self.home()));
    }

    fn docks(&self) -> bool {
        !WINDOWS && self.place.is_none()
    }

    pub fn docked(&self) -> bool {
        self.docks() && self.aside.is_none() && self.grip.is_none() && !self.spring.moves()
    }

    pub fn low(&self) -> bool {
        self.place.map_or(WINDOWS, spot::low)
    }

    pub fn lead(&self) -> f32 {
        self.room.inset.max(PAD)
    }

    pub fn sized(&mut self, wide: f32, high: f32) -> bool {
        let changed = (self.size[0] - wide).abs().max((self.size[1] - high).abs()) > 0.5;
        if changed && high > 0.0 {
            self.size = [wide, high];
        }
        changed
    }

    fn start(&self) -> Spot {
        let [left, top, wide, high] = self.room.free;
        let across = left + (wide - self.size[0]) / 2.0;
        [across, if WINDOWS { top + high - self.size[1] } else { self.room.inset }]
    }

    fn home(&self) -> Spot {
        self.place.map_or_else(|| self.start(), |place| spot::placed(self.room.free, self.size, place))
    }

    fn edge(&self, [x, y]: Spot) -> Spot {
        [x + self.size[0] / 2.0, if self.low() { y + self.size[1] } else { y }]
    }

    fn corner(&self, [x, y]: Spot) -> Spot {
        [x - self.size[0] / 2.0, if self.low() { y - self.size[1] } else { y }]
    }

    pub fn area(&self) -> Area {
        let [x, y] = self.corner(self.spring.at);
        [x, y, self.size[0], self.size[1]]
    }

    pub fn hides(&self, avoid: &[Area]) -> bool {
        let [x, y] = self.aside.unwrap_or_else(|| self.home());
        self.grip.is_none() && spot::covers([x, y, self.size[0], self.size[1]], avoid) > 1.0
    }

    fn step(&mut self, time: f32, avoid: &[Area], jump: bool) {
        if self.grip.is_some_and(|grip| grip.moved) {
            return;
        }
        let [x, y] = self.home();
        let above = if self.docks() { self.room.inset } else { 0.0 };
        let home = [x, y - above, self.size[0], self.size[1] + above];
        self.aside = spot::clear(self.room.free, self.size, home, self.aside, avoid);
        self.spring.to = self.edge(self.aside.unwrap_or([x, y]));
        if jump {
            self.spring = Spring::still(self.spring.to);
        } else {
            self.spring.pass(time);
        }
    }

    fn window(&self) -> Area {
        let [across, edge] = self.spring.at;
        let [wide, high] = self.window;
        let y = if self.low() { edge + PAD - high } else { edge - self.lead() };
        [(across - wide / 2.0).round(), y.round(), wide, high]
    }

    pub fn follow<S: 'static>(&mut self, overlay: &OverlayHandle<S>, avoid: &[Area]) -> bool {
        let now = Instant::now();
        let time = self.seen.replace(now).map_or(0.0, |seen| (now - seen).as_secs_f32().min(LONGEST));
        self.step(time, avoid, show::still());
        let next = self.window();
        if self.put != Some(next) {
            if self.put.is_none() {
                overlay.set_display(self.room.target());
            }
            self.put = Some(next);
            let [x, y, width, height] = next;
            overlay.set_placement(Some(OverlayPlacement::Rect { x, y, width, height }));
        }
        let moves = self.spring.moves();
        if !moves {
            self.seen = None;
        }
        moves
    }

    pub fn pull(&mut self, drag: &Drag) -> bool {
        let Some(pointer) = drag.screen_point() else {
            return false;
        };
        if drag.phase == Phase::Down {
            self.grip = Some(Grip { from: pointer, at: self.corner(self.spring.at), moved: false });
            return false;
        }
        let Some(mut grip) = self.grip else {
            return false;
        };
        let far = |from: i32, to: i32| (to - from) as f32 / self.room.scale.max(0.1);
        let (dx, dy) = (far(grip.from.0, pointer.0), far(grip.from.1, pointer.1));
        grip.moved |= dx.abs().max(dy.abs()) > SLIP;
        let at = [grip.at[0] + dx, grip.at[1] + dy];
        if drag.phase == Phase::Move {
            self.grip = Some(grip);
            if grip.moved {
                self.spring = Spring::still(self.edge(self.held(at)));
            }
            return grip.moved;
        }
        self.grip = None;
        if grip.moved && !drag.cancelled() {
            self.keep(self.dropped(at));
        } else if drag.clicks == 2 && !drag.cancelled() {
            self.keep(None);
        }
        true
    }

    fn held(&self, [x, y]: Spot) -> Spot {
        let [left, top, wide, high] = self.room.free;
        let top = if WINDOWS { top } else { self.room.inset };
        [
            x.min(left + wide - self.size[0]).max(left),
            y.min(self.room.free[1] + high - self.size[1]).max(top),
        ]
    }

    fn dropped(&self, at: Spot) -> Option<Share> {
        let [x, y] = self.start();
        let near = (at[0] - x).abs() < HOLDS && if WINDOWS { at[1] > y - HOLDS } else { at[1] < y + HOLDS };
        (!near).then(|| spot::share(self.room.free, self.size, at))
    }

    fn keep(&mut self, place: Option<Share>) {
        let at = self.corner(self.spring.at);
        self.place = place;
        self.aside = None;
        self.spring = Spring::still(self.edge(at));
        show::keep_place(place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn float(place: Option<Share>) -> Float {
        let room = Room {
            id: 1,
            whole: [0.0, 0.0, 1440.0, 900.0],
            free: [12.0, 38.0, 1416.0, 846.0],
            inset: if WINDOWS { 0.0 } else { 30.0 },
            scale: 2.0,
        };
        let mut float = Float { room, place, ..Float::new([560.0, 220.0], [392.0, 48.0]) };
        float.spring = Spring::still(float.edge(float.home()));
        float
    }

    fn settle(float: &mut Float, avoid: &[Area]) -> usize {
        for step in 1..200 {
            float.step(1.0 / 60.0, avoid, false);
            if !float.spring.moves() {
                return step;
            }
        }
        panic!("it never comes to rest: {:?}", float.spring);
    }

    #[test]
    fn it_glides_out_of_the_way_and_comes_home() {
        let mut float = float(Some([0.5, 0.3]));
        let home = float.area();
        let target = [[home[0] + 100.0, home[1] + 10.0, 80.0, 30.0]];
        let mut last = home;
        for _ in 0..60 {
            float.step(1.0 / 60.0, &target, false);
            let now = float.area();
            assert!((now[1] - last[1]).abs() < 24.0, "{last:?} {now:?}");
            last = now;
        }
        assert!(spot::covers(float.area(), &target) == 0.0 && !float.hides(&target));
        let long = settle(&mut float, &[]);
        assert!(long < 40, "{long}");
        assert_eq!(float.area(), home);
    }

    #[test]
    fn at_its_first_place_it_is_part_of_the_edge() {
        let mut float = float(None);
        assert_eq!(float.docked(), !WINDOWS);
        assert_eq!(float.low(), WINDOWS);
        let [x, y, wide, high] = float.area();
        settle(&mut float, &[[x + 50.0, y + 10.0, 60.0, 24.0]]);
        assert!(!float.docked());
        settle(&mut float, &[]);
        assert_eq!((float.docked(), float.area()), (!WINDOWS, [x, y, wide, high]));
    }

    #[test]
    fn it_grows_away_from_its_edge() {
        let mut low = float(Some([0.5, 1.0]));
        let bottom = low.area()[1] + 48.0;
        assert!(low.sized(392.0, 90.0) && !low.sized(392.0, 90.2));
        assert_eq!(settle(&mut low, &[]), 1);
        assert!((low.area()[1] + 90.0 - bottom).abs() < 0.5);
        let mut high = float(Some([0.5, 0.2]));
        let top = high.area()[1];
        high.sized(392.0, 90.0);
        assert_eq!(settle(&mut high, &[]), 1);
        assert!((high.area()[1] - top).abs() < 0.5);
    }

    #[test]
    fn let_go_near_its_first_place_it_returns_there() {
        let float = float(None);
        let [x, y] = float.start();
        assert_eq!(float.dropped([x + 20.0, if WINDOWS { y - 20.0 } else { y + 20.0 }]), None);
        assert!(float.dropped([x + 300.0, 400.0]).is_some());
    }
}
