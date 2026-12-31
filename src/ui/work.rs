use std::sync::OnceLock;
use std::time::Duration;

use rune::{
    Align, Color, Cx, DisplayTarget, Drag, El, Key, KeyPolicy, LineCap, LiveShape, OverlayHandle, OverlayInput,
    OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Path, ScreenEdge, Shape, Side, TextEdit, Transition,
    Tx, canvas_live, col, el, icon, row, text,
};

use super::float::{Float, PAD, Room};
use super::motion::{self, arrive};
use super::panel;
use super::theme::{Pal, TALL, entry, field, label, strong, style};
use super::{SUMMON, icons, logo};
use crate::screen::pointer::{Area, Look, Picture, Ring, Spot, Tip};
use crate::screen::show::{self, Card, Hearing, Mode, Shown};

pub static BAR: OnceLock<OverlayHandle<Bar>> = OnceLock::new();
pub static SKY: OnceLock<OverlayHandle<Sky>> = OnceLock::new();

const WINDOWS: bool = cfg!(target_os = "windows");
const ROOM: Spot = [540.0 + 2.0 * PAD, 200.0];
const HIGH: f32 = 48.0;
const LOGO: f32 = 24.0;
const CORNER: f32 = 3.7;
const CARD: f32 = 300.0;
const ASIDE: f32 = 26.0;
const EDGE: f32 = 50.0;
const SMALL: f32 = 184.0;
const LOW: f32 = 36.0;
const FADE: Duration = Duration::from_millis(160);
const REST: Duration = Duration::from_secs(20);

#[derive(Clone, Copy)]
enum Go {
    To(Spot),
    Line(Spot),
    Bend(Spot, Spot),
    Shut,
}

const HALF: [Go; 9] = [
    Go::To([3.7, 15.21]),
    Go::Line([3.7, 5.4]),
    Go::Bend([3.7, 3.7], [5.4, 3.7]),
    Go::Line([18.8, 3.7]),
    Go::Bend([20.3, 3.7], [19.35, 4.65]),
    Go::Line([4.65, 19.35]),
    Go::Bend([3.7, 20.3], [3.7, 18.8]),
    Go::Line([3.7, 15.21]),
    Go::Shut,
];
const INNER: [Go; 4] =
    [Go::To([7.3, 11.61]), Go::Line([7.3, 8.4]), Go::Bend([7.3, 7.3], [8.4, 7.3]), Go::Line([11.61, 7.3])];
const TICK: [Go; 3] = [Go::To([6.6, 9.2]), Go::Line([8.6, 11.2]), Go::Line([12.4, 6.9])];

fn path(steps: &[Go], place: impl Fn(Spot) -> Spot) -> Path {
    steps.iter().fold(Path::new(), |path, step| match *step {
        Go::To(to) => path.move_to(place(to)),
        Go::Line(to) => path.line_to(place(to)),
        Go::Bend(by, to) => path.quad_to(place(by), place(to)),
        Go::Shut => path.close(),
    })
}

fn corners([x, y, wide, high]: Area) -> Path {
    let round = 6.0_f32.min(wide / 4.0).min(high / 4.0);
    let long = 16.0_f32.min(wide * 0.42).min(high * 0.46);
    let (right, low) = (x + wide, y + high);
    path(
        &[
            Go::To([x, y + long]),
            Go::Line([x, y + round]),
            Go::Bend([x, y], [x + round, y]),
            Go::Line([x + long, y]),
            Go::To([right, low - long]),
            Go::Line([right, low - round]),
            Go::Bend([right, low], [right - round, low]),
            Go::Line([right - long, low]),
        ],
        |spot| spot,
    )
}

fn circle([x, y]: Spot, radius: f32) -> Path {
    let points: Vec<Spot> = (0..48)
        .map(|step| (step as f32 / 48.0 * std::f32::consts::TAU).sin_cos())
        .map(|(sin, cos)| [x + cos * radius, y + sin * radius])
        .collect();
    Path::new().polygon(points)
}

