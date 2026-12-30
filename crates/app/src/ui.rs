//! Boutons et zones cliquables. L'interface est redessinée à chaque image : chaque zone est déclarée
//! au moment où on la dessine, et le clic suivant s'y réfère.

use crate::{
    gfx::{Align, Canvas, Face},
    store::View,
    theme,
};

/// Ce que déclenche un clic.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Song(usize),
    Chart(usize),
    Play,
    Demo,
    Import,
    OpenSettings,
    Quit,
    Back,
    Restart,
    Pause,
    View(View),
    Resume,
    FixOffset,
    ResetSettings,
    /// Change le réglage d'un cran.
    Step(usize, i32),
    /// Glissière d'un réglage.
    Slider(usize),
}

pub type Rect = [f32; 4];

fn inside(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

#[derive(Default)]
pub struct Ui {
    pub mouse: (f32, f32),
    /// Glissière en cours de déplacement.
    pub drag: Option<(usize, Rect)>,
    zones: Vec<(Rect, Action)>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    /// L'action principale de l'écran.
    Main,
    Normal,
}

impl Ui {
    pub fn begin(&mut self) {
        self.zones.clear();
    }

    /// Déclare une zone cliquable et dit si la souris est dessus.
    pub fn zone(&mut self, rect: Rect, action: Action) -> bool {
        self.zones.push((rect, action));
        self.drag.is_none() && inside(rect, self.mouse)
    }

    /// Zone sous la souris. La dernière déclarée est au-dessus.
    pub fn under_mouse(&self) -> Option<(Rect, Action)> {
        self.zones.iter().rev().find(|z| inside(z.0, self.mouse)).copied()
    }

    pub fn button(&mut self, c: &mut Canvas, rect: Rect, label: &str, style: Style, action: Action) {
        let s = c.height / 1080.0;
        let hover = self.zone(rect, action);
        let [x, y, w, h] = rect;
        let (fill, ink) = match (style, hover) {
            (Style::Main, false) => (theme::BRASS, theme::EBONY),
            (Style::Main, true) => (theme::BRASS.mix(theme::IVORY, 0.35), theme::EBONY),
            (Style::Normal, false) => (theme::PANEL_HI, theme::IVORY),
            (Style::Normal, true) => (theme::PANEL_HI.mix(theme::IVORY, 0.18), theme::IVORY),
        };
        c.rect(x, y, w, h, 8.0 * s, fill);
        // Un symbole seul (+, −, ‹, ›) doit remplir son petit bouton.
        let symbol = label.chars().count() == 1;
        let size = if symbol { h * 0.85 } else { (h * 0.42).min(30.0 * s) };
        c.text(x + w / 2.0, y + h / 2.0 + size * 0.35, size, Face::Bold, Align::Center, ink, label);
    }

    /// Largeur confortable pour un bouton de hauteur `h`.
    pub fn width(c: &mut Canvas, h: f32, label: &str) -> f32 {
        let s = c.height / 1080.0;
        c.measure(Face::Bold, (h * 0.42).min(30.0 * s), label) + h * 1.1
    }
}

/// Position de la souris sur une glissière, de 0 à 1.
pub fn along(rect: Rect, x: f32) -> f32 {
    ((x - rect[0]) / rect[2]).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zone_drawn_last_gets_the_click() {
        let mut ui = Ui { mouse: (15.0, 15.0), ..Default::default() };
        ui.zone([0.0, 0.0, 100.0, 100.0], Action::Chart(0));
        assert!(ui.zone([10.0, 10.0, 10.0, 10.0], Action::Play));
        assert_eq!(ui.under_mouse().unwrap().1, Action::Play);
        ui.mouse = (50.0, 50.0);
        assert_eq!(ui.under_mouse().unwrap().1, Action::Chart(0));
        ui.mouse = (100.0, 50.0);
        assert!(ui.under_mouse().is_none());
    }
}
