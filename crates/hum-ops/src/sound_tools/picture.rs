//! A wave as an image.

use hum_song::Sample;
use sample_ops::Sound;

const WIDTH: usize = 1000;
/// Of each channel.
const HEIGHT: usize = 160;

/// Two waves over each other (one if it is mono), dark on light, with a line where each slice begins and the loop
/// shaded. As the bytes of a PNG file.
pub(super) fn wave(sound: &Sound, sample: &Sample) -> Result<Vec<u8>, String> {
    let frames = sound.frames().max(1);
    let channels = &sound.channels[..sound.channels.len().clamp(1, 2).min(sound.channels.len())];
    let height = HEIGHT * channels.len().max(1);
    let mut pixels = vec![[250u8, 250, 246]; WIDTH * height];
    let column = |frame: u64| ((frame as usize).min(frames) * WIDTH / frames).min(WIDTH - 1);
    if let Some(l) = sample.looping {
        for y in 0..height {
            pixels[y * WIDTH + column(l.start)..=y * WIDTH + column(l.end)].fill([214, 230, 245]);
        }
    }
    for (channel, top) in channels.iter().zip((0..).step_by(HEIGHT)) {
        let middle = top + HEIGHT / 2;
        pixels[middle * WIDTH..(middle + 1) * WIDTH].fill([190, 190, 185]);
        for x in 0..WIDTH {
            let from = (x * frames / WIDTH).min(channel.len());
            let to = ((x + 1) * frames / WIDTH).max(from + 1).min(channel.len());
            let (low, high) = channel[from.min(to)..to].iter().fold((0.0f32, 0.0f32), |(low, high), v| (low.min(*v), high.max(*v)));
            let y = |v: f32| (middle as f32 - v.clamp(-1.0, 1.0) * (HEIGHT / 2 - 2) as f32).round() as usize;
            (y(high)..=y(low)).for_each(|y| pixels[y * WIDTH + x] = [30, 34, 40]);
        }
    }
    for slice in &sample.slices {
        let x = column(*slice);
        (0..height).for_each(|y| pixels[y * WIDTH + x] = [216, 74, 40]);
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, WIDTH as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let written = encoder.write_header().and_then(|mut writer| writer.write_image_data(pixels.as_flattened()));
    written.map_err(|error| format!("The picture could not be made: {error}."))?;
    Ok(bytes)
}