fn paint(mut shape: Shape, picture: &Picture, pal: &Pal) -> Shape {
    let (amber, ink) = (pal.accent, pal.accent_fg);
    for dash in &picture.trail {
        shape = shape.line(dash.from, dash.to, dash.wide, LineCap::Round, amber.alpha(dash.alpha));
    }
    for (area, alpha) in &picture.frames {
        let corners = corners(*area);
        shape = shape
            .stroke_path(&corners, 5.5, LineCap::Round, ink.alpha(*alpha))
            .stroke_path(&corners, 3.0, LineCap::Round, amber.alpha(*alpha));
    }
    if let Some(Ring { at, radius, alpha }) = picture.ring {
        shape = shape.stroke_path(&circle(at, radius), 3.0, LineCap::Round, amber.alpha(alpha));
    }
    let Some(Tip { at, scale, alpha, look }) = picture.tip else {
        return shape;
    };
    let place = |[x, y]: Spot| [at[0] + (x - CORNER) * scale, at[1] + (y - CORNER) * scale];
    let half = path(&HALF, place);
    let fill = if look == Look::Hollow { Color::WHITE } else { amber };
    let inner = if look == Look::Done { path(&TICK, place) } else { path(&INNER, place) };
    shape
        .fill_path(&half, fill.alpha(alpha))
        .stroke_path(&half, 1.5 * scale, LineCap::Round, ink.alpha(alpha))
        .stroke_path(&inner, 1.9 * scale, LineCap::Round, ink.alpha(alpha))
}

fn landed(bar: &mut Bar, [x, y, _, _]: Area) {
    let [left, top, _, _] = bar.float.room.whole;
    show::home_at(bar.float.room.id, [x + CORNER - left, y + CORNER - top]);
}

fn talks(shown: &Shown) -> Option<&Hearing> {
    shown.hearing.as_ref().filter(|hearing| hearing.open)
}

fn wide(shown: &Shown) -> f32 {
    match shown.mode {
        Mode::Small => SMALL,
        Mode::Done if shown.undo => 540.0,
        Mode::Done => 460.0,
        Mode::Lost => 520.0,
        _ if talks(shown).is_some() => 460.0,
        _ => 420.0,
    }
}

pub struct Bar {
    shown: Shown,
    up: bool,
    aims: bool,
    display: i64,
    float: Float,
    docked: bool,
    aside: bool,
    under: bool,
    field: TextEdit,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            shown: Shown::default(),
            up: false,
            aims: false,
            display: 0,
            float: Float::new(ROOM, [420.0, HIGH]),
            docked: false,
            aside: false,
            under: false,
            field: TextEdit::default(),
        }
    }
}

#[derive(Default)]
pub struct Sky {
    card: Option<Card>,
    note: Option<show::Note>,
    bar: Area,
    origin: Spot,
    live: LiveShape,
}

impl Bar {
    fn follow(&mut self, tx: &mut Tx) -> bool {
        let Some((bar, sky)) = BAR.get().zip(SKY.get()) else {
            return false;
        };
        let (shown, next) = show::view();
        if let Some(next) = next {
            tx.wake_after(next);
        }
        let hidden = shown.aside;
        let up = shown.mode != Mode::Rest && !hidden;
        let was = self.up && self.shown.working();
        if up && (!self.up || self.display != shown.display) {
            self.display = shown.display;
            if let Some(room) = Room::find(shown.display).filter(|room| !self.up || room.id != self.float.room.id) {
                self.float.enter(room);
                sky.set_display(room.target());
            }
        }
        let asks = up && shown.card.is_some();
        if asks != self.shown.card.is_some() {
            sky.set_input(if asks { OverlayInput::Regions } else { OverlayInput::None });
        }
        if up {
            self.float.sized(wide(&shown), self.float.area()[3]);
            if self.float.follow(bar, &shown.avoid) {
                tx.wake_after(Duration::ZERO);
            }
        }
        let (card, note) = (shown.card.clone(), shown.note.clone());
        let (area, [left, top, _, _]) = (self.float.area(), self.float.room.whole);
        sky.update_if(move |sky, tx| {
            sky.draw(tx);
            let moved = card.as_ref().is_some_and(|card| card.beside.is_none()) && sky.bar != area;
            let changed = moved || sky.card != card || sky.note != note;
            (sky.card, sky.note, sky.bar, sky.origin) = (card, note, area, [left, top]);
            changed
        });
        let aims = up && shown.mode != Mode::Small;
        if aims != self.aims {
            self.aims = aims;
            if aims {
                sky.show();
            } else {
                sky.fade_out(FADE);
            }
        }
        if up != self.up {
            self.up = up;
            if up {
                bar.fade_in(FADE);
            } else {
                bar.fade_out(FADE);
            }
        }
        let works = up && shown.working();
        if !up {
            self.shown.card = None;
        }
        let (talked, talking) = (talks(&self.shown).is_some(), up && talks(&shown).is_some());
        if talked && !talking {
            self.field.clear();
            self.shown.hearing = None;
            bar.release_keys();
        }
        let under = up && !talking && self.float.hides(&shown.avoid);
        let docked = self.float.docked();
        let mut changed = std::mem::replace(&mut self.docked, docked) != docked;
        if under != self.under {
            self.under = under;
            changed = true;
            bar.set_input(if under { OverlayInput::None } else { OverlayInput::Regions });
        }
        if up && self.shown != shown {
            self.shown = shown;
            changed = true;
        }
        let aside = std::mem::replace(&mut self.aside, hidden) != hidden;
        if works != was || aside {
            panel::tell(|app, _| panel::show(app));
        }
        changed
    }
}

