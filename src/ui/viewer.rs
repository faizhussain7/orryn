use rune::{El, Tx, col, el, row};
use rune_kit::{Kit, Preview};

use super::theme::{Pal, icon_button, label};
use super::{App, icons};
use crate::genui::{GenUiAction, Picture};

const TITLE_H: f32 = 40.0;

pub struct Viewer {
    pub items: Vec<Picture>,
    pub at: usize,
}

impl App {
    pub fn step_picture(&mut self, by: isize) {
        if let Some(viewer) = &mut self.viewer {
            let count = viewer.items.len().max(1) as isize;
            viewer.at = (viewer.at as isize + by).rem_euclid(count) as usize;
            self.zoom.reset();
        }
    }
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
    let key = format!("view-{}-{}", viewer.at, picture.page_url);
    let image = app.picture(&key, &picture.bytes)?;
    let [w, h] = image.size().unwrap_or([4, 3]);
    let area = [window[0] - left - right, window[1] - top - bottom];
    let count = viewer.items.len();
    let url = picture.page_url.clone();
    let mut trailing = row().gap(4.0).center_y();
    if count > 1 {
        trailing = trailing.child(
            icon_button(pal, "view-next", &icons::NEXT, "Next picture")
                .on_press(|app: &mut App| app.step_picture(1)),
        );
    }
    trailing = trailing.child(
        icon_button(pal, "view-page", &icons::WEB, "Open the source page").on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.card_action(GenUiAction::OpenUrl(url.clone()), tx)
            },
        ),
    );
    let mut preview = Preview::new(
        |app: &mut App| &mut app.zoom,
        [w as f32, h as f32],
        el().key(key).pixels(image.pixels()),
    )
    .on_close(|app: &mut App, _| app.viewer = None)
    .trailing(trailing);
    if count > 1 {
        preview = preview.leading(
            icon_button(pal, "view-previous", &icons::BACK, "Previous picture")
                .on_press(|app: &mut App| app.step_picture(-1)),
        );
    }
    let caption = if count > 1 {
        format!("{} of {count} · {}", viewer.at + 1, picture.title)
    } else {
        picture.title.clone()
    };
    Some(
        col()
            .key("viewer")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(pal.bg)
            .on_press(|_: &mut App| {})
            .child(
                el().absolute(left, top)
                    .size(area[0], area[1])
                    .child(preview.build(&app.zoom, kit, area, false)),
            )
            .child(
                row()
                    .absolute(left + 16.0, top)
                    .size(area[0] - 32.0, TITLE_H)
                    .center()
                    .child(label(caption, 12.5, pal.secondary).truncate().min_w(0.0)),
            ),
    )
}
