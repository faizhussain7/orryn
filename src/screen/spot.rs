use super::pointer::{Area, Spot};

const GAP: f32 = 14.0;
const TOUCH: f32 = 1.0;

pub type Share = [f32; 2];

fn within([left, top, wide, high]: Area, [across, down]: Spot, [x, y]: Spot) -> Spot {
    [x.min(left + wide - across).max(left), y.min(top + high - down).max(top)]
}

pub fn low(share: Share) -> bool {
    share[1] > 0.5
}

pub fn placed(free: Area, size: Spot, share: Share) -> Spot {
    let [left, top, wide, high] = free;
    let edge = top + high * share[1];
    let y = if low(share) { edge - size[1] } else { edge };
    within(free, size, [left + wide * share[0] - size[0] / 2.0, y])
}

pub fn share(free: Area, size: Spot, at: Spot) -> Share {
    let [left, top, wide, high] = free;
    let [x, y] = within(free, size, at);
    let edge = if y + size[1] / 2.0 > top + high / 2.0 { y + size[1] } else { y };
    [(x + size[0] / 2.0 - left) / wide.max(1.0), (edge - top) / high.max(1.0)]
}

fn shared([x, y, wide, high]: Area, [left, top, across, down]: Area) -> f32 {
    let over = (x + wide).min(left + across) - x.max(left);
    let under = (y + high).min(top + down) - y.max(top);
    over.max(0.0) * under.max(0.0)
}

pub fn covers(area: Area, avoid: &[Area]) -> f32 {
    avoid.iter().map(|other| shared(area, *other)).sum()
}

pub fn clear(free: Area, size: Spot, home: Area, now: Option<Spot>, avoid: &[Area]) -> Option<Spot> {
    let around: Vec<Area> = avoid
        .iter()
        .map(|[x, y, wide, high]| [x - GAP, y - GAP, wide + 2.0 * GAP, high + 2.0 * GAP])
        .collect();
    let hidden = |area: Area| match covers(area, &around) {
        hides if hides < TOUCH => 0.0,
        hides => hides / (area[2] * area[3]),
    };
    let hides = |[x, y]: Spot| hidden([x, y, size[0], size[1]]);
    let at_home = hidden(home);
    if at_home == 0.0 {
        return None;
    }
    let now = now.map(|at| within(free, size, at));
    if let Some(at) = now.filter(|at| hides(*at) == 0.0) {
        return Some(at);
    }
    let from = [home[0] + (home[2] - size[0]) / 2.0, home[1] + (home[3] - size[1]) / 2.0];
    let [left, top, wide, high] = free;
    let (right, bottom) = (left + wide - size[0], top + high - size[1]);
    let mut spots = vec![[from[0], top], [from[0], bottom], [left, top], [right, top], [left, bottom], [right, bottom]];
    for [x, y, across, down] in &around {
        let (above, below) = (y - size[1], y + down);
        spots.extend([[from[0], above], [from[0], below], [x - size[0], from[1]], [x + across, from[1]]]);
    }
    let far = |[x, y]: Spot| (x - from[0]).hypot(y - from[1]);
    let best = spots
        .into_iter()
        .map(|at| within(free, size, at))
        .map(|at| (at, hides(at)))
        .min_by(|(a, one), (b, two)| one.total_cmp(two).then(far(*a).total_cmp(&far(*b))));
    best.filter(|(_, hides)| *hides < at_home).map(|(at, _)| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Area = [12.0, 36.0, 1416.0, 852.0];
    const BAR: Spot = [392.0, 48.0];
    const HOME: Area = [524.0, 0.0, 392.0, 76.0];

    fn hides(at: Spot, size: Spot, avoid: &[Area]) -> bool {
        covers([at[0], at[1], size[0], size[1]], avoid) > 0.0
    }

    #[test]
    fn a_place_means_the_same_on_every_screen_and_for_every_size() {
        for at in [[12.0, 36.0], [300.0, 200.0], [1036.0, 840.0], [524.0, 700.0]] {
            let kept = share(ROOM, BAR, at);
            let back = placed(ROOM, BAR, kept);
            assert!((back[0] - at[0]).abs() < 0.1 && (back[1] - at[1]).abs() < 0.1, "{at:?} {back:?}");
        }
        let bottom = share(ROOM, BAR, [524.0, 840.0]);
        assert!(low(bottom));
        let tall = placed(ROOM, [440.0, 500.0], bottom);
        assert!((tall[1] + 500.0 - 888.0).abs() < 0.1, "{tall:?}");
        let phone = placed([12.0, 40.0, 387.0, 800.0], [336.0, 56.0], bottom);
        assert!((phone[1] + 56.0 - 840.0).abs() < 0.1 && phone[0] >= 12.0, "{phone:?}");
        assert_eq!(placed(ROOM, [2000.0, 48.0], [0.5, 0.0])[0], 12.0);
    }

    #[test]
    fn the_bar_stays_at_home_until_something_lies_under_it() {
        assert_eq!(clear(ROOM, BAR, HOME, None, &[]), None);
        assert_eq!(clear(ROOM, BAR, HOME, None, &[[700.0, 400.0, 60.0, 24.0]]), None);
        let near = [[700.0, 40.0, 60.0, 24.0], [720.0, 52.0, 44.0, 44.0]];
        let aside = clear(ROOM, BAR, HOME, None, &near).unwrap();
        assert!(!hides(aside, BAR, &near) && aside[1] < 160.0, "{aside:?}");
    }

    #[test]
    fn it_keeps_its_place_while_that_place_is_free() {
        let first = [[700.0, 40.0, 60.0, 24.0]];
        let aside = clear(ROOM, BAR, HOME, None, &first).unwrap();
        let next = [[640.0, 30.0, 60.0, 24.0]];
        assert_eq!(clear(ROOM, BAR, HOME, Some(aside), &next), Some(aside));
        let under = [[640.0, 30.0, 60.0, 24.0], [640.0, aside[1] + 10.0, 60.0, 24.0]];
        let moved = clear(ROOM, BAR, HOME, Some(aside), &under).unwrap();
        assert!(!hides(moved, BAR, &under) && moved != aside);
        assert_eq!(clear(ROOM, BAR, HOME, Some(aside), &[]), None);
    }

    #[test]
    fn it_finds_room_on_a_phone_for_every_place_it_could_press() {
        let free = [12.0, 32.0, 387.0, 840.0];
        let size = [336.0, 64.0];
        let home = [37.0, 32.0, 336.0, 64.0];
        for y in (0..880).step_by(8) {
            for x in [0.0, 60.0, 180.0, 300.0, 360.0] {
                let target = [[x, y as f32, 48.0, 48.0], [x + 20.0, y as f32 + 30.0, 44.0, 44.0]];
                let at = clear(free, size, home, None, &target).unwrap_or([home[0], home[1]]);
                assert!(!hides(at, size, &target), "{target:?} {at:?}");
            }
        }
        let field = [[0.0, 30.0, 411.0, 60.0]];
        let at = clear(free, size, home, None, &field).unwrap();
        assert!(at[1] >= 90.0 && at[1] < 120.0, "{at:?}");
    }

    #[test]
    fn a_target_as_large_as_the_screen_does_not_send_it_around() {
        assert_eq!(clear(ROOM, BAR, HOME, None, &[[0.0, 0.0, 1440.0, 900.0]]).map(|at| at[1]), None);
    }
}