impl Sky {
    fn draw(&self, tx: &mut Tx) {
        let picture = show::picture();
        self.live.update(|shape| paint(shape, &picture, &Pal::new(true)));
        if picture.moving {
            tx.wake_after(Duration::ZERO);
        }
    }
}

pub fn refresh() {
    if let Some(bar) = BAR.get() {
        bar.update_if(Bar::follow);
    }
}

pub fn bar() -> OverlaySpec<Bar> {
    OverlaySpec::new("Orryn at work", (ROOM[0], ROOM[1]), bar_view)
        .edge(if WINDOWS { ScreenEdge::Bottom } else { ScreenEdge::Top })
        .margin(0.0)
        .align(Align::Center)
        .options(OverlayOptions {
            display: DisplayTarget::UnderPointer,
            level: OverlayLevel::AboveStatus,
            exclude_from_capture: true,
            input: OverlayInput::Regions,
            keys: KeyPolicy::OnDemand,
            ..Default::default()
        })
        .release_gpu_after(REST)
        .poll(|bar, _, tx| bar.follow(tx))
        .on_key(|bar, event, tx| {
            let leaves = event.key == Key::Escape && talks(&bar.shown).is_some();
            if leaves {
                quit(bar, tx);
            }
            leaves
        })
}

pub fn sky() -> OverlaySpec<Sky> {
    OverlaySpec::new("Orryn's pointer", (ROOM[0], ROOM[1]), sky_view)
        .options(OverlayOptions {
            placement: Some(OverlayPlacement::FullScreen),
            display: DisplayTarget::UnderPointer,
            level: OverlayLevel::AboveOverlays,
            exclude_from_capture: true,
            input: OverlayInput::None,
            ..Default::default()
        })
        .release_gpu_after(REST)
        .poll(|sky, _, tx| {
            sky.draw(tx);
            false
        })
}

fn key(pal: &Pal, name: &str, title: &str, first: bool) -> El {
    let (ground, ink) = if first { (pal.accent, pal.accent_fg) } else { (pal.border, pal.text) };
    row()
        .key(format!("work-{name}"))
        .role("button")
        .label(title.to_string())
        .focusable(true)
        .hit()
        .h(32.0)
        .px(14.0)
        .radius(10.0)
        .center()
        .shrink()
        .fill(ground)
        .hover_brightness(1.08)
        .press_scale(0.96)
        .child(text(title.to_string()).font(style(14.0, 500.0)).color(ink).truncate())
}

fn round(pal: &Pal, name: &str, help: &str, glyph: &'static rune::Icon, size: f32, ink: Color) -> El {
    row()
        .key(format!("work-{name}"))
        .role("button")
        .label(help.to_string())
        .help(help)
        .focusable(true)
        .hit()
        .size(32.0, 32.0)
        .radius(16.0)
        .center()
        .shrink()
        .fill(pal.raised)
        .hover(pal.border_strong)
        .press_scale(0.92)
        .child(icon(glyph, size).color(ink))
}

