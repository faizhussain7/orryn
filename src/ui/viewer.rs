use rune::{Drag, El, Key, KeyEvent, LiveRegion, Phase, Tx, col, el, row};
use rune_kit::{Kit, Skeleton};

use super::theme::{Pal, icon_button, label, pill, strong};
use super::{App, icons};
use crate::genui::{GenUiAction, Picture};

const BAR: f32 = 56.0;
const THUMB: f32 = 52.0;
const MAX_ZOOM: f32 = 5.0;
const DETAIL_ZOOM: f32 = 2.5;

pub struct Viewer {
    items: Vec<Picture>,
    at: usize,
    zoom: f32,
    pan: [f32; 2],
    grab: [f32; 2],
    swipe: [f32; 2],
    across: Option<bool>,
    chrome: bool,
    paper: Option<String>,
    place: &'static str,
}

#[derive(Clone, Copy)]
struct Frame {
    stage: [f32; 2],
    fitted: [f32; 2],
}

impl Frame {
    fn clamp(&self, pan: [f32; 2], zoom: f32) -> [f32; 2] {
        std::array::from_fn(|i| {
            let limit = ((self.fitted[i] * zoom - self.stage[i]) / 2.0).max(0.0);
            pan[i].clamp(-limit, limit)
        })
    }
}

impl Viewer {
    pub fn new(items: Vec<Picture>, at: usize) -> Self {
        let at = at.min(items.len().saturating_sub(1));
        Self {
            items,
            at,
            zoom: 1.0,
            pan: [0.0; 2],
            grab: [0.0; 2],
            swipe: [0.0; 2],
            across: None,
            chrome: true,
            paper: None,
            place: "",
        }
    }

    pub fn of_paper(items: Vec<Picture>, id: String) -> Self {
        Self { paper: Some(id), place: "Kept encrypted in My documents", ..Self::new(items, 0) }
    }

    pub fn of_face(face: Picture) -> Self {
        Self { place: "Kept encrypted in Personalize", ..Self::new(vec![face], 0) }
    }

    fn zoom_to(&mut self, zoom: f32, about: [f32; 2], frame: Frame) {
        let zoom = zoom.clamp(1.0, MAX_ZOOM);
        let ratio = zoom / self.zoom;
        let pan = std::array::from_fn(|i| about[i] - (about[i] - self.pan[i]) * ratio);
        self.zoom = zoom;
        self.pan = frame.clamp(pan, zoom);
    }

    fn drag(&mut self, d: &Drag, frame: Frame) -> isize {
        match d.phase {
            Phase::Down => {
                self.grab = self.pan;
                self.swipe = [0.0; 2];
                self.across = None;
            }
            Phase::Move if self.zoom > 1.0 => {
                self.pan = frame.clamp([self.grab[0] + d.dx, self.grab[1] + d.dy], self.zoom);
            }
            Phase::Move => {
                if self.across.is_none() && d.dx.abs().max(d.dy.abs()) > 6.0 {
                    self.across = Some(d.dx.abs() > d.dy.abs());
                }
                let first = self.at == 0 && d.dx > 0.0;
                let last = self.at + 1 >= self.items.len() && d.dx < 0.0;
                self.swipe = match self.across {
                    Some(true) => [if first || last { d.dx * 0.3 } else { d.dx }, 0.0],
                    Some(false) => [0.0, d.dy.max(0.0)],
                    None => [0.0; 2],
                };
            }
            Phase::Up => {
                let [x, y] = std::mem::take(&mut self.swipe);
                if d.cancelled() {
                    return 0;
                }
                if d.dx.abs() < 8.0 && d.dy.abs() < 8.0 {
                    if d.clicks == 2 {
                        self.chrome = true;
                        let about = [d.x - frame.stage[0] / 2.0, d.y - frame.stage[1] / 2.0];
                        let zoom = if self.zoom > 1.0 { 1.0 } else { DETAIL_ZOOM };
                        self.zoom_to(zoom, about, frame);
                    } else {
                        self.chrome = !self.chrome;
                    }
                    return 0;
                }
                if self.zoom > 1.0 {
                    return 0;
                }
                let [vx, vy] = d.velocity();
                let far = frame.stage[0] * 0.2;
                if x < -far || (x < 0.0 && vx < -500.0) {
                    return 1;
                }
                if x > far || (x > 0.0 && vx > 500.0) {
                    return -1;
                }
                if y > 120.0 || (y > 0.0 && vy > 800.0) {
                    return isize::MIN;
                }
            }
        }
        0
    }
}

