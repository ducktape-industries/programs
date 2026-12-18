//! The in-progress mark's GIF: one step per dot, each lighting the next dot for one step.
use super::*;

#[test]
fn each_step_lights_the_next_dot_for_one_step() {
    let (lit, resting) = ([10, 20, 30], [200, 210, 220]);
    let bytes = in_progress_gif(lit, resting);
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(bytes.as_slice()).unwrap();
    let width = usize::from(decoder.width());
    let side = usize::from(decoder.height());
    let mut steps = Vec::new();
    while let Some(frame) = decoder.read_next_frame().unwrap() {
        assert_eq!(frame.delay, IN_PROGRESS_STEP_CENTISECONDS);
        let centre_of = |dot: usize| {
            let at = 4 * ((side / 2) * width + dot * 2 * side + side / 2);
            [frame.buffer[at], frame.buffer[at + 1], frame.buffer[at + 2]]
        };
        let between = 4 * ((side / 2) * width + side + side / 2);
        assert_eq!(
            frame.buffer[between + 3],
            0,
            "the gap between dots is clear"
        );
        steps.push([0, 1, 2].map(centre_of));
    }
    assert_eq!(
        steps,
        [
            [lit, resting, resting],
            [resting, lit, resting],
            [resting, resting, lit]
        ]
    );
}
