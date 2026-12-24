//! Reading WAV, Ogg Vorbis and FLAC, and writing WAV and FLAC everywhere and Ogg Vorbis off the web.

use std::io::Cursor;

use crate::Pcm;

/// The most a decoded sound may hold, in seconds, frames and channels.
const MAX_SECS: usize = 600;
const MAX_FRAMES: usize = 48_000 * MAX_SECS;
const MAX_CHANNELS: usize = 8;
/// The sample rates read: resampling a made-up one could ask for more memory than there is.
const RATES: std::ops::RangeInclusive<u32> = 1000..=384_000;

/// A WAV, Ogg Vorbis or FLAC file's samples.
pub fn decode(bytes: &[u8]) -> Result<Pcm, String> {
    let mut pcm = match bytes.get(..4) {
        Some(b"RIFF") => read_wav(bytes)?,
        Some(b"OggS") => read_ogg(bytes)?,
        Some(b"fLaC") => read_flac(bytes)?,
        _ => return Err("not a WAV, Ogg or FLAC sound".into()),
    };
    if pcm.is_empty() || pcm.rate == 0 {
        return Err("it holds no sound".into());
    }
    if !RATES.contains(&pcm.rate) {
        return Err(format!("a sample rate of {} Hz isn't read here", pcm.rate));
    }
    for c in pcm.chans.iter_mut() {
        c.truncate(pcm.rate as usize * MAX_SECS);
        for s in c.iter_mut().filter(|s| !s.is_finite()) {
            *s = 0.0;
        }
    }
    Ok(pcm)
}

