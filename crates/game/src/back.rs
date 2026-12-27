//! The backs of upright sprites: a picture for each frame as it looks from behind, `back0.png`, `back1.png` and so on.

/// What an upright sprite shows from behind: `back`, drawn as seen from there, inside the outline of its frame `front`,
/// and the frame's own mirrored colors where `back` is clear. Both are RGBA `w` pixels wide.
pub fn seen(front: &[u8], back: &[u8], w: usize) -> Vec<u8> {
    let rows = front.chunks(w * 4).zip(back.chunks(w * 4));
    rows.flat_map(|(front, back)| {
        let mirrored = front.as_chunks::<4>().0.iter().rev();
        mirrored.zip(back.as_chunks::<4>().0)
    })
    .flat_map(|(f, b)| match (f[3], b[3]) {
        (0, _) => [0; 4],
        (_, 128..) => [b[0], b[1], b[2], 255],
        _ => *f,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_back_keeps_the_fronts_outline_and_its_colors_where_it_is_clear() {
        let [red, blue, clear] = [[255, 0, 0, 255], [0, 0, 255, 255], [0; 4]];
        let front = [red, blue, clear].concat();
        let back = [red, clear, red].concat();
        assert_eq!(seen(&front, &back, 3), [clear, blue, red].concat());
    }
}