impl App {
    pub fn show_picture(&mut self, at: usize, tx: &mut Tx) {
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        if at >= viewer.items.len() || at == viewer.at {
            return;
        }
        viewer.at = at;
        viewer.zoom = 1.0;
        viewer.pan = [0.0; 2];
        tx.announce(
            format!(
                "Picture {} of {}: {}",
                at + 1,
                viewer.items.len(),
                viewer.items[at].title
            ),
            LiveRegion::Polite,
        );
    }

    fn step_picture(&mut self, by: isize, tx: &mut Tx) {
        let Some(at) = self.viewer.as_ref().map(|v| v.at) else {
            return;
        };
        if let Some(next) = at.checked_add_signed(by) {
            self.show_picture(next, tx);
        }
    }
}

fn site(url: &str) -> String {
    let host = url.split("//").nth(1).unwrap_or(url);
    let host = host.split('/').next().unwrap_or(host);
    host.trim_start_matches("www.").to_string()
}

fn share(app: &mut App, url: String, tx: &mut Tx) {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        if let Err(err) = crate::tools::share_text(&url, None) {
            app.say(err, tx);
        }
    } else {
        tx.copy(url);
        app.say("Copied link", tx);
    }
}

fn natural(app: &App, picture: &Picture) -> (Option<rune::Image>, [f32; 2]) {
    let key = format!("view-{}-{}", picture.id, picture.page_url);
    let image = app.picture(&key, &picture.bytes);
    let size = image
        .as_ref()
        .and_then(|i| i.size())
        .map_or([4.0, 3.0], |[w, h]| [w.max(1) as f32, h.max(1) as f32]);
    (image.filter(|i| i.size().is_some()), size)
}

fn fit(size: [f32; 2], stage: [f32; 2]) -> [f32; 2] {
    let k = (stage[0] / size[0]).min(stage[1] / size[1]);
    [size[0] * k, size[1] * k]
}

