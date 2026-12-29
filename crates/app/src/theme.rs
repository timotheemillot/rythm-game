//! Couleurs du jeu : la laque d'un piano, l'ivoire, le laiton et le feutre rouge posé sur le clavier.

use crate::gfx::Color;
use rythm_core::{judge::Tier, song::Hand};

pub const LACQUER: Color = Color::hex(0x141116);
pub const PANEL: Color = Color::hex(0x1F1B22);
pub const PANEL_HI: Color = Color::hex(0x322B36);
pub const LINE: Color = Color::hex(0x3B343F);
pub const IVORY: Color = Color::hex(0xF3EDE0);
pub const MUTED: Color = Color::hex(0xA79FA9);
pub const BRASS: Color = Color::hex(0xE9B44C);
pub const STEEL: Color = Color::hex(0x63B3D1);
pub const FELT: Color = Color::hex(0xB4232F);
pub const ALERT: Color = Color::hex(0xFF6B6B);
pub const EBONY: Color = Color::hex(0x1B171D);

pub fn hand(h: Hand) -> Color {
    match h {
        Hand::Right => BRASS,
        Hand::Left => STEEL,
    }
}

pub fn tier(t: Tier) -> Color {
    match t {
        Tier::Exact => IVORY,
        Tier::Perfect => BRASS,
        Tier::Good => Color::hex(0x7CCB8F),
        Tier::Fair => Color::hex(0x8FA3C7),
        Tier::Miss => ALERT,
    }
}
