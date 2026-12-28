pub type Spot = [f32; 2];
pub type Area = [f32; 4];

const BORN: f64 = 0.2;
const OPENS: f64 = 0.26;
const EARLY: f64 = 0.1;
const SHUTS: f64 = 0.16;
const DIPS: f64 = 0.1;
const RINGS: f64 = 0.4;
const RETURNS: f64 = 0.58;
const LANDS: f64 = 0.18;
const FADES: f64 = 0.12;
const SHRINKS: f64 = 0.2;
const LOOKS: f64 = 0.27;
const KEEPS: f64 = 0.22;
const AROUND: f32 = 6.0;
const TIGHT: f32 = 3.0;
const WIDEST: f32 = 26.0;
const DASHES: usize = 11;
const BEHIND: f64 = 0.014;
const NEAR: f32 = 2.4;
const SIZE: f32 = 1.5;
const FRESH: f32 = 0.92;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    Full,
    Hollow,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Home,
    At(Spot),
}

#[derive(Clone, Copy, Debug)]
struct Leg {
    at: f64,
    until: f64,
    from: End,
    to: End,
    bend: f32,
}

#[derive(Clone, Copy, Debug)]
struct Hold {
    area: Area,
    around: f32,
    at: f64,
    until: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
struct Turned {
    on: bool,
    at: f64,
}

#[derive(Clone, Debug)]
pub struct Pointer {
    pub pace: f64,
    pub still: bool,
    pub look: Look,
    leg: Option<Leg>,
    out: f64,
    back: Option<f64>,
    held: Option<Hold>,
    shut: Option<Hold>,
    taps: Vec<f64>,
    small: Turned,
    ready: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    pub at: Spot,
    pub scale: f32,
    pub alpha: f32,
    pub look: Look,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dash {
    pub from: Spot,
    pub to: Spot,
    pub wide: f32,
    pub alpha: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub at: Spot,
    pub radius: f32,
    pub alpha: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub trail: Vec<Dash>,
    pub frames: Vec<(Area, f32)>,
    pub ring: Option<Ring>,
    pub tip: Option<Tip>,
    pub moving: bool,
}

fn curve([a, b, c, d]: [f64; 4], x: f64) -> f64 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let along = |one: f64, two: f64, s: f64| {
        3.0 * one * s * (1.0 - s).powi(2) + 3.0 * two * s * s * (1.0 - s) + s.powi(3)
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if along(a, c, middle) < x { low = middle } else { high = middle }
    }
    along(b, d, (low + high) / 2.0)
}

fn part(now: f64, from: f64, to: f64) -> f64 {
    if to <= from { f64::from(now >= to) } else { ((now - from) / (to - from)).clamp(0.0, 1.0) }
}

fn eased(now: f64, from: f64, to: f64) -> f32 {
    curve([0.65, 0.0, 0.35, 1.0], part(now, from, to)) as f32
}

fn landed(now: f64, from: f64, to: f64) -> f32 {
    curve([0.16, 1.0, 0.3, 1.0], part(now, from, to)) as f32
}

fn plain(now: f64, from: f64, to: f64) -> f32 {
    part(now, from, to) as f32
}

fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

fn far([x, y]: Spot, [to_x, to_y]: Spot) -> f32 {
    (to_x - x).hypot(to_y - y)
}

pub fn tip([x, y, wide, high]: Area) -> Spot {
    if high <= 64.0 && wide <= 190.0 {
        [x + wide * 0.44, y + high - (high * 0.24).min(9.0)]
    } else {
        [x + (wide * 0.62).min(230.0), y + (high * 0.6).min(high - 18.0)]
    }
}

impl Default for Pointer {
    fn default() -> Self {
        Self {
            pace: 1.0,
            still: false,
            look: Look::Full,
            leg: None,
            out: 0.0,
            back: Some(f64::MIN),
            held: None,
            shut: None,
            taps: Vec::new(),
            small: Turned { on: false, at: f64::MIN },
            ready: 0.0,
        }
    }
}

impl Pointer {
    pub fn fresh(&self) -> Self {
        Self { pace: self.pace, still: self.still, ..Self::default() }
    }

    pub fn away(&self, now: f64) -> bool {
        self.back.is_none_or(|back| now < back)
    }

