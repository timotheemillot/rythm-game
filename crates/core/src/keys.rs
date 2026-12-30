//! Les touches du piano, par numéro de note MIDI (La0 = 21, Do8 = 108).

pub const LOWEST: u8 = 21;
pub const HIGHEST: u8 = 108;

const NAMES: [&str; 12] = ["Do", "Do#", "Ré", "Ré#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];

pub fn is_black(pitch: u8) -> bool {
    matches!(pitch % 12, 1 | 3 | 6 | 8 | 10)
}

/// Nom français avec l'octave de la norme MIDI (Do4 = do central).
pub fn name(pitch: u8) -> String {
    format!("{}{}", NAMES[(pitch % 12) as usize], pitch as i32 / 12 - 1)
}

/// Étendue affichée : seulement les touches jouées, élargie d'une touche si un bord tombe sur une noire.
pub fn display_range(low: u8, high: u8) -> (u8, u8) {
    (low - is_black(low) as u8, high + is_black(high) as u8)
}

/// Position horizontale d'une touche dans `range`, en largeurs de touche blanche : (gauche, largeur).
pub fn geometry(pitch: u8, range: (u8, u8)) -> (f32, f32) {
    let whites = |to: u8| (range.0..to).filter(|&p| !is_black(p)).count() as f32;
    if is_black(pitch) {
        const W: f32 = 0.58;
        // Les touches noires ne sont pas centrées entre les blanches sur un vrai clavier.
        let shift = match pitch % 12 {
            1 | 6 => -0.08,
            3 | 10 => 0.08,
            _ => 0.0,
        };
        (whites(pitch) - W / 2.0 + shift, W)
    } else {
        (whites(pitch), 1.0)
    }
}

pub fn white_count(range: (u8, u8)) -> usize {
    (range.0..=range.1).filter(|&p| !is_black(p)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_piano_has_52_white_keys() {
        assert_eq!(white_count((LOWEST, HIGHEST)), 52);
        assert_eq!(display_range(LOWEST, HIGHEST), (LOWEST, HIGHEST));
        assert_eq!(display_range(64, 71), (64, 71), "pas d'octave complétée");
        assert_eq!(display_range(61, 70), (60, 71));
        assert_eq!(name(60), "Do4");
        assert_eq!(name(21), "La0");
    }

    #[test]
    fn display_range_always_covers_the_notes() {
        for lo in LOWEST..=HIGHEST {
            for hi in lo..=HIGHEST {
                let (a, b) = display_range(lo, hi);
                assert!(a <= lo && b >= hi && a >= LOWEST && b <= HIGHEST);
                assert!(!is_black(a) && !is_black(b));
            }
        }
    }
}
