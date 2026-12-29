//! Lecture des messages MIDI bruts envoyés par un clavier.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEvent {
    On { pitch: u8, velocity: u8 },
    Off { pitch: u8 },
    /// Pédale forte (CC 64), de 0 à 127 : certains claviers envoient des valeurs intermédiaires.
    Sustain(u8),
}

/// Décode un message complet. Renvoie `None` pour tout ce que le jeu n'utilise pas.
///
/// Beaucoup de claviers, dont les Yamaha, signalent le relâchement par un « Note On » de vélocité 0.
pub fn parse(bytes: &[u8]) -> Option<KeyEvent> {
    let (&status, data) = bytes.split_first()?;
    let (&a, &b) = (data.first()?, data.get(1)?);
    if a > 127 || b > 127 {
        return None;
    }
    match status & 0xF0 {
        0x90 if b > 0 => Some(KeyEvent::On { pitch: a, velocity: b }),
        0x90 | 0x80 => Some(KeyEvent::Off { pitch: a }),
        0xB0 if a == 64 => Some(KeyEvent::Sustain(b)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_what_a_piano_sends() {
        assert_eq!(parse(&[0x90, 60, 80]), Some(KeyEvent::On { pitch: 60, velocity: 80 }));
        assert_eq!(parse(&[0x93, 60, 80]), Some(KeyEvent::On { pitch: 60, velocity: 80 }));
        assert_eq!(parse(&[0x90, 60, 0]), Some(KeyEvent::Off { pitch: 60 }));
        assert_eq!(parse(&[0x80, 60, 64]), Some(KeyEvent::Off { pitch: 60 }));
        assert_eq!(parse(&[0xB0, 64, 127]), Some(KeyEvent::Sustain(127)));
    }

    #[test]
    fn ignores_everything_else() {
        for m in [&[][..], &[0xFE], &[0xF8], &[0x90], &[0x90, 60], &[0x90, 200, 10], &[0xB0, 7, 100], &[0xE0, 0, 64]] {
            assert_eq!(parse(m), None);
        }
    }
}