    pub fn returns(&self, now: f64) -> Option<f64> {
        self.back.map(|back| back - now).filter(|left| *left > 0.0)
    }

    pub fn rests(&self) -> Option<Spot> {
        match self.leg?.to {
            End::At(spot) if self.back.is_none() => Some(spot),
            _ => None,
        }
    }

    pub fn body(&self) -> Option<Area> {
        let side = 24.0 * SIZE;
        self.rests().map(|[x, y]| [x - 4.0, y - 4.0, side + 4.0, side + 4.0])
    }

    pub fn holding(&self) -> Option<Area> {
        self.held.map(|held| held.area)
    }

    fn end(end: End, home: Spot) -> Spot {
        match end {
            End::Home => home,
            End::At(spot) => spot,
        }
    }

    fn at(&self, now: f64, home: Spot) -> Spot {
        let Some(leg) = self.leg else {
            return home;
        };
        let (a, b) = (Self::end(leg.from, home), Self::end(leg.to, home));
        if self.still {
            return if leg.to == End::Home { a } else { b };
        }
        let k = eased(now, leg.at, leg.until);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let c = [(a[0] + b[0]) / 2.0 + dy * leg.bend, (a[1] + b[1]) / 2.0 - dx * leg.bend];
        let along = |n: usize| (1.0 - k).powi(2) * a[n] + 2.0 * k * (1.0 - k) * c[n] + k * k * b[n];
        [along(0), along(1)]
    }

    fn start(&mut self, now: f64, home: Spot) -> (End, Spot) {
        let from = if self.away(now) {
            let spot = self.at(now, home);
            (End::At(spot), spot)
        } else {
            self.out = now;
            self.taps.clear();
            (End::Home, home)
        };
        self.back = None;
        from
    }

    fn travel(&self, long: f64) -> f64 {
        if self.still { FADES } else { long * self.pace }
    }

    fn release(&mut self, at: f64) {
        if let Some(held) = self.held.take() {
            self.shut = Some(Hold { until: Some(at), ..held });
        }
    }

    fn hold(&mut self, area: Area, around: f32, at: f64) {
        self.held = Some(Hold { area, around, at, until: None });
    }

    pub fn aim(&mut self, now: f64, home: Spot, area: Area) -> f64 {
        if self.away(now) && self.holding() == Some(area) {
            return (self.ready - now).max(0.0);
        }
        self.release(now);
        let (from, spot) = self.start(now, home);
        let to = tip(area);
        let long = match far(spot, to) {
            near if near < 1.0 => 0.0,
            away => self.travel((0.34 + f64::from(away) / 1500.0).clamp(0.3, 0.74)),
        };
        let bend = if (to[0] > spot[0]) == (to[1] > spot[1]) { 0.13 } else { -0.13 };
        self.leg = Some(Leg { at: now, until: now + long, from, to: End::At(to), bend });
        self.hold(area, AROUND, now + (long - EARLY).max(0.0));
        self.ready = now + long + self.travel(LOOKS);
        self.ready - now
    }

    pub fn press(&mut self, now: f64) {
        self.tap(now);
        self.release(now + KEEPS);
    }

    fn tap(&mut self, at: f64) {
        self.taps.retain(|tap| at - tap < RINGS);
        self.taps.push(at);
    }

    pub fn carry(&mut self, now: f64, home: Spot, area: Area) -> f64 {
        let [x, y, wide, high] = area;
        self.release(now);
        let (from, spot) = self.start(now, home);
        let to = [x + wide * 0.36, y + high * 0.42];
        let long = self.travel((0.5 + f64::from(far(spot, to)) / 900.0).clamp(0.6, 1.0));
        self.leg = Some(Leg { at: now, until: now + long, from, to: End::At(to), bend: -0.15 });
        self.hold(area, TIGHT, now + (long - 0.3).max(0.0));
        self.ready = now + long + EARLY;
        self.ready - now
    }

    pub fn drop(&mut self, now: f64) {
        self.tap(now.max(self.ready));
        self.release(now.max(self.ready) + SHUTS);
    }

    pub fn typing(&mut self, now: f64, on: bool) {
        if self.small.on != on {
            self.small = Turned { on, at: now };
        }
    }