pub fn view(
    app: &App,
    pal: &Pal,
    kit: &Kit,
    window: [f32; 2],
    [top, right, bottom, left]: [f32; 4],
) -> Option<El> {
    let viewer = app.viewer.as_ref()?;
    let picture = viewer.items.get(viewer.at)?;
    let count = viewer.items.len();
    let at = viewer.at;
    let width = (window[0] - left - right).max(1.0);
    let height = (window[1] - top - bottom).max(1.0);
    let thumbs = count > 1 && height >= 480.0;
    let foot = 52.0 + BAR + if thumbs { THUMB + 12.0 } else { 0.0 };
    let stage = [width, (height - BAR - foot).max(80.0)];
    let frame = Frame {
        stage,
        fitted: fit(natural(app, picture).1, stage),
    };
    let zoomed = viewer.zoom > 1.0;
    let title = picture.title.clone();
    let url = picture.page_url.clone();

    let mut slides = el()
        .key("viewer-stage")
        .absolute(left, top + BAR)
        .size(stage[0], stage[1])
        .clip_rounded(0.0)
        .role("img")
        .label(format!("Picture {} of {count}: {title}", at + 1))
        .a11y_action("next", "Next picture", |app: &mut App, tx| {
            app.step_picture(1, tx)
        })
        .a11y_action("previous", "Previous picture", |app: &mut App, tx| {
            app.step_picture(-1, tx)
        })
        .a11y_action("zoom", "Zoom in or out", move |app: &mut App, _| {
            if let Some(v) = &mut app.viewer {
                let zoom = if v.zoom > 1.0 { 1.0 } else { DETAIL_ZOOM };
                v.zoom_to(zoom, [0.0; 2], frame);
            }
        })
        .on_drag(move |app: &mut App, d: &mut Drag, tx: &mut Tx| {
            let Some(v) = app.viewer.as_mut() else {
                return;
            };
            let by = v.drag(d, frame);
            if d.phase == Phase::Up {
                tx.animated();
                match by {
                    0 => {}
                    isize::MIN => app.viewer = None,
                    by => app.step_picture(by, tx),
                }
            }
        })
        .on_magnify(move |app: &mut App, e, tx: &mut Tx| {
            if let Some(v) = &mut app.viewer {
                let about = [e.x - frame.stage[0] / 2.0, e.y - frame.stage[1] / 2.0];
                v.zoom_to(v.zoom * (1.0 + e.delta), about, frame);
                v.swipe = [0.0; 2];
                tx.instant();
            }
            true
        })
        .on_wheel(move |app: &mut App, e, tx: &mut Tx| {
            if let Some(v) = &mut app.viewer {
                v.pan = frame.clamp([v.pan[0] + e.dx, v.pan[1] + e.dy], v.zoom);
                tx.instant();
            }
            true
        });
    for index in at.saturating_sub(1)..(at + 2).min(count) {
        let item = &viewer.items[index];
        let (image, size) = natural(app, item);
        let fitted = fit(size, stage);
        let (zoom, pan) = if index == at {
            (viewer.zoom, viewer.pan)
        } else {
            (1.0, [0.0; 2])
        };
        let [w, h] = [fitted[0] * zoom, fitted[1] * zoom];
        let content = match image {
            Some(image) => el().pixels(image.pixels()),
            None => Skeleton::new().width(w).height(h).build(kit),
        };
        let place = (index as f32 - at as f32) * stage[0];
        slides = slides.child(
            el().key(format!("slide-{index}"))
                .absolute(place + viewer.swipe[0], viewer.swipe[1])
                .size(stage[0], stage[1])
                .child(
                    content
                        .absolute((stage[0] - w) / 2.0 + pan[0], (stage[1] - h) / 2.0 + pan[1])
                        .size(w, h),
                ),
        );
    }

    let fade = 1.0 - (viewer.swipe[1] / 400.0).min(0.6);
    let mut screen = col()
        .key("viewer")
        .role("dialog")
        .label("Picture viewer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(pal.bg.alpha(fade))
        .focusable(true)
        .no_focus_ring()
        .modal_tx(false, |app: &mut App, _: &mut Tx| app.viewer = None)
        .on_key(move |app: &mut App, event: &KeyEvent, tx: &mut Tx| {
            let zoom = app.viewer.as_ref().map_or(1.0, |v| v.zoom);
            let to = match &event.key {
                Key::Left => {
                    app.step_picture(-1, tx);
                    return true;
                }
                Key::Right => {
                    app.step_picture(1, tx);
                    return true;
                }
                Key::Text(t) if t == "+" || t == "=" => zoom * 1.4,
                Key::Text(t) if t == "-" => zoom / 1.4,
                Key::Text(t) if t == "0" => 1.0,
                _ => return false,
            };
            if let Some(v) = &mut app.viewer {
                v.zoom_to(to, [0.0; 2], frame);
            }
            true
        })
        .child(slides);

    if !viewer.chrome {
        return Some(screen);
    }

    let page = url.clone();
    let mut header = row()
        .absolute(left + 8.0, top)
        .size(width - 16.0, BAR)
        .center_y()
        .gap(4.0)
        .child(
            icon_button(pal, "view-close", &icons::CLOSE, "Close")
                .on_press(|app: &mut App| app.viewer = None),
        )
        .child(row().grow(1.0).center().child(label(
            if count > 1 { format!("{} of {count}", at + 1) } else { String::new() },
            13.0,
            pal.secondary,
        )));
    if let Some(id) = viewer.paper.clone() {
        let shown = picture.id.clone();
        header = header.child(
            icon_button(pal, "view-save", &icons::SAVE, "Save a copy")
                .on_press(move |app: &mut App, tx: &mut Tx| app.save_copy(&id, &shown, tx)),
        );
    }
    if !url.is_empty() {
        header = header
            .child(
                icon_button(pal, "view-page", &icons::WEB, "Open the source page").on_press(
                    move |app: &mut App, tx: &mut Tx| {
                        app.card_action(GenUiAction::OpenUrl(page.clone()), tx)
                    },
                ),
            )
            .child(
                icon_button(pal, "view-share", &icons::SHARE, "Share link")
                    .on_press(move |app: &mut App, tx: &mut Tx| share(app, url.clone(), tx)),
            );
    }
    screen = screen.child(header);

    let mut footer = col()
        .absolute(left + 16.0, top + height - foot)
        .size(width - 32.0, foot)
        .gap(6.0)
        .child(
            col()
                .w_full()
                .h(40.0)
                .gap(2.0)
                .child(strong(title.clone(), 13.5, pal.text).w_full().truncate())
                .child(
                    label(if viewer.place.is_empty() { site(&picture.page_url) } else { viewer.place.into() }, 12.0, pal.muted)
                        .w_full()
                        .truncate(),
                ),
        );
    if thumbs {
        let shown = ((width - 32.0) / (THUMB + 8.0)).floor().max(1.0) as usize;
        let start = at
            .saturating_sub(shown / 2)
            .min(count.saturating_sub(shown));
        let mut strip = row().w_full().h(THUMB).gap(8.0).center();
        for index in start..(start + shown).min(count) {
            let (image, size) = natural(app, &viewer.items[index]);
            let k = (THUMB / size[0]).max(THUMB / size[1]);
            let [w, h] = [size[0] * k, size[1] * k];
            let mut thumb = el()
                .key(format!("thumb-{index}"))
                .role("button")
                .label(format!("Picture {}", index + 1))
                .a11y_selected(index == at)
                .focusable(true)
                .size(THUMB, THUMB)
                .shrink()
                .clip_rounded(10.0)
                .fill(pal.raised)
                .opacity(if index == at { 1.0 } else { 0.45 })
                .press_scale(0.94)
                .on_press(move |app: &mut App, tx: &mut Tx| app.show_picture(index, tx));
            if let Some(image) = image {
                thumb = thumb.child(
                    el().pixels(image.pixels())
                        .absolute((THUMB - w) / 2.0, (THUMB - h) / 2.0)
                        .size(w, h),
                );
            }
            if index == at {
                thumb = thumb.border(2.0, pal.accent);
            }
            strip = strip.child(thumb);
        }
        footer = footer.child(strip);
    }

    let mut actions = row().w_full().h(44.0).center().gap(8.0);
    if count > 1 {
        actions = actions.child(
            icon_button(pal, "view-previous", &icons::BACK, "Previous picture")
                .size(44.0, 44.0)
                .opacity(if at == 0 { 0.3 } else { 1.0 })
                .on_press(|app: &mut App, tx: &mut Tx| app.step_picture(-1, tx)),
        );
    }
    let question = format!("Tell me more about this: {title}");
    if viewer.place.is_empty() {
        actions = actions.child(pill(pal, "view-ask", "Ask about this", false).on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.viewer = None;
                app.card_action(GenUiAction::SendPrompt(question.clone()), tx);
            },
        ));
    }
    if zoomed {
        actions = actions.child(
            pill(pal, "view-fit", "Fit", false).on_press(|app: &mut App| {
                if let Some(v) = &mut app.viewer {
                    v.zoom = 1.0;
                    v.pan = [0.0; 2];
                }
            }),
        );
    }
    if count > 1 {
        actions = actions.child(
            icon_button(pal, "view-next", &icons::NEXT, "Next picture")
                .size(44.0, 44.0)
                .opacity(if at + 1 == count { 0.3 } else { 1.0 })
                .on_press(|app: &mut App, tx: &mut Tx| app.step_picture(1, tx)),
        );
    }
    Some(screen.child(footer.child(actions)))
}