fn read_wav(b: &[u8]) -> Result<Pcm, String> {
    if b.len() < 12 || &b[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (mut fmt, mut data) = (None, None);
    let mut at = 12;
    while at + 8 <= b.len() {
        let size = u32_at(at + 4) as usize;
        let body = at + 8;
        let end = body.saturating_add(size).min(b.len());
        match &b[at..at + 4] {
            b"fmt " if end - body >= 16 => {
                let mut format = u16_at(body);
                if format == 0xFFFE && end - body >= 26 {
                    format = u16_at(body + 24);
                }
                fmt = Some((
                    format,
                    u16_at(body + 2),
                    u32_at(body + 4),
                    u16_at(body + 14),
                ));
            }
            b"data" => data = Some(&b[body..end]),
            _ => {}
        }
        at = body.saturating_add(size + (size & 1));
    }
    let (format, channels, rate, bits) = fmt.ok_or("the WAV file has no format")?;
    let data = data.ok_or("the WAV file has no samples")?;
    let channels = channels as usize;
    if channels == 0 || channels > MAX_CHANNELS {
        return Err("the WAV file's format is damaged".into());
    }
    let width = (bits as usize).div_ceil(8);
    let read: fn(&[u8]) -> f32 = match (format, bits) {
        (1, 8) => |s| (s[0] as f32 - 128.0) / 128.0,
        (1, 16) => |s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
        (1, 24) => |s| (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
        (1, 32) => |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
        (3, 32) => |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
        _ => {
            return Err(format!(
                "a WAV file of {bits}-bit format {format} isn't read here"
            ));
        }
    };
    let frames = (data.len() / (width * channels)).min(MAX_FRAMES);
    let mut chans = vec![Vec::with_capacity(frames); channels];
    for f in 0..frames {
        for (c, chan) in chans.iter_mut().enumerate() {
            let i = (f * channels + c) * width;
            chan.push(read(&data[i..i + width]).clamp(-1.0, 1.0));
        }
    }
    Ok(Pcm { rate, chans })
}

fn read_ogg(b: &[u8]) -> Result<Pcm, String> {
    let mut r = lewton::inside_ogg::OggStreamReader::new(Cursor::new(b))
        .map_err(|e| format!("the Ogg file won't read: {e}"))?;
    let channels = r.ident_hdr.audio_channels as usize;
    let rate = r.ident_hdr.audio_sample_rate;
    if !(1..=MAX_CHANNELS).contains(&channels) {
        return Err(format!(
            "an Ogg file of {channels} channels isn't read here"
        ));
    }
    let mut chans: Vec<Vec<f32>> = vec![Vec::new(); channels];
    while let Some(packet) = r
        .read_dec_packet_generic::<Vec<Vec<f32>>>()
        .map_err(|e| format!("the Ogg file is damaged: {e}"))?
    {
        for (chan, got) in chans.iter_mut().zip(packet) {
            chan.extend(got);
        }
        if chans[0].len() > MAX_FRAMES {
            break;
        }
    }
    Ok(Pcm { rate, chans })
}

fn read_flac(b: &[u8]) -> Result<Pcm, String> {
    let mut r = claxon::FlacReader::new(Cursor::new(b))
        .map_err(|e| format!("the FLAC file won't read: {e}"))?;
    let info = r.streaminfo();
    let channels = info.channels as usize;
    let scale = (1u64 << (info.bits_per_sample - 1)) as f32;
    let mut chans: Vec<Vec<f32>> = vec![Vec::new(); channels];
    for (i, s) in r.samples().enumerate() {
        let s = s.map_err(|e| format!("the FLAC file is damaged: {e}"))?;
        chans[i % channels].push(s as f32 / scale);
        if i / channels >= MAX_FRAMES {
            break;
        }
    }
    let n = chans.iter().map(Vec::len).min().unwrap_or(0);
    chans.iter_mut().for_each(|c| c.truncate(n));
    Ok(Pcm {
        rate: info.sample_rate,
        chans,
    })
}

fn to_int(s: f32, bits: u32) -> i32 {
    let top = ((1i64 << (bits - 1)) - 1) as f32;
    (s.clamp(-1.0, 1.0) * top).round() as i32
}

/// A 16-bit WAV file.
pub fn wav(pcm: &Pcm) -> Vec<u8> {
    let channels = pcm.chans.len().max(1) as u16;
    let data_len = (pcm.len() * channels as usize * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend(b"RIFF");
    b.extend((36 + data_len).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(channels.to_le_bytes());
    b.extend(pcm.rate.to_le_bytes());
    b.extend((pcm.rate * channels as u32 * 2).to_le_bytes());
    b.extend((channels * 2).to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data_len.to_le_bytes());
    for i in 0..pcm.len() {
        for c in &pcm.chans {
            b.extend((to_int(c[i], 16) as i16).to_le_bytes());
        }
    }
    b
}

/// A 24-bit FLAC file: lossless, for a take kept to edit again.
pub fn flac(pcm: &Pcm) -> Result<Vec<u8>, String> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;
    let channels = pcm.chans.len();
    if channels == 0 || channels > 8 || pcm.is_empty() {
        return Err("there's no sound to keep".into());
    }
    let mut samples = Vec::with_capacity(pcm.len() * channels);
    for i in 0..pcm.len() {
        samples.extend(pcm.chans.iter().map(|c| to_int(c[i], 24)));
    }
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|(_, e)| format!("{e:?}"))?;
    let source =
        flacenc::source::MemSource::from_samples(&samples, channels, 24, pcm.rate as usize);
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size)
        .map_err(|e| format!("couldn't encode FLAC: {e:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream
        .write(&mut sink)
        .map_err(|e| format!("couldn't write FLAC: {e:?}"))?;
    Ok(sink.as_slice().to_vec())
}

/// An Ogg Vorbis file at `quality` from -0.1 to 1, the format the game ships; 0.4 is libvorbis's usual.
#[cfg(not(target_arch = "wasm32"))]
pub fn ogg(pcm: &Pcm, quality: f32) -> Result<Vec<u8>, String> {
    use std::num::{NonZeroU8, NonZeroU32};
    let rate = NonZeroU32::new(pcm.rate).ok_or("no sample rate")?;
    let channels = NonZeroU8::new(pcm.chans.len().min(255) as u8).ok_or("no channels")?;
    let mut out = Vec::new();
    let mut builder =
        vorbis_rs::VorbisEncoderBuilder::new_with_serial(rate, channels, &mut out, 0x4c48);
    builder.bitrate_management_strategy(vorbis_rs::VorbisBitrateManagementStrategy::QualityVbr {
        target_quality: quality.clamp(-0.1, 1.0),
    });
    let mut enc = builder.build().map_err(|e| e.to_string())?;
    for at in (0..pcm.len()).step_by(1024) {
        let end = (at + 1024).min(pcm.len());
        let block: Vec<&[f32]> = pcm.chans.iter().map(|c| &c[at..end]).collect();
        enc.encode_audio_block(&block).map_err(|e| e.to_string())?;
    }
    enc.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, secs: f32) -> Pcm {
        let n = (rate as f32 * secs) as usize;
        Pcm::mono(
            rate,
            (0..n)
                .map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
                .collect(),
        )
    }

    #[test]
    fn wav_and_flac_round_trip_their_samples() {
        let t = tone(44_100, 440.0, 0.3);
        let w = decode(&wav(&t)).unwrap();
        assert_eq!((w.rate, w.len()), (44_100, t.len()));
        assert!(
            w.chans[0]
                .iter()
                .zip(&t.chans[0])
                .all(|(a, b)| (a - b).abs() < 1e-4)
        );
        let f = decode(&flac(&t).unwrap()).unwrap();
        assert_eq!((f.rate, f.len()), (44_100, t.len()));
        assert!(
            f.chans[0]
                .iter()
                .zip(&t.chans[0])
                .all(|(a, b)| (a - b).abs() < 1e-6)
        );
    }

    #[test]
    fn a_stereo_flac_keeps_its_channels_apart() {
        let mut t = tone(48_000, 300.0, 0.1);
        t.chans.push(t.chans[0].iter().map(|s| -s).collect());
        let f = decode(&flac(&t).unwrap()).unwrap();
        assert_eq!(f.chans.len(), 2);
        assert!((f.chans[0][100] + f.chans[1][100]).abs() < 1e-6);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_ogg_written_here_reads_back_at_its_rate_and_length() {
        let t = tone(44_100, 440.0, 0.5);
        let o = decode(&ogg(&t, 0.4).unwrap()).unwrap();
        assert_eq!(o.rate, 44_100);
        assert!((o.len() as i64 - t.len() as i64).abs() < 64, "{}", o.len());
        assert!((crate::dominant_hz(&o) - 440.0).abs() < 3.0);
    }

    #[test]
    fn damaged_and_foreign_bytes_are_refused() {
        assert!(decode(b"hello").is_err());
        assert!(decode(b"RIFF\0\0\0\0WAVE").is_err());
        let mut w = wav(&tone(8000, 100.0, 0.1));
        w.truncate(40);
        assert!(decode(&w).is_err());
    }

    #[test]
    fn a_made_up_rate_is_refused_and_broken_samples_are_silent() {
        assert!(decode(&wav(&tone(1, 0.1, 100.0))).is_err());
        let mut w = wav(&tone(8000, 100.0, 0.1));
        w[20..22].copy_from_slice(&3u16.to_le_bytes());
        w[34..36].copy_from_slice(&32u16.to_le_bytes());
        w[44..48].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode(&w).unwrap().chans[0].iter().all(|s| s.is_finite()));
    }
}
