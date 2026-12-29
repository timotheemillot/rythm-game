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

/// Étendue affichée : l'étendue jouée, arrondie à des octaves entières de Do à Si,
/// avec deux octaves au moins, sans dépasser le piano.
pub fn display_range(low: u8, high: u8) -> (u8, u8) {
    let mut lo = low / 12 * 12;
    let mut hi = high / 12 * 12 + 11;
    if hi - lo < 23 {
        // On ajoute l'octave du côté où l'étendue est la plus proche du bord.
        if low - lo < hi - high && lo >= 36 {
            lo -= 12;
        } else {
            hi += 12;
        }
    }
    (lo.max(LOWEST), hi.min(HIGHEST))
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
