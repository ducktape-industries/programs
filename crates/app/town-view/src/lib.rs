use serde::{Deserialize, Serialize};
use std::sync::Arc;
use view::prelude::*;

mod movement;
use movement::{Direction, FOOT_LINE, HERO_SIZE, Hero, WORLD_HEIGHT, WORLD_WIDTH, camera_axis};

const WALK_KEYS: [&str; 16] = [
    "left",
    "right",
    "up",
    "down",
    "a",
    "d",
    "w",
    "s",
    "shift-left",
    "shift-right",
    "shift-up",
    "shift-down",
    "shift-a",
    "shift-d",
    "shift-w",
    "shift-s",
];

struct Pictures {
    grass: Arc<Image>,
    hero: [[Arc<Image>; 4]; 4],
}

fn picture(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
}

impl Default for Pictures {
    fn default() -> Self {
        Self {
            grass: picture(include_bytes!("../assets/grass-world.png")),
            hero: [
                [
                    picture(include_bytes!("../assets/hero-down-0.png")),
                    picture(include_bytes!("../assets/hero-down-1.png")),
                    picture(include_bytes!("../assets/hero-down-2.png")),
                    picture(include_bytes!("../assets/hero-down-3.png")),
                ],
                [
                    picture(include_bytes!("../assets/hero-left-0.png")),
                    picture(include_bytes!("../assets/hero-left-1.png")),
                    picture(include_bytes!("../assets/hero-left-2.png")),
                    picture(include_bytes!("../assets/hero-left-3.png")),
                ],
                [
                    picture(include_bytes!("../assets/hero-right-0.png")),
                    picture(include_bytes!("../assets/hero-right-1.png")),
                    picture(include_bytes!("../assets/hero-right-2.png")),
                    picture(include_bytes!("../assets/hero-right-3.png")),
                ],
                [
                    picture(include_bytes!("../assets/hero-up-0.png")),
                    picture(include_bytes!("../assets/hero-up-1.png")),
                    picture(include_bytes!("../assets/hero-up-2.png")),
                    picture(include_bytes!("../assets/hero-up-3.png")),
                ],
            ],
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Town {
    hero: Hero,
    #[serde(skip)]
    pictures: Pictures,
}

impl View for Town {
    const NAME: &'static str = "Town";
    const DESCRIPTION: &'static str = "An empty field and one character. Walk with arrows or WASD.";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(320.);

    fn attach(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.hero.normalize();
    }
}

impl Town {
    fn step(&mut self, direction: Direction, cx: &mut Context<Self>) {
        if self.hero.step(direction) {
            cx.notify();
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if window.touch() {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let shortcut = modifiers.control || modifiers.alt || modifiers.platform;
        if shortcut {
            return;
        }
        if let Some(direction) = Direction::from_key(&event.keystroke.key) {
            self.step(direction, cx);
        }
    }
}

impl Render for Town {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.touch() {
            let theme = *cx.global::<Theme>();
            return div()
                .id("town-desktop-only")
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p(design::space::XL)
                .bg(theme.background)
                .text_color(theme.foreground)
                .text_size(design::text::BODY)
                .child("Desktop only · 데스크톱 전용")
                .into_any_element();
        }
        let viewport = window.viewport_size();
        let camera_x = camera_axis(f32::from(viewport.width), WORLD_WIDTH, self.hero.x);
        let camera_y = camera_axis(f32::from(viewport.height), WORLD_HEIGHT, self.hero.y);
        let mut ground = div()
            .id("town-world")
            .absolute()
            .left(px(-camera_x))
            .top(px(-camera_y))
            .w(px(WORLD_WIDTH))
            .h(px(WORLD_HEIGHT))
            .overflow_hidden()
            .child(
                img(self.pictures.grass.clone())
                    .id("town-ground")
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(WORLD_WIDTH))
                    .h(px(WORLD_HEIGHT)),
            );
        let frame = self.pictures.hero[self.hero.direction.index()][self.hero.frame].clone();
        ground = ground.child(
            img(frame)
                .id("town-hero")
                .role(Role::Image)
                .aria_label("Your character")
                .absolute()
                .left(px((self.hero.x - HERO_SIZE / 2.).round()))
                .top(px((self.hero.y - HERO_SIZE * FOOT_LINE).round()))
                .size(px(HERO_SIZE)),
        );
        let scene = div()
            .id("town-scene")
            .role(Role::Group)
            .relative()
            .size_full()
            .overflow_hidden()
            .focusable()
            .tab_stop(true)
            .aria_label("Town. Arrow keys or WASD walk. Click the field to use the keyboard.")
            .consumes_keys(WALK_KEYS)
            .on_key_down(cx.listener(Self::key_down))
            .on_click(|_, window, _| window.focus("town-scene"))
            .child(ground);
        div()
            .id("town")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x1d2a14))
            .child(scene)
            .into_any_element()
    }
}

export_view!(Town);

#[cfg(test)]
mod tests;
