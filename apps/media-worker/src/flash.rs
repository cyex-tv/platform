//! Looks for strong flashing with ffmpeg's `photosensitivity` filter, on a small copy. A clip
//! over the threshold is still taken; viewers get its still picture and a play button.
//! This is a help, not a medical guarantee.
//!
//! The filter says per frame how much the picture changed (`frame-badness`: 3.2 is all of it
//! from black to white). Its own sum over a second can't tell a hard cut (3.2) from a quarter of
//! the picture flashing three times a second (2.8), so [`score`] adds the changes up itself:
//! small ones don't count (movement, noise, fades), nor do the three largest of a second (cuts).

/// From this score on a clip counts as flashing.
///
/// Tuned on generated clips, 640x360 at 30 frames a second. The usual limit is three flashes a
/// second over a quarter of the picture, and that is the weakest case above the line:
///
/// | Flashes a second | Score | | No flashing | Score |
/// |---|---|---|---|---|
/// | 3, a quarter of the picture | 1.9 | | brightness going up and down once a second | 1.6 |
/// | 4, a fifth brighter and back | 2.2 | | four new colours a second | 0.7 |
/// | 3, all red | 2.7 | | fast moving gradients | 0.5 |
/// | 3, black and white | 9.1 | | fades, noise, slow movement, two cuts a second | 0 to 0.2 |
/// | 10, black and white | 52 | | full-height colour bars racing past (flagged) | 3.6 |
pub const FLASH_THRESHOLD: f32 = 1.75;
/// A change under this from one frame to the next is movement, not a flash.
const SMALL: f32 = 0.15;
/// So many of the largest changes in a second may be cuts.
const CUTS: usize = 3;

/// The side of the small copy the check looks at.
pub const SIDE: u32 = 320;
/// The check always sees this many frames a second, so scores compare between clips.
pub const FPS: u32 = 30;

/// The files the pass writes, one value per frame.
pub const FLASH_FILE: &str = "flash.txt";
pub const LUMA_FILE: &str = "luma.txt";

/// Under this average brightness (16 is black, 235 white) a frame shows nothing.
const DARK: f32 = 24.0;

/// The filters of the pass, after the picture is upright and opaque.
pub fn filters() -> String {
    format!(
        "signalstats,metadata=print:key=lavfi.signalstats.YAVG:file={LUMA_FILE},\
         photosensitivity=frames={FPS}:bypass=1,\
         metadata=print:key=lavfi.photosensitivity.frame-badness:file={FLASH_FILE}"
    )
}

/// The values of a file the `metadata` filter printed, in frame order.
pub fn values(text: &str) -> Vec<f32> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("lavfi."))
        .filter_map(|line| line.split_once('='))
        .filter_map(|(_, value)| value.parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .collect()
}

/// The worst second of a clip, from how much each frame changed. The clip plays in a loop, so
/// its end and its start count as one stretch.
pub fn score(changes: &[f32]) -> f32 {
    // The first frame is compared with nothing at all.
    let counted: Vec<f32> = changes
        .iter()
        .enumerate()
        .map(|(i, change)| {
            if i == 0 {
                0.0
            } else {
                (change - SMALL).max(0.0)
            }
        })
        .collect();
    counted
        .repeat(2)
        .windows(FPS as usize)
        .map(|second| {
            let mut second = second.to_vec();
            second.sort_by(f32::total_cmp);
            second[..second.len() - CUTS].iter().sum()
        })
        .fold(0.0, f32::max)
}

/// The frame for the poster: the first, so the picture doesn't jump when the clip starts over
/// it. A clip that fades in from black gets the first frame that shows something.
pub fn poster_frame(luma: &[f32]) -> usize {
    if luma.first().is_none_or(|&y| y >= DARK) {
        return 0;
    }
    let brightest = luma.iter().copied().fold(0.0, f32::max);
    // Most of the way up, not the first grey of the fade.
    let enough = DARK.max(16.0 + (brightest - 16.0) * 0.8);
    luma.iter().position(|&y| y >= enough).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_in_order() {
        let text = "frame:0    pts:0       pts_time:0\n\
                    lavfi.photosensitivity.frame-badness=0.250000\n\
                    frame:1    pts:1       pts_time:0.0333333\n\
                    lavfi.photosensitivity.frame-badness=nan\n\
                    frame:2    pts:2       pts_time:0.0666667\n\
                    lavfi.photosensitivity.frame-badness=1.5\n";
        let found = values(text);
        assert_eq!(found, [0.25, 1.5]);
    }

    #[test]
    fn repeated_strong_changes_score_and_cuts_and_movement_do_not() {
        let clip = |change: &dyn Fn(usize) -> f32| score(&(0..90).map(change).collect::<Vec<_>>());
        assert_eq!(score(&[]), 0.0);
        assert_eq!(clip(&|_| 0.1), 0.0, "movement");
        assert_eq!(clip(&|i| if i == 0 { 3.2 } else { 0.0 }), 0.0, "the start");
        assert_eq!(clip(&|i| if i % 10 == 5 { 3.2 } else { 0.0 }), 0.0, "cuts");
        // Three flashes a second, each on and off.
        assert!(clip(&|i| if i % 5 == 1 { 0.8 } else { 0.0 }) > FLASH_THRESHOLD);
        // Half of a burst at the end and half at the start: one burst when it loops.
        let burst = |i: usize| if !(6..84).contains(&i) { 0.8 } else { 0.0 };
        assert!(clip(&burst) > clip(&|i| if i < 6 { 0.8 } else { 0.0 }) + 2.0);
    }

    #[test]
    fn the_poster_skips_a_dark_start() {
        assert_eq!(poster_frame(&[]), 0);
        assert_eq!(poster_frame(&[90.0, 100.0]), 0);
        assert_eq!(poster_frame(&[16.0, 40.0, 90.0, 116.0, 100.0]), 3);
        assert_eq!(poster_frame(&[16.0, 16.0, 16.0]), 0, "black all through");
    }
}
