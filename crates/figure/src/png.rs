//! PNG в оттенках серого. Плотность записана в файл: Word вставляет рисунок в
//! натуральную величину.

use miniz_oxide::deflate::compress_to_vec_zlib;

use crate::raster::Bitmap;

fn checksum(parts: [&[u8]; 2]) -> u32 {
    let mut sum = u32::MAX;
    for byte in parts.into_iter().flatten() {
        sum ^= u32::from(*byte);
        for _ in 0..8 {
            sum = if sum & 1 == 1 { sum >> 1 ^ 0xEDB8_8320 } else { sum >> 1 };
        }
    }
    !sum
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    // Рисунок не больше 500 мм: длина помещается в четыре байта
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(data);
    out.extend_from_slice(&checksum([name, data]).to_be_bytes());
}

/// `scale` — точек в миллиметре.
pub(crate) fn write(Bitmap { width, height, pixels }: &Bitmap, scale: f64) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1A\n".to_vec();
    let size = |n: usize| (n as u32).to_be_bytes();
    // Восемь бит, серый, без чередования строк
    chunk(&mut out, b"IHDR", &[&size(*width)[..], &size(*height), &[8, 0, 0, 0, 0]].concat());
    let density = ((scale * 1000.0).round() as u32).to_be_bytes();
    chunk(&mut out, b"pHYs", &[&density[..], &density, &[1]].concat());
    // Перед строкой — номер фильтра: без фильтра
    let rows: Vec<u8> = pixels.chunks(*width).flat_map(|row| [&[0], row].concat()).collect();
    chunk(&mut out, b"IDAT", &compress_to_vec_zlib(&rows, 6));
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_a_png() {
        // Известная сумма пустого IEND
        assert_eq!(checksum([b"IEND", b""]), 0xAE42_6082);
        let picture = Bitmap { width: 2, height: 2, pixels: vec![0, 255, 128, 7] };
        let file = write(&picture, 300.0 / 25.4);
        assert_eq!(file[16..29], [0, 0, 0, 2, 0, 0, 0, 2, 8, 0, 0, 0, 0]);
        // 300 точек на дюйм — 11811 на метр
        assert_eq!(file[41..50], [0, 0, 0x2E, 0x23, 0, 0, 0x2E, 0x23, 1]);
        let from = file.windows(4).position(|w| w == b"IDAT").unwrap() + 4;
        let rows =
            miniz_oxide::inflate::decompress_to_vec_zlib(&file[from..file.len() - 16]).unwrap();
        assert_eq!(rows, [0, 0, 255, 0, 128, 7]);
    }
}