    pub fn rest(&mut self, now: f64) {
        self.release(now);
    }

    pub fn home(&mut self, now: f64, home: Spot) -> f64 {
        self.release(now);
        self.typing(now, false);
        if let Some(back) = self.back {
            return (back - now).max(0.0);
        }
        let long = self.travel(RETURNS);
        let from = End::At(self.at(now, home));
        self.leg = Some(Leg { at: now, until: now + long, from, to: End::Home, bend: 0.13 });
        self.back = Some(now + long);
        long
    }

    pub fn picture(&self, now: f64, home: Spot) -> Picture {
        let out = self.away(now);
        let at = self.at(now, home);
        let mut picture = Picture { moving: self.moving(now), ..Picture::default() };
        if out && !self.still {
            let past = |step: usize| self.at((now - step as f64 * BEHIND).max(self.out), home);
            for step in 1..=DASHES {
                let (from, to) = (past(step), past(step - 1));
                if far(from, to) > NEAR {
                    picture.trail.push(Dash {
                        from: from.map(|side| side + 9.0),
                        to: to.map(|side| side + 9.0),
                        wide: 3.4 - step as f32 * 0.22,
                        alpha: 0.62 * (1.0 - step as f32 / 12.0),
                    });
                }
            }
        }
        for hold in self.shut.iter().chain(&self.held) {
            if let Some(frame) = self.frame(hold, now, out.then_some(at)) {
                picture.frames.push(frame);
            }
        }
        let mut dip = 0.0;
        for tap in &self.taps {
            if now >= tap - DIPS && now < tap + RINGS {
                dip = if now < *tap { plain(now, tap - DIPS, *tap) } else { 1.0 - plain(now, *tap, tap + SHUTS) };
                if now >= *tap {
                    let grown = if self.still { 0.7 } else { landed(now, *tap, tap + RINGS) };
                    picture.ring = Some(Ring {
                        at: at.map(|side| side + 2.0),
                        radius: WIDEST * grown,
                        alpha: 1.0 - plain(now, *tap, tap + RINGS),
                    });
                }
            }
        }
        if out {
            let born = landed(now, self.out, self.out + BORN);
            let landing = self.back.map_or(0.0, |back| plain(now, back - LANDS, back));
            let shown = match self.leg {
                Some(leg) if self.still && leg.to == End::Home => 1.0 - plain(now, leg.at, leg.until),
                Some(leg) if self.still => plain(now, leg.at, leg.until),
                _ => 1.0,
            };
            let scale = if self.still { SIZE } else { mix(FRESH, SIZE, born) * (1.0 - 0.38 * landing) };
            picture.tip = Some(Tip {
                at,
                scale: scale * (1.0 - 0.1 * dip) * (1.0 - 0.2 * self.shrunk(now)),
                alpha: shown,
                look: self.look,
            });
        }
        picture
    }

    fn shrunk(&self, now: f64) -> f32 {
        let turned = plain(now, self.small.at, self.small.at + SHRINKS);
        if self.small.on { turned } else { 1.0 - turned }
    }

    fn frame(&self, hold: &Hold, now: f64, from: Option<Spot>) -> Option<(Area, f32)> {
        let shut = hold.until.map_or(0.0, |until| plain(now, until, until + SHUTS));
        if now < hold.at || shut >= 1.0 || hold.until.is_some_and(|until| until <= hold.at) {
            return None;
        }
        let [x, y, wide, high] = hold.area;
        let around = hold.around;
        let open = landed(now, hold.at, hold.at + OPENS);
        let alpha = (open * 1.6).min(1.0) * (1.0 - shut);
        let grown = if self.still { 1.0 } else { open };
        let from = from.map_or([x + wide / 2.0 - 6.0, y + high / 2.0 - 6.0], |at| at.map(|side| side + 2.0));
        let loose = if self.still { 0.0 } else { shut * 5.0 };
        let area = [
            mix(from[0], x - around, grown) - loose,
            mix(from[1], y - around, grown) - loose,
            mix(12.0, wide + 2.0 * around, grown) + 2.0 * loose,
            mix(12.0, high + 2.0 * around, grown) + 2.0 * loose,
        ];
        Some((area, alpha))
    }