fn open(_: &mut Bar) {
    panel::tell(|app, tx| app.leave_panel(tx));
    if let Some(summon) = SUMMON.get() {
        summon();
    }
    show::close();
}

fn undo(_: &mut Bar) {
    show::undo();
    panel::tell(|_, _| {});
}

fn talk(bar: &mut Bar, tx: &mut Tx) {
    if talks(&bar.shown).is_some() {
        return quit(bar, tx);
    }
    show::talk(true);
    if let Some(handle) = BAR.get() {
        handle.request_keys();
        tx.focus("work-field", false);
    }
    listen(bar.shown.mic);
}

fn listen(on: bool) {
    panel::tell(move |app, tx| app.voice_interject(on, tx));
}

fn quit(_: &mut Bar, tx: &mut Tx) {
    tx.blur();
    show::talk(false);
    listen(false);
}

fn tell(bar: &mut Bar, tx: &mut Tx) {
    let words = bar.field.text.trim().to_string();
    if words.is_empty() {
        return;
    }
    quit(bar, tx);
    panel::tell(move |app, tx| app.tell_work(words, tx));
}

fn writing(bar: &mut Bar, _: &mut Tx) {
    show::waits();
    if talks(&bar.shown).is_some_and(|hearing| hearing.mic) {
        listen(false);
    }
}

fn talk_row(shown: &Shown, hearing: &Hearing, edit: &TextEdit, pal: &Pal) -> El {
    let hint = match hearing {
        Hearing { mic: true, words, .. } if !words.is_empty() => words,
        Hearing { mic: true, .. } => "Say or type what to change",
        _ => "Type what to change",
    };
    let input = entry(edit, hint)
        .on_edit(|bar: &mut Bar| &mut bar.field)
        .on_change(writing)
        .on_submit(tell)
        .build(&pal.kit())
        .key("work-field");
    let input = field(pal, edit, input).radius(TALL / 2.0).fill(pal.raised).hit().grow(1.0).min_w(0.0);
    let on = hearing.mic;
    let main = if edit.text.trim().is_empty() {
        shown.mic.then(|| {
            let (name, ground, ink) = if on {
                ("Stop listening", pal.accent, pal.accent_fg)
            } else {
                ("Talk instead", pal.raised, pal.secondary)
            };
            round(pal, "mic", name, &icons::MIC, 19.0, ink).fill(ground).on_press(move |_: &mut Bar| listen(!on))
        })
    } else {
        Some(round(pal, "send", "Send", &icons::SEND, 19.0, pal.accent_fg).fill(pal.accent).on_press(tell))
    };
    row()
        .key("work-words")
        .w_full()
        .px(8.0)
        .pb(8.0)
        .gap(8.0)
        .center_y()
        .transition(arrive())
        .child(input)
        .children(main.map(|main| main.size(TALL, TALL).radius(TALL / 2.0)))
}

