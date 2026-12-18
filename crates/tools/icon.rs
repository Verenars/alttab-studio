//! Rebuild the macOS icon with `cargo app-icon`.
//!
//! All drawing is done in Rust. macOS supplies PNG encoding, downsampling
//! and ICNS packaging. None of these tools run in the application.

#![forbid(unsafe_code)]

use std::{env, fs, io, path::Path, process::Command};

type Color = [f32; 3];

fn rgb(value: u32) -> Color {
    let [_, r, g, b] = value.to_be_bytes();
    [r, g, b].map(f32::from)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

// Signed distance on a 1024-point canvas. A slightly higher exponent gives
// the outer tile a softer transition between straight edges and corners.
fn rounded(x: f32, y: f32, w: f32, h: f32, radius: f32, exponent: f32) -> f32 {
    let a = x.abs() - w * 0.5 + radius;
    let b = y.abs() - h * 0.5 + radius;
    if a <= 0.0 || b <= 0.0 {
        a.max(b) - radius
    } else {
        (a.powf(exponent) + b.powf(exponent)).powf(1.0 / exponent) - radius
    }
}

fn shadow(distance: f32, blur: f32) -> f32 {
    (-0.5 * (distance.max(0.0) / blur).powi(2)).exp()
}

fn window(color: Color, x: f32, y: f32, front: bool) -> Color {
    let frame = |y| rounded(x, y, 470.0, 362.0, 66.0, 2.25);
    let d = frame(y);
    if d > 0.0 {
        return mix(color, rgb(0x020820), 0.52 * shadow(frame(y - 15.0), 20.0));
    }

    let t = 0.5 + (x + 1.5 * y) / 1013.0;
    let mut surface = if front {
        if t < 0.5 {
            mix(rgb(0xb7fff0), rgb(0x5eead4), t * 2.0)
        } else {
            mix(rgb(0x5eead4), rgb(0x16b4b6), t * 2.0 - 1.0)
        }
    } else {
        mix(rgb(0xb49cff), rgb(0x4443d7), t * 1.35)
    };
    // Narrow specular edge, lit from the top left.
    surface = mix(surface, rgb(0xffffff), (1.0 - t) * (d + 4.0).max(0.0) * 0.2);
    if front {
        // Fold the lower arrowhead onto the upper one, then measure the
        // distance to its diagonal and the shaft. Both have round caps.
        let x = x - 4.0;
        let y = y.abs();
        let p = (0.5 * (110.0 - x + y)).clamp(0.0, 91.0);
        let head = (x - 110.0 + p).hypot(y - p);
        let shaft = (x - x.clamp(-110.0, 108.0)).hypot(y);
        if head.min(shaft) < 24.0 {
            return rgb(0x0b2037);
        }
    } else {
        if [-171.0, -130.0, -89.0]
            .iter()
            .any(|cx| (x - cx).hypot(y + 133.0) < 12.0)
        {
            return rgb(0xf1eeff);
        }
        if y > -87.0 {
            surface = mix(surface, rgb(0x34208a), 0.16);
        }
    }
    surface
}

fn pixel(x: f32, y: f32) -> [u8; 4] {
    let tile = |y| rounded(x - 512.0, y - 512.0, 824.0, 824.0, 224.0, 2.4);
    let d = tile(y);
    if d > 0.0 {
        return [0, 0, 0, (62.0 * shadow(tile(y - 18.0), 20.0)) as u8];
    }
    let t = (0.32 * x + 0.68 * y - 100.0) / 824.0;
    let ink = mix(rgb(0x35466e), rgb(0x060e21), t * 1.18);
    let rim = (1.0 - t) * (d + 5.0).max(0.0) * 0.095;
    let base = mix(ink, rgb(0xd8ebff), rim);
    let back = window(base, x - 441.0, y - 439.0, false);
    let front = window(back, x - 583.0, y - 580.0, true);
    let [r, g, b] = front.map(|value| value.round() as u8);
    [b, g, r, 255]
}

// Supersample once into a top-down, uncompressed 32-bit BGRA Targa image.
fn render() -> Vec<u8> {
    const SIZE: u16 = 2048;
    let mut bytes = Vec::with_capacity(18 + 4 * usize::from(SIZE).pow(2));
    bytes.extend_from_slice(&[0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    bytes.extend_from_slice(&SIZE.to_le_bytes());
    bytes.extend_from_slice(&SIZE.to_le_bytes());
    bytes.extend_from_slice(&[32, 0x28]);
    let coord = |v: u16| (f32::from(v) + 0.5) * 1024.0 / f32::from(SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            bytes.extend_from_slice(&pixel(coord(x), coord(y)));
        }
    }
    bytes
}

fn run(command: &mut Command) -> io::Result<()> {
    let result = command.output()?;
    if result.status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "{command:?} failed: {}",
        String::from_utf8_lossy(&result.stderr)
    )))
}

fn package(dir: &Path) -> io::Result<()> {
    let image = dir.join("master.tga");
    let icons = dir.join("AltTab.iconset");
    fs::create_dir(&icons)?;
    fs::write(&image, render())?;
    for size in [16, 32, 128, 256, 512] {
        for (scale, suffix) in [(1, ""), (2, "@2x")] {
            let pixels = (size * scale).to_string();
            let name = format!("icon_{size}x{size}{suffix}.png");
            run(Command::new("/usr/bin/sips")
                .args(["-s", "format", "png", "-z", &pixels, &pixels])
                .arg(&image)
                .arg("--out")
                .arg(icons.join(name)))?;
        }
    }
    fs::create_dir_all("assets")?;
    run(Command::new("/usr/bin/iconutil")
        .args(["-c", "icns", "-o", "assets/AltTab.icns"])
        .arg(icons))
}

fn main() -> io::Result<()> {
    env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))?;
    let dir = env::temp_dir().join(format!("alttab-icon-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let result = package(&dir);
    let cleanup = fs::remove_dir_all(dir);
    result.and(cleanup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margins_are_clear_and_shadow_is_translucent() {
        for (x, y) in [(0., 512.), (1024., 512.), (512., 0.), (512., 1024.)] {
            assert_eq!(pixel(x, y)[3], 0);
        }
        assert!((1..255).contains(&pixel(512., 935.)[3]));
    }

    #[test]
    fn arrow_is_opaque_dark_ink_in_bgra_order() {
        assert_eq!(pixel(583., 580.), [0x37, 0x20, 0x0b, 255]);
        assert!(pixel(583., 650.)[1] > 180);
    }
}
