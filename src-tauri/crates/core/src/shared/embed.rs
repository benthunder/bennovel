use super::fold;

/// Numbers in a vector made by `embed`.
pub const DIMS: usize = 256;

/// A text's vector, made on the device: its letter trigrams, marks and case dropped
/// ("Võ Đang" and "vo dang" are one), each word padded with spaces so the ends count,
/// hashed into `DIMS` numbers and scaled to length 1. Spellings that share most of their
/// letters in the same order land close together.
pub fn embed(text: &str) -> Vec<f32> {
    let mut v = vec![0.0f32; DIMS];
    let folded: String = fold(text)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let joined = format!(
        " {} ",
        folded.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    let chars: Vec<char> = joined.chars().collect();
    for w in chars.windows(3) {
        let h = w.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, c| {
            (h ^ *c as u64).wrapping_mul(0x0100_0000_01b3)
        });
        v[(h % DIMS as u64) as usize] += 1.0;
    }
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::cosine_distance;

    #[test]
    fn spellings_of_one_name_land_close() {
        let v = embed("Võ Đang");
        assert_eq!(v.len(), DIMS);
        assert!(cosine_distance(&v, &embed("vo-dang")) < 0.01);
        assert!(cosine_distance(&v, &embed("Thiếu Lâm")) > 0.5);
        let d = |a: &str, b: &str| cosine_distance(&embed(a), &embed(b));
        assert!(d("Wudang Sect", "Wu-dang Sect") < 0.4);
        assert!(d("Wudang Sect", "Kunlun Sect") > 0.5);
    }
}
