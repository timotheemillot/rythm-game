//! Sortie WASAPI, la voie audio native de Windows, au plus petit tampon accepté par la carte.

use super::Engine;
use wasapi::*;

type Result<T> = std::result::Result<T, String>;

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Demande à Windows de traiter ce fil comme de l'audio professionnel.
fn pro_audio_priority() {
    #[link(name = "avrt")]
    extern "system" {
        fn AvSetMmThreadCharacteristicsW(task: *const u16, index: *mut u32) -> *mut core::ffi::c_void;
    }
    let name: Vec<u16> = "Pro Audio\0".encode_utf16().collect();
    let mut index = 0;
    unsafe { AvSetMmThreadCharacteristicsW(name.as_ptr(), &mut index) };
}

/// Joue jusqu'à une demande de réouverture (`Ok`) ou une erreur, par exemple un casque débranché.
pub fn run(engine: &mut Engine, exclusive: bool) -> Result<()> {
    let _ = windows_core::init_mta();
    pro_audio_priority();
    let device = DeviceEnumerator::new().map_err(text)?.get_default_device(Direction::Render).map_err(text)?;
    let mut client = device.get_iaudioclient().map_err(text)?;
    let format = if exclusive { open_exclusive(&mut client)? } else { open_shared(&device, &mut client)? };

    let rate = format.get_samplespersec() as f64;
    let event = client.set_get_eventhandle().map_err(text)?;
    let render = client.get_audiorenderclient().map_err(text)?;
    let clock = client.get_audioclock().map_err(text)?;
    let buffer = client.get_buffer_size().map_err(text)?;
    let name = device.get_friendlyname().unwrap_or_default();
    let label = if exclusive { "WASAPI exclusif" } else { "WASAPI partagé" };
    engine.open(rate, format!("{name}, {label}, {:.0} kHz, tampon {:.1} ms", rate / 1000.0, buffer as f64 * 1000.0 / rate));

    let mut mix = vec![0.0f32; buffer as usize * 2];
    let mut bytes = vec![0u8; buffer as usize * format.get_blockalign() as usize];
    let mut fill = |engine: &mut Engine| -> Result<()> {
        let frames = client.get_available_space_in_frames().map_err(text)? as usize;
        if frames > 0 {
            engine.render(&mut mix[..frames * 2]);
            let out = &mut bytes[..frames * format.get_blockalign() as usize];
            encode(&mix[..frames * 2], out, &format);
            render.write_to_device(out, None).map_err(text)?;
        }
        Ok(())
    };
    fill(engine)?;
    client.start_stream().map_err(text)?;
    let frequency = clock.get_frequency().map_err(text)?.max(1) as f64;
    let mut last_position = 0;
    while !engine.should_close() {
        if event.wait_for_event(500).is_err() {
            return Err("la carte son ne répond plus".into());
        }
        if !exclusive && client.get_current_padding().map_err(text)? == 0 {
            engine.underrun();
        }
        fill(engine)?;
        let (position, at) = clock.get_position().map_err(text)?;
        // Tant que la position est nulle, le son n'est pas encore sorti : le relevé ne vaut rien.
        if position != last_position {
            last_position = position;
            engine.report(at as i64 * 100, position as f64 / frequency);
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

fn open_shared(device: &Device, client: &mut AudioClient) -> Result<WaveFormat> {
    let format = client.get_mixformat().map_err(text)?;
    // Windows 10 et plus : période réduite, souvent 3 ms au lieu de 10.
    if let Ok(p) = client.get_shared_mode_engine_period(&format) {
        if client.initialize_shared_audio_stream(&format, TimingMode::Events, p.min).is_ok() {
            return Ok(format);
        }
        *client = device.get_iaudioclient().map_err(text)?;
    }
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
    let format = WaveFormat::new(32, 32, SampleType::Float, format.get_samplespersec() as usize, 2, None);
    client.initialize_client(&format, Direction::Render, mode, None).map_err(text)?;
    Ok(format)
}

fn open_exclusive(client: &mut AudioClient) -> Result<WaveFormat> {
    let (_, min_period) = client.get_device_period().map_err(text)?;
    for rate in [48_000, 44_100] {
        for (store, valid, kind) in
            [(32, 32, SampleType::Float), (32, 24, SampleType::Int), (24, 24, SampleType::Int), (32, 32, SampleType::Int), (16, 16, SampleType::Int)]
        {
            let wanted = WaveFormat::new(store, valid, kind, rate, 2, None);
            let Ok(format) = client.is_supported_exclusive_with_quirks(&wanted) else { continue };
            // 3 ms au moins : en dessous, beaucoup de cartes craquent.
            let period = client.calculate_aligned_period_near(min_period.max(30_000), Some(128), &format).map_err(text)?;
            client
                .initialize_client(&format, Direction::Render, StreamMode::EventsExclusive { period_hns: period }, None)
                .map_err(text)?;
            return Ok(format);
        }
    }
    Err("aucun format compatible avec le mode exclusif".into())
}

/// Convertit la stéréo flottante au format de la carte ; les canaux en plus restent muets.
fn encode(mix: &[f32], out: &mut [u8], format: &WaveFormat) {
    let channels = format.get_nchannels() as usize;
    let size = format.get_bitspersample() as usize / 8;
    let float = matches!(format.get_subformat(), Ok(SampleType::Float));
    out.fill(0);
    for (frame, lr) in out.chunks_exact_mut(channels * size).zip(mix.chunks_exact(2)) {
        for (slot, &v) in frame.chunks_exact_mut(size).zip(if channels == 1 { &lr[..1] } else { lr }) {
            if float {
                slot.copy_from_slice(&v.to_le_bytes());
            } else {
                // Les entiers sont cadrés à gauche : on garde les octets de poids fort.
                let i = (v as f64 * 2_147_483_392.0) as i32;
                slot.copy_from_slice(&i.to_le_bytes()[4 - size..]);
            }
        }
    }
}
