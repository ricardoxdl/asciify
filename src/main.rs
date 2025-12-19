use std::env;
use std::error::Error;
use std::io::{self, Cursor, Write};
use std::time::Duration;

use colored::{Colorize, control};
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, DynamicImage, Frame, ImageBuffer, load_from_memory};
use reqwest;
use std::thread;
use terminal_size::{Height, Width, terminal_size};

// Límite superior de velocidad: 60 FPS (1000ms / 60 ≈ 16ms)
const MAX_SPEED_DELAY: Duration = Duration::from_millis(16);
// Límite inferior de velocidad: 10 FPS (1000ms / 10 = 100ms)
const MIN_SPEED_DELAY: Duration = Duration::from_millis(100);
const SHORT_GIF_THRESHOLD: usize = 15;
// Duración mínima que queremos que tenga un ciclo de un GIF corto
const MIN_ANIMATION_DURATION: Duration = Duration::from_secs(2);
const RAMPA_ASCII: &str =
    " .'`^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$";

const SATURATION_FACTOR: f32 = 2.5;
const VALOR_GAMMA: f32 = 1.0;

fn main() -> Result<(), Box<dyn Error>> {
    control::set_virtual_terminal(true).unwrap();
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 {
        procesar_url(&args[1])?;
    } else {
        loop_interactivo()?;
    }
    Ok(())
}

fn determinar_tamano_bloque(imagen: &DynamicImage) -> (u32, u32) {
    let dimension_mayor = imagen.width().max(imagen.height());
    match dimension_mayor {
        0..=300 => (1, 2),
        301..=800 => (3, 6),
        801..=1920 => (6, 12),
        _ => (8, 16),
    }
}

fn mejorar_imagen(imagen: &DynamicImage) -> DynamicImage {
    let mut img_rgb = imagen.to_rgb8();
    for pixel in img_rgb.pixels_mut() {
        // 1. Convertimos el píxel de RGB a HSV
        let (h, mut s, mut v) = rgb_to_hsv(pixel[0], pixel[1], pixel[2]);

        // 2. Ajustamos la Saturación (S)
        s = (s * SATURATION_FACTOR).clamp(0.0, 1.0);

        // 3. Aplicamos la curva en S al brillo
        v = v.powf(1.0 / VALOR_GAMMA);

        // 4. Convertimos el píxel de vuelta a RGB
        let (r, g, b) = hsv_to_rgb(h, s, v);
        pixel[0] = r;
        pixel[1] = g;
        pixel[2] = b;
    }
    DynamicImage::ImageRgb8(img_rgb)
}

fn get_terminal_size_chars() -> (u32, u32) {
    if let Some((Width(w), Height(h))) = terminal_size() {
        (w as u32, h as u32)
    } else {
        (80, 24)
    }
}

fn loop_interactivo() -> Result<(), Box<dyn Error>> {
    println!("Modo interactivo. Introduce la URL de una imagen o escribe 'salir' para terminar.");
    loop {
        print!("> ");
        io::stdout().flush()?;

        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let url = input.trim();

        if url.is_empty() {
            continue;
        }
        if url.eq_ignore_ascii_case("salir") {
            println!("Programa finalizado.");
            break;
        }

        match procesar_url(url) {
            Ok(_) => println!("\n--- Procesamiento finalizado ---\n"),
            Err(e) => eprintln!("\nERROR: {}. Por favor, intenta con otra URL.\n", e),
        }
    }
    Ok(())
}

fn procesar_url(url: &str) -> Result<(), Box<dyn Error>> {
    println!("Descargando datos desde: {}", url.cyan());
    let bytes = reqwest::blocking::get(url)?.bytes()?.to_vec();

    let cursor = Cursor::new(&bytes);
    match GifDecoder::new(cursor) {
        Ok(decoder) => {
            let frames = decoder.into_frames().collect_frames()?;

            if frames.len() > 1 {
                println!("Detectado GIF animado.");
                procesar_gif(frames)?;
            } else {
                println!("Detectada imagen estática (GIF de un solo fotograma).");
                let imagen = load_from_memory(&bytes)?;
                procesar_imagen_estatica(imagen)?;
            }
        }
        Err(_) => {
            println!("Detectada imagen estática.");
            let imagen = load_from_memory(&bytes)?;
            procesar_imagen_estatica(imagen)?;
        }
    }

    Ok(())
}

fn procesar_imagen_estatica(mut imagen: DynamicImage) -> Result<(), Box<dyn Error>> {
    println!("Ajustando detalle en sombras...");
    imagen = mejorar_imagen(&imagen);

    let (terminal_ancho, terminal_alto) = get_terminal_size_chars();
    let (tamano_bloque_x, tamano_bloque_y) = determinar_tamano_bloque(&imagen);
    let ancho_maximo_pixeles = terminal_ancho * tamano_bloque_x;
    let alto_maximo_pixeles = terminal_alto * tamano_bloque_y;

    if imagen.width() > ancho_maximo_pixeles || imagen.height() > alto_maximo_pixeles {
        println!("Redimensionando imagen...");
        imagen = imagen.thumbnail(ancho_maximo_pixeles, alto_maximo_pixeles);
    }

    let imagen_rgb = imagen.to_rgb8();
    let arte_ascii_lineas = convertir_a_ascii_color(&imagen_rgb, tamano_bloque_x, tamano_bloque_y);

    print!("{}", arte_ascii_lineas.join("\n"));
    io::stdout().flush()?;
    Ok(())
}