    fn moving(&self, now: f64) -> bool {
        let trail = DASHES as f64 * BEHIND;
        let turning = |at: f64, long: f64| now < at + long;
        self.leg.is_some_and(|leg| turning(leg.until, trail))
            || self.away(now) && turning(self.out, BORN)
            || self.held.is_some_and(|held| turning(held.at, OPENS))
            || self.shut.and_then(|shut| shut.until).is_some_and(|until| turning(until, SHUTS))
            || self.taps.iter().any(|tap| turning(*tap, RINGS))
            || turning(self.small.at, SHRINKS)
    }
}

impl Picture {
    pub fn flat(&self) -> Vec<f32> {
        let mut flat = vec![f32::from(self.moving), self.trail.len() as f32];
        for Dash { from, to, wide, alpha } in &self.trail {
            flat.extend([from[0], from[1], to[0], to[1], *wide, *alpha]);
        }
        flat.push(self.frames.len() as f32);
        for (area, alpha) in &self.frames {
            flat.extend(area);
            flat.push(*alpha);
        }
        let ring = self.ring.map_or([0.0; 4], |ring| [ring.at[0], ring.at[1], ring.radius, ring.alpha]);
        flat.extend(ring);
        let tip = self.tip.map_or([0.0; 5], |tip| {
            let look = match tip.look {
                Look::Full => 0.0,
                Look::Hollow => 1.0,
                Look::Done => 2.0,
            };
            [tip.at[0], tip.at[1], tip.scale, tip.alpha, look]
        });
        flat.extend(tip);
        flat
    }
}

#[cfg(test)]
mod tests {
    use super::{Area, Look, Pointer, far, tip};

    const HOME: [f32; 2] = [480.0, 46.0];
    const BUTTON: Area = [900.0, 600.0, 96.0, 32.0];
    const FIELD: Area = [200.0, 300.0, 500.0, 40.0];

    #[test]
    fn it_leaves_the_logo_and_lands_on_the_button_before_the_press() {
        let mut pointer = Pointer::default();
        assert!(!pointer.away(1.0) && pointer.picture(1.0, HOME).tip.is_none());
        let wait = pointer.aim(1.0, HOME, BUTTON);
        assert!((0.5..=1.02).contains(&wait), "{wait}");
        let first = pointer.picture(1.0, HOME).tip.unwrap();
        assert!(far(first.at, HOME) < 1.0);
        let picture = pointer.picture(1.0 + wait, HOME);
        assert!(far(picture.tip.unwrap().at, tip(BUTTON)) < 0.5);
        let (area, alpha) = picture.frames[0];
        assert!((area[0] - 894.0).abs() < 0.5 && (area[2] - 108.0).abs() < 0.5 && alpha > 0.99, "{area:?}");
        assert!(picture.ring.is_none());
        pointer.press(1.0 + wait);
        let pressed = pointer.picture(1.1 + wait, HOME);
        assert!(pressed.ring.is_some() && pressed.moving);
        let after = pointer.picture(2.0 + wait, HOME);
        assert!(after.ring.is_none() && after.frames.is_empty() && !after.moving && after.tip.is_some());
    }

    #[test]
    fn a_new_target_bends_the_path_and_never_jumps() {
        let mut pointer = Pointer::default();
        pointer.aim(0.0, HOME, BUTTON);
        let before = pointer.picture(0.3, HOME).tip.unwrap().at;
        pointer.aim(0.3, HOME, FIELD);
        let after = pointer.picture(0.3, HOME).tip.unwrap().at;
        assert!(far(before, after) < 0.5, "{before:?} {after:?}");
        let mut last = after;
        for step in 1..200 {
            let now = pointer.picture(0.3 + f64::from(step) / 120.0, HOME).tip.unwrap().at;
            assert!(far(last, now) < 40.0, "{last:?} {now:?}");
            last = now;
        }
        assert!(far(last, tip(FIELD)) < 0.5);
    }

    #[test]
    fn aiming_at_the_same_thing_again_only_waits_for_what_is_left() {
        let mut pointer = Pointer::default();
        let wait = pointer.aim(0.0, HOME, BUTTON);
        assert!((pointer.aim(0.2, HOME, BUTTON) - (wait - 0.2)).abs() < 1e-6);
        assert!(pointer.aim(5.0, HOME, BUTTON) == 0.0);
    }

