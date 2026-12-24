//! Обёртка сообщения одним куском памяти. Порядок байт — младший первым.
//!
//! | Что | Байт |
//! |---|---|
//! | длина описания, число столбцов, число файлов, 0 | 4 × u32 |
//! | длины столбцов в числах, длины файлов в байтах | u32 каждая |
//! | нули до границы 8 | 0…7 |
//! | столбцы f64, описание JSON, файлы | подряд |

use serde::Serialize;
use serde::de::DeserializeOwned;
use tay4_api::Envelope;

const HEAD: usize = 16;

fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
    let word = bytes.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes(word.try_into().ok()?)).ok()
}

/// Разобрать запрос. `None` — длины не сходятся или описание не разобрано.
#[must_use]
pub fn unpack<M: DeserializeOwned>(bytes: &[u8]) -> Option<Envelope<M>> {
    let (meta_len, columns, blobs) = (u32_at(bytes, 0)?, u32_at(bytes, 4)?, u32_at(bytes, 8)?);
    let lengths = columns.checked_add(blobs)?;
    let mut at = HEAD.checked_add(lengths.checked_mul(4)?)?;
    if at > bytes.len() {
        return None;
    }
    let length = |i: usize| u32_at(bytes, HEAD + 4 * i);
    at = at.next_multiple_of(8);
    let mut take = |n: usize| {
        let part = bytes.get(at..at.checked_add(n)?)?;
        at += n;
        Some(part)
    };
    let columns = (0..columns)
        .map(|i| {
            let raw = take(length(i)?.checked_mul(8)?)?;
            Some(raw.as_chunks().0.iter().map(|c| f64::from_le_bytes(*c)).collect())
        })
        .collect::<Option<Vec<Vec<f64>>>>()?;
    let meta = take(meta_len)?;
    let blobs = (columns.len()..lengths)
        .map(|i| Some(take(length(i)?)?.to_vec()))
        .collect::<Option<_>>()?;
    Some(Envelope { meta: serde_json::from_slice(meta).ok()?, columns, blobs })
}

/// Собрать ответ. `None` — описание не записалось или длина больше 4 ГиБ.
#[must_use]
pub fn pack<M: Serialize>(message: &Envelope<M>) -> Option<Vec<u8>> {
    let meta = serde_json::to_vec(&message.meta).ok()?;
    let mut out = Vec::new();
    let word = |out: &mut Vec<u8>, n: usize| {
        out.extend(u32::try_from(n).ok()?.to_le_bytes());
        Some(())
    };
    for n in [meta.len(), message.columns.len(), message.blobs.len(), 0] {
        word(&mut out, n)?;
    }
    for n in message.columns.iter().map(Vec::len).chain(message.blobs.iter().map(Vec::len)) {
        word(&mut out, n)?;
    }
    out.resize(out.len().next_multiple_of(8), 0);
    for v in message.columns.iter().flatten() {
        out.extend(v.to_le_bytes());
    }
    out.extend(meta);
    for blob in &message.blobs {
        out.extend(blob);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Envelope<Vec<u32>> {
        let columns = vec![vec![1.5, f64::NAN, -0.0], vec![], vec![f64::MAX]];
        Envelope { meta: vec![1, 2, 3], columns, blobs: vec![vec![7, 8, 9], vec![]] }
    }

    #[test]
    fn round_trip_keeps_bits() {
        let back: Envelope<Vec<u32>> = unpack(&pack(&sample()).unwrap()).unwrap();
        let bits = |m: &Envelope<Vec<u32>>| -> Vec<Vec<u64>> {
            m.columns.iter().map(|c| c.iter().map(|v| v.to_bits()).collect()).collect()
        };
        assert_eq!(back.meta, sample().meta);
        assert_eq!(back.blobs, sample().blobs);
        assert_eq!(bits(&back), bits(&sample()));
    }

    /// Обрезанный или испорченный кусок памяти — отказ, а не паника.
    #[test]
    fn broken_buffers_are_refused() {
        let good = pack(&sample()).unwrap();
        for n in 0..good.len() {
            assert!(unpack::<Vec<u32>>(&good[..n]).is_none(), "{n} байт");
        }
        for at in 0..HEAD + 20 {
            let mut bad = good.clone();
            bad[at] = 0xff;
            let _ = unpack::<Vec<u32>>(&bad);
        }
    }
}