fn procesar_gif(frames: Vec<Frame>) -> Result<(), Box<dyn Error>> {
    println!(
        "GIF cargado. {} fotogramas. Presiona Ctrl+C para salir de la animación.",
        frames.len()
    );
    thread::sleep(Duration::from_secs(2));

    let target_delay = if frames.len() < SHORT_GIF_THRESHOLD {
        MIN_ANIMATION_DURATION / (frames.len() as u32)
    } else {
        Duration::from_millis(33)
    };

    print!("\x1B[2J");
    loop {
        for frame in &frames {
            print!("\x1B[1;1H");

            let mut imagen_fotograma: DynamicImage = frame.buffer().clone().into();

            imagen_fotograma = mejorar_imagen(&imagen_fotograma);

            let (terminal_ancho, terminal_alto) = get_terminal_size_chars();
            let (tamano_bloque_x, tamano_bloque_y) = determinar_tamano_bloque(&imagen_fotograma);
            let ancho_maximo_pixeles = terminal_ancho * tamano_bloque_x;
            let alto_maximo_pixeles = terminal_alto * tamano_bloque_y;
            imagen_fotograma =
                imagen_fotograma.thumbnail(ancho_maximo_pixeles, alto_maximo_pixeles);

            let rgb_buffer = imagen_fotograma.to_rgb8();
            let arte_ascii_lineas =
                convertir_a_ascii_color(&rgb_buffer, tamano_bloque_x, tamano_bloque_y);
            let terminal_height =
                if let Some((_, terminal_size::Height(h))) = terminal_size::terminal_size() {
                    h as usize
                } else {
                    24
                };

            let lineas_a_mostrar = arte_ascii_lineas
                .iter()
                .take(terminal_height.saturating_sub(1));

            let output_string = lineas_a_mostrar
                .map(|s| s.as_str())
                .collect::<Vec<&str>>()
                .join("\n");
            print!("{}", output_string);
            io::stdout().flush()?;

            let delay_original: Duration = frame.delay().into();
            let effective_delay = delay_original.max(target_delay);
            let final_delay = effective_delay.clamp(MAX_SPEED_DELAY, MIN_SPEED_DELAY);
            thread::sleep(final_delay);
        }
    }
}

fn convertir_a_ascii_color(
    imagen: &ImageBuffer<image::Rgb<u8>, Vec<u8>>,
    tamano_bloque_x: u32,
    tamano_bloque_y: u32,
) -> Vec<String> {
    let rampa_ascii: Vec<char> = RAMPA_ASCII.chars().collect();
    let mut resultado_final = Vec::new();
    for y_bloque in (0..imagen.height()).step_by(tamano_bloque_y as usize) {
        let mut linea_actual = String::new();
        for x_bloque in (0..imagen.width()).step_by(tamano_bloque_x as usize) {
            let mut suma_brillo: u64 = 0;
            let mut suma_r: u64 = 0;
            let mut suma_g: u64 = 0;
            let mut suma_b: u64 = 0;
            let mut num_pixeles: u64 = 0;
            for y_offset in 0..tamano_bloque_y {
                for x_offset in 0..tamano_bloque_x {
                    let y = y_bloque + y_offset;
                    let x = x_bloque + x_offset;

                    if y < imagen.height() && x < imagen.width() {
                        let pixel = imagen.get_pixel(x, y);
                        let red = pixel[0];
                        let green = pixel[1];
                        let blue = pixel[2];
                        let brillo = ((0.299 * red as f64)
                            + (0.587 * green as f64)
                            + (0.114 * blue as f64)) as u64;
                        suma_r += red as u64;
                        suma_g += green as u64;
                        suma_b += blue as u64;
                        suma_brillo += brillo;
                        num_pixeles += 1;
                    }
                }
            }
            if num_pixeles > 0 {
                let brillo_promedio = suma_brillo / num_pixeles;
                let r_promedio = (suma_r as u64 / num_pixeles) as u8;
                let g_promedio = (suma_g as u64 / num_pixeles) as u8;
                let b_promedio = (suma_b as u64 / num_pixeles) as u8;
                let indice_rampa = (brillo_promedio * (rampa_ascii.len() as u64 - 1)) / 255;
                let caracter_ascii = rampa_ascii[indice_rampa as usize];
                let texto_color = format!(
                    "\x1B[38;2;{};{};{}m{}\x1B[0m",
                    r_promedio, g_promedio, b_promedio, caracter_ascii
                );
                linea_actual.push_str(&texto_color);
            }
        }
        resultado_final.push(linea_actual);
    }
    resultado_final
}

// Utilidades para conversión RGB <-> HSV
fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let r = r as f32 / 255.0;
    let g = g as f32 / 255.0;
    let b = b as f32 / 255.0;

    let max = r.max(g.max(b));
    let min = r.min(g.min(b));
    let delta = max - min;

    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };

    let s = if max == 0.0 { 0.0 } else { delta / max };
    let v = max;

    (if h < 0.0 { h + 360.0 } else { h }, s, v)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;

    let (r1, g1, b1) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        300..=359 => (c, 0.0, x),
        _ => (0.0, 0.0, 0.0),
    };

    (
        ((r1 + m) * 255.0).round() as u8,
        ((g1 + m) * 255.0).round() as u8,
        ((b1 + m) * 255.0).round() as u8,
    )
}