    #[test]
    fn it_carries_things_and_marks_the_place_before_it_lets_go() {
        let mut pointer = Pointer::default();
        let wait = pointer.aim(0.0, HOME, BUTTON);
        pointer.press(wait);
        let long = pointer.carry(wait + 0.2, HOME, FIELD);
        let there = wait + 0.2 + long;
        assert_eq!(pointer.holding(), Some(FIELD));
        pointer.drop(wait + 0.3);
        assert!(pointer.picture(wait + 0.4, HOME).ring.is_none_or(|ring| ring.alpha < 0.6));
        assert!(pointer.picture(there + 0.05, HOME).ring.is_some());
        assert!(pointer.picture(there + 0.05, HOME).frames.len() == 1);
        assert!(pointer.picture(there + 1.0, HOME).frames.is_empty());
    }

    #[test]
    fn it_comes_home_and_then_draws_nothing() {
        let mut pointer = Pointer::default();
        assert_eq!(pointer.home(0.0, HOME), 0.0);
        let wait = pointer.aim(0.0, HOME, BUTTON);
        pointer.look = Look::Done;
        let long = pointer.home(wait, HOME);
        let almost = pointer.picture(wait + long - 0.01, HOME).tip.unwrap();
        assert!(far(almost.at, HOME) < 6.0 && almost.look == Look::Done);
        let gone = pointer.picture(wait + long + 0.5, HOME);
        assert!(gone.tip.is_none() && gone.frames.is_empty() && !gone.moving);
        assert!((pointer.home(wait + 0.1, HOME) - (long - 0.1)).abs() < 1e-6);
    }

    #[test]
    fn turning_back_on_the_way_home_starts_where_it_is() {
        let mut pointer = Pointer::default();
        let wait = pointer.aim(0.0, HOME, BUTTON);
        pointer.home(wait, HOME);
        let before = pointer.picture(wait + 0.3, HOME).tip.unwrap().at;
        pointer.aim(wait + 0.3, HOME, FIELD);
        assert!(far(before, pointer.picture(wait + 0.3, HOME).tip.unwrap().at) < 0.5);
        let mut early = Pointer::default();
        early.aim(0.0, HOME, BUTTON);
        let before = early.picture(0.25, HOME).tip.unwrap().at;
        early.home(0.25, HOME);
        assert!(far(before, early.picture(0.25, HOME).tip.unwrap().at) < 0.5);
    }

    #[test]
    fn with_less_motion_it_fades_in_place_and_never_travels() {
        let mut pointer = Pointer { still: true, ..Pointer::default() };
        let wait = pointer.aim(0.0, HOME, BUTTON);
        assert!(wait < 0.3, "{wait}");
        let soon = pointer.picture(0.03, HOME);
        let shown = soon.tip.unwrap();
        assert!(far(shown.at, tip(BUTTON)) < 0.5 && shown.alpha < 0.5 && soon.trail.is_empty());
        let long = pointer.home(1.0, HOME);
        let leaving = pointer.picture(1.0 + long / 2.0, HOME).tip.unwrap();
        assert!(far(leaving.at, tip(BUTTON)) < 0.5 && leaving.alpha < 0.6);
    }

    #[test]
    fn the_pace_changes_how_long_it_takes() {
        let times = [0.6, 1.0, 1.5].map(|pace| Pointer { pace, ..Pointer::default() }.aim(0.0, HOME, BUTTON));
        assert!(times[0] < times[1] && times[1] < times[2], "{times:?}");
    }

    #[test]
    fn the_flat_picture_holds_every_part_in_order() {
        let mut pointer = Pointer::default();
        pointer.aim(0.0, HOME, BUTTON);
        let picture = pointer.picture(0.35, HOME);
        let flat = picture.flat();
        let trail = picture.trail.len();
        assert!(trail > 0);
        assert_eq!(flat.len(), 2 + trail * 6 + 1 + picture.frames.len() * 5 + 4 + 5);
        assert_eq!(flat[1] as usize, trail);
        let tip = &flat[flat.len() - 5..];
        assert_eq!([tip[0], tip[1]], picture.tip.unwrap().at);
    }
}
