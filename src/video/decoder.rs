//! Turns a downloaded video into frames for the screen: ffmpeg decodes it from a given time,
//! scaled to `WIDTH`×`HEIGHT` at `FPS` as yuv420p planes (BT.709, TV range), and a thread
//! reads the frames from its pipe. The GPU turns the planes into colors (see `screen`). The
//! pipe holds a few frames, so a paused song simply leaves ffmpeg waiting.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};

use rust_i18n::t;

use super::screen::Picture;

pub const WIDTH: u32 = 960;
pub const HEIGHT: u32 = 540;
pub const FPS: f64 = 30.0;
/// The bytes of a frame: the luma at full size, then the two color differences at half the
/// width and half the height.
pub const FRAME_BYTES: usize = (WIDTH * HEIGHT * 3 / 2) as usize;
/// Frames read ahead of the one on screen.
const AHEAD: usize = 6;
/// How far ahead of the newest frame the song may get before decoding starts over there:
/// further than ffmpeg catches up with quickly, so it was a seek.
const CATCH_UP: f64 = 2.0;

/// One picture and when it shows, in seconds into the video.
pub struct Frame {
    pub time: f64,
    pub picture: Picture,
}

/// What the decoder has for a moment of the video.
pub enum Step {
    /// The frame on screen is still the right one.
    Same,
    /// A newer frame is due.
    New(Frame),
    /// The moment is outside what this decoder will give (a seek): start a new one there.
    Restart,
}

/// ffmpeg decoding one video from one moment on.
pub struct Decoder {
    child: Child,
    frames: Receiver<Frame>,
    /// Where decoding started, in seconds into the video.
    start: f64,
    /// The newest frame received, and whether ffmpeg is done.
    newest: f64,
    ended: bool,
    /// A frame received before its time.
    waiting: Option<Frame>,
}

impl Decoder {
    /// Starts decoding `path` from `at` seconds.
    pub fn start(path: &Path, at: f64) -> Result<Self, String> {
        let at = at.max(0.0);
        let filter = format!(
            "fps={FPS},scale={WIDTH}:{HEIGHT}:force_original_aspect_ratio=decrease:\
             force_divisible_by=2:out_color_matrix=bt709:out_range=tv,\
             pad={WIDTH}:{HEIGHT}:(ow-iw)/2:(oh-ih)/2:black"
        );
        let mut child = crate::platform::std_command("ffmpeg")
            .args(["-hide_banner", "-nostats", "-nostdin", "-loglevel", "error"])
            .args(["-ss", &format!("{at:.3}"), "-i"])
            .arg(path)
            .args([
                "-an", "-vf", &filter, "-pix_fmt", "yuv420p", "-f", "rawvideo", "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| t!("video.ffmpeg_not_run", error = error).into_owned())?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| t!("video.ffmpeg_no_output").into_owned())?;
        let (sender, frames) = sync_channel(AHEAD);
        std::thread::spawn(move || {
            for index in 0_u32.. {
                let mut planes = vec![0; FRAME_BYTES];
                if stdout.read_exact(&mut planes).is_err() {
                    return;
                }
                let time = at + f64::from(index) / FPS;
                let picture = Picture::new(planes);
                if sender.send(Frame { time, picture }).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            child,
            frames,
            start: at,
            newest: at,
            ended: false,
            waiting: None,
        })
    }

    /// The frame for `time` seconds into the video.
    pub fn frame_at(&mut self, time: f64) -> Step {
        if time < self.start - 0.25 || (!self.ended && time > self.newest + CATCH_UP) {
            return Step::Restart;
        }
        let due = time + 0.5 / FPS;
        let mut latest = None;
        loop {
            let frame = match self.waiting.take() {
                Some(frame) => frame,
                None => match self.frames.try_recv() {
                    Ok(frame) => {
                        self.newest = frame.time;
                        frame
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.ended = true;
                        break;
                    }
                },
            };
            if frame.time > due {
                self.waiting = Some(frame);
                break;
            }
            latest = Some(frame);
        }
        latest.map_or(Step::Same, Step::New)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::process::Command;

    /// Makes a 3 second test video with ffmpeg in a temporary folder.
    pub(in crate::video) fn test_video(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("encore-video-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join(name);
        let made = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc=size=640x360:rate=25:duration=3"])
            .arg(&path)
            .status()
            .expect("ffmpeg");
        assert!(made.success());
        path
    }

    pub(in crate::video) fn wait_for(decoder: &mut Decoder, time: f64) -> Option<Frame> {
        for _ in 0..200 {
            if let Step::New(frame) = decoder.frame_at(time) {
                return Some(frame);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        None
    }

    /// Decodes a generated video: `cargo test -- --ignored decodes_frames_in_time`.
    #[test]
    #[ignore = "needs ffmpeg"]
    fn decodes_frames_in_time() {
        let path = test_video("frames.mp4");
        let mut decoder = Decoder::start(&path, 1.0).expect("start");
        let first = wait_for(&mut decoder, 1.0).expect("a first frame");
        assert!((first.time - 1.0).abs() < 1e-9);
        let planes = first.picture.planes();
        assert_eq!(
            planes.iter().map(|plane| plane.0.len()).sum::<usize>(),
            FRAME_BYTES
        );
        // The picture is not black (luma 16).
        assert!(planes[0].0.iter().any(|luma| *luma > 40));

        // Until ffmpeg gets there, the newest frame it has is shown; then the due one.
        let mut later = wait_for(&mut decoder, 1.5).expect("a later frame");
        while later.time < 1.45 {
            later = wait_for(&mut decoder, 1.5).expect("the due frame");
        }
        assert!(later.time <= 1.52, "{}", later.time);
        assert!(
            matches!(decoder.frame_at(0.5), Step::Restart),
            "a seek back"
        );
        assert!(
            matches!(decoder.frame_at(9.0), Step::Restart),
            "a seek ahead"
        );
        let _ = std::fs::remove_dir_all(path.parent().expect("dir"));
    }
}