fn full(shown: &Shown, edit: &TextEdit, pal: &Pal, still: bool) -> El {
    let done = shown.mode == Mode::Done;
    let busy = shown.mode == Mode::Work && shown.card.is_none() && !still;
    let mark = if shown.away { logo::halves(pal, "work-mark", LOGO) } else { logo::mark(pal, "work-mark", LOGO, busy) };
    let title = if done || shown.mode == Mode::Lost { strong } else { label };
    let mut words = col()
        .key(format!("work-{:?}-{}", shown.mode, shown.title))
        .transition(Transition::opacity())
        .grow(1.0)
        .min_w(0.0)
        .child(title(shown.title.clone(), 15.0, pal.text).w_full().truncate());
    if !shown.sub.is_empty() {
        words = words.child(label(shown.sub.clone(), 14.0, pal.secondary).w_full().wrap().max_lines(2));
    }
    let place = el().size(LOGO, LOGO).shrink().child(mark);
    let mut line = row()
        .w_full()
        .min_h(HIGH)
        .pl(16.0)
        .pr(8.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .child(if still { place } else { place.on_screen_layout(landed) })
        .child(words);
    if shown.mode == Mode::Yours {
        line = line.child(key(pal, "on", "Carry on", false).on_press(|_: &mut Bar| show::go_on()));
    }
    let talking = talks(shown);
    let line = if done {
        if shown.undo {
            line = line.child(key(pal, "undo", "Undo", false).on_press(undo));
        }
        line.child(key(pal, "open", "Open", true).on_press(open)).child(
            round(pal, "close", "Close", &icons::CLOSE, 15.0, pal.secondary).on_press(|_: &mut Bar| show::close()),
        )
    } else {
        let (name, glyph) = match talking {
            Some(_) => ("Close without saying anything", &icons::CLOSE),
            None if shown.mic => ("Say or type what to change", &icons::MIC),
            None => ("Type what to change", &icons::KEYBOARD),
        };
        line.child(round(pal, "talk", name, glyph, 17.0, pal.secondary).on_press(talk)).child(
            round(pal, "stop", "Stop. Pressing Esc twice does the same", &icons::STOP_FULL, 24.0, pal.accent)
                .on_press(|_: &mut Bar| show::stop()),
        )
    };
    match talking {
        Some(hearing) => col().w_full().child(line).child(talk_row(shown, hearing, edit, pal)),
        None => line,
    }
}

fn small(shown: &Shown, pal: &Pal, still: bool) -> El {
    row()
        .key("work-small")
        .role("button")
        .label(format!("{}. Open Orryn", shown.title))
        .help("Open Orryn")
        .focusable(true)
        .hit()
        .w_full()
        .h(LOW)
        .gap(8.0)
        .center()
        .press_scale(0.97)
        .child(el().size(18.0, 18.0).shrink().child(logo::mark(pal, "work-small-mark", 18.0, !still)))
        .child(label(shown.title.clone(), 14.0, pal.text).truncate())
        .on_press(open)
}

fn strip(shown: &Shown, edit: &TextEdit, inset: Option<f32>, pal: &Pal, still: bool) -> El {
    let line = if shown.mode == Mode::Small { small(shown, pal, still) } else { full(shown, edit, pal, still) };
    let bar = col()
        .key("work-bar")
        .role("status")
        .label(shown.title.clone())
        .hit()
        .w(wide(shown))
        .shrink()
        .fill(pal.bg)
        .motion(motion::MOVE)
        .child(line);
    match inset {
        Some(inset) => bar.pt(inset).corners([0.0, 0.0, 22.0, 22.0]),
        None => bar.radius(24.0).border(1.0, pal.border_strong).shadow(6.0, 16.0, pal.shade()),
    }
}

fn pulled(bar: &mut Bar, drag: &mut Drag, tx: &mut Tx) {
    if bar.float.pull(drag) {
        tx.request_poll();
    }
}

fn bar_view(bar: &Bar, _: &mut Cx<Bar>) -> El {
    let ground = col().w_full().h_full().items_center().dim(if bar.under { 0.25 } else { 1.0 });
    let (float, inset) = (&bar.float, bar.float.room.inset);
    let docked = float.docked().then_some(inset);
    let ground = match docked {
        _ if float.low() => ground.justify_end().pb(PAD),
        Some(inset) => ground.pt(float.lead() - inset),
        None => ground.pt(float.lead()),
    };
    let above = docked.unwrap_or_default();
    ground.child(
        strip(&bar.shown, &bar.field, docked, &Pal::new(true), false)
            .on_drag(pulled)
            .on_layout(move |bar: &mut Bar, [_, _, _, high]| {
                bar.float.sized(wide(&bar.shown), high - above);
            }),
    )
}

fn spot(name: &str, [x, y, wide, high]: Area) -> El {
    el().key(name.to_string()).absolute(x, y).size(wide, high)
}

fn beside(area: Area, room: f32) -> Side {
    let need = CARD + ASIDE + EDGE;
    if area[0] >= need || room - area[0] - area[2] >= need { Side::Right } else { Side::Bottom }
}

fn question(card: &Card, pal: &Pal) -> El {
    let id = card.id;
    let few = card.buttons.len() < 3;
    let choice = |one: &show::Button| {
        let code = one.code;
        let made = key(pal, &format!("answer{code}"), &one.title, one.main).h(42.0).radius(12.0);
        let made = if few { made.grow(1.0).w(0.0).min_w(0.0) } else { made.w_full() };
        made.on_press(move |_: &mut Sky| show::answer(id, code))
    };
    let mut body = col()
        .key(format!("work-ask{id}"))
        .role("dialog")
        .label(card.title.clone())
        .hit()
        .w(CARD)
        .pt(16.0)
        .px(18.0)
        .pb(18.0)
        .gap(6.0)
        .radius(20.0)
        .fill(pal.bg)
        .border(1.0, pal.border_strong)
        .shadow(8.0, 22.0, pal.shade())
        .transition(arrive())
        .child(strong(card.title.clone(), 16.0, pal.text).w_full().wrap())
        .child(label(card.text.clone(), 14.0, pal.secondary).w_full().wrap().max_lines(6));
    if !card.note.is_empty() {
        body = body.child(label(card.note.clone(), 13.0, pal.muted).w_full().wrap().max_lines(3));
    }
    let line = if few { row() } else { col() };
    body.child(line.w_full().pt(10.0).gap(8.0).children(card.buttons.iter().map(choice)))
}

fn said(note: &show::Note, pal: &Pal) -> El {
    row()
        .key("work-note")
        .px(12.0)
        .py(9.0)
        .radius(10.0)
        .fill(pal.bg)
        .border(1.0, pal.border_strong)
        .shadow(4.0, 12.0, pal.shade())
        .transition(arrive())
        .child(text(note.text.clone()).font(style(14.0, 500.0)).color(pal.text).max_w(336.0).wrap())
}

fn asked(sky: &mut Sky, [x, y, wide, high]: Area) {
    show::asks_at([x - sky.origin[0], y - sky.origin[1], wide, high]);
}

fn sky_layers(sky: &Sky, (room, high): (f32, f32), still: bool) -> El {
    let pal = Pal::new(true);
    let mut layers = el().w_full().h_full().child(canvas_live(&sky.live).absolute(0.0, 0.0).size(room, high));
    if let Some(note) = &sky.note {
        layers = layers
            .child(spot("work-noted", note.beside))
            .child(said(note, &pal).anchored("work-noted", Side::Bottom, Align::Center, ASIDE));
    }
    if let Some(card) = &sky.card {
        let (area, side, align) = match card.beside {
            Some([x, y, wide, tall]) => {
                let area = [x, y, wide, tall + 14.0];
                match beside(area, room) {
                    Side::Right => (area, Side::Right, Align::End),
                    side => (area, side, Align::Center),
                }
            }
            None if sky.bar[1] + sky.bar[3] / 2.0 > high / 2.0 => (sky.bar, Side::Top, Align::Center),
            None => (sky.bar, Side::Bottom, Align::Center),
        };
        let asks = question(card, &pal);
        let asks = if still { asks } else { asks.on_screen_layout(asked) };
        layers = layers
            .child(spot("work-asked", area))
            .child(asks.anchored("work-asked", side, align, ASIDE).anchored_margin(EDGE));
    }
    layers
}

fn sky_view(sky: &Sky, cx: &mut Cx<Sky>) -> El {
    sky_layers(sky, cx.window_size(), false)
}

pub fn still(room: Spot) -> El {
    let (shown, _) = show::view();
    let bar = [(room[0] - wide(&shown)) / 2.0, if WINDOWS { room[1] - HIGH - 16.0 } else { 0.0 }, wide(&shown), HIGH];
    let sky = Sky { card: shown.card.clone(), note: shown.note.clone(), bar, ..Sky::default() };
    sky.live.update(|shape| paint(shape, &show::picture(), &Pal::new(true)));
    let ground = col().w_full().h_full().items_center();
    let ground = if WINDOWS { ground.justify_end().pb(16.0) } else { ground };
    el().w_full()
        .h_full()
        .child(ground.child(strip(&shown, &TextEdit::default(), (!WINDOWS).then_some(0.0), &Pal::new(true), true)))
        .child(sky_layers(&sky, (room[0], room[1]), true).absolute(0.0, 0.0).size(room[0], room[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_stands_where_there_is_room_for_it() {
        assert_eq!(beside([900.0, 500.0, 96.0, 32.0], 1440.0), Side::Right);
        assert_eq!(beside([1300.0, 500.0, 96.0, 32.0], 1440.0), Side::Right);
        assert_eq!(beside([120.0, 500.0, 1200.0, 40.0], 1440.0), Side::Bottom);
    }
}
