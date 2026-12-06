use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::{error::Error, io::{Read, Write}};
use std::collections::HashMap;

use crate::app::calculate::util::{Algorithm, GenerationSettings};
use crate::app::calculate::{self, GeneticSearchSettings, ProgressMsg};
use crate::app::preset::{Preset, UnprocessedPreset};
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct VideoProgress {
    pub(crate) frames_processed: AtomicUsize,
    pub(crate) total_frames: AtomicUsize,
}

pub fn process_video(
    input: &Path,
    output: &Path,
    target_video: Option<&Path>,
    proximity_importance: i64,
    resolution: u32,
    swaps_per_pixel: usize,
    progress: Arc<VideoProgress>,
) -> Result<(), Box<dyn Error>> {
    let ffprobe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,r_frame_rate,avg_frame_rate,duration,nb_frames",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(input)
        .output()?;
    if !ffprobe.status.success() {
        return Err(format!(
            "ffprobe could not read the selected video: {}",
            String::from_utf8_lossy(&ffprobe.stderr).trim()
        )
        .into());
    }

    let probe_values = String::from_utf8(ffprobe.stdout)?;
    let values: HashMap<&str, &str> = probe_values
        .lines()
        .filter_map(|line| line.split_once('='))
        .collect();
    let width: u32 = values
        .get("width")
        .ok_or("ffprobe did not report video width")?
        .parse()?;
    let height: u32 = values
        .get("height")
        .ok_or("ffprobe did not report video height")?
        .parse()?;
    if width == 0 || height == 0 {
        return Err("ffprobe reported invalid video dimensions".into());
    }
    let frame_rate = values
        .get("r_frame_rate")
        .copied()
        .filter(|rate| !rate.is_empty() && *rate != "0/0")
        .ok_or("ffprobe did not report a valid video frame rate")?;
    let total_frames = values
        .get("nb_frames")
        .and_then(|frames| frames.parse::<usize>().ok())
        .filter(|frames| *frames > 0)
        .or_else(|| {
            let duration = values.get("duration")?.parse::<f64>().ok()?;
            let frame_rate = parse_frame_rate(values.get("avg_frame_rate")?)?;
            let frame_count = duration * frame_rate;
            (frame_count.is_finite() && frame_count > 0.0).then_some(frame_count.round() as usize)
        });
    progress.total_frames.store(total_frames.unwrap_or(0), Ordering::Relaxed);

    let mut decoder = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-noautorotate", "-i"])
        .arg(input)
        .args([
            "-map",
            "0:v:0",
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let mut decoder_stdout = decoder.stdout.take().ok_or("could not read video frames")?;

    let mut target_decoder: Option<Child> = None;
    let mut target_decoder_stdout: Option<ChildStdout> = None;
    let mut target_dimensions: Option<(u32, u32)> = None;
    if let Some(target_video) = target_video {
        let (target_width, target_height) = probe_video_dimensions(target_video)?;
        let mut target_process = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-noautorotate", "-i"])
            .arg(target_video)
            .args([
                "-map",
                "0:v:0",
                "-fps_mode",
                "passthrough",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let target_stdout = target_process
            .stdout
            .take()
            .ok_or("could not read target video frames")?;
        target_dimensions = Some((target_width, target_height));
        target_decoder_stdout = Some(target_stdout);
        target_decoder = Some(target_process);
    }

    let mut encoder = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(input)
        .args([
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgb24",
            "-video_size",
        ])
        .arg(format!("{resolution}x{resolution}"))
        .args(["-framerate", frame_rate, "-i", "pipe:0"])
        .args([
            "-map",
            "1:v:0",
            "-map",
            "0:a?",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
        ])
        .arg(output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()?;
    let mut encoder_stdin = encoder.stdin.take().ok_or("could not write output video")?;

    let frame_size = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(3))
        .ok_or("video dimensions are too large")?;
    let processing_result = (|| -> Result<(), Box<dyn Error>> {
        let mut frame = vec![0; frame_size];
        let mut target_frame: Option<image::RgbImage> = None;
        let mut frame_count = 0;
        loop {
            let mut first_byte = [0];
            if decoder_stdout.read(&mut first_byte)? == 0 {
                break;
            }
            frame[0] = first_byte[0];
            decoder_stdout.read_exact(&mut frame[1..])?;

            let image = image::RgbImage::from_raw(width, height, frame.clone())
                .ok_or("could not decode video frame")?;
            let mut settings =
                GenerationSettings::default(Uuid::new_v4(), "video frame".to_owned());
            settings.algorithm = Algorithm::Genetic;
            settings.sidelen = resolution;
            settings.proximity_importance =
                (proximity_importance as f32 / (resolution as f32 / 128.0)) as i64;
            if let (Some(stdout), Some((target_width, target_height))) =
                (target_decoder_stdout.as_mut(), target_dimensions)
            {
                let target_frame_size = (target_width as usize)
                    .checked_mul(target_height as usize)
                    .and_then(|pixels| pixels.checked_mul(3))
                    .ok_or("target video dimensions are too large")?;
                let mut target_bytes = vec![0; target_frame_size];
                if read_raw_frame(stdout, &mut target_bytes)? {
                    target_frame = Some(
                        image::RgbImage::from_raw(target_width, target_height, target_bytes)
                            .ok_or("could not decode target video frame")?,
                    );
                }
                if let Some(target) = &target_frame {
                    settings.set_raw_target(target.clone());
                } else if target_video.is_some() {
                    return Err("the target video contains no decodable frames".into());
                }
            }
            let source = UnprocessedPreset {
                name: "video frame".to_owned(),
                width,
                height,
                source_img: image.into_raw(),
            };
            let mut result: Option<Preset> = None;
            calculate::process_genetic(
                source,
                settings,
                &mut |message| {
                    if let ProgressMsg::Done(preset) = message {
                        result = Some(preset);
                    }
                },
                Arc::new(AtomicBool::new(false)),
                false,
                GeneticSearchSettings::for_video(swaps_per_pixel),
            )?;
            let preset = result.ok_or("fast algorithm did not produce a frame")?;
            let mut output_frame = Vec::with_capacity((resolution * resolution * 3) as usize);
            for source_index in preset.assignments {
                let offset = source_index * 3;
                output_frame.extend_from_slice(&preset.inner.source_img[offset..offset + 3]);
            }
            encoder_stdin.write_all(&output_frame)?;

            frame_count += 1;
            progress
                .frames_processed
                .store(frame_count, Ordering::Relaxed);
        }
        if frame_count == 0 {
            return Err("the selected video contains no decodable frames".into());
        }
        Ok(())
    })();

    drop(encoder_stdin);
    if processing_result.is_err() {
        let _ = decoder.kill();
        if let Some(target) = target_decoder.as_mut() {
            let _ = target.kill();
        }
        let _ = encoder.kill();
    }
    let decoder_status = decoder.wait()?;
    let target_decoder_status = match target_decoder.as_mut() {
        Some(target) => Some(target.wait()?),
        None => None,
    };
    let encoder_status = encoder.wait()?;
    processing_result?;
    if !decoder_status.success() {
        return Err("ffmpeg failed while decoding the selected video".into());
    }
    if target_decoder_status.is_some_and(|status| !status.success()) {
        return Err("ffmpeg failed while decoding the target video".into());
    }
    if !encoder_status.success() {
        return Err("ffmpeg failed while encoding the processed video".into());
    }
    Ok(())
}

fn parse_frame_rate(value: &str) -> Option<f64> {
    let (numerator, denominator) = value.split_once('/')?;
    let numerator = numerator.parse::<f64>().ok()?;
    let denominator = denominator.parse::<f64>().ok()?;
    (denominator != 0.0).then_some(numerator / denominator)
}

fn probe_video_dimensions(path: &Path) -> Result<(u32, u32), Box<dyn Error>> {
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output()?;
    if !probe.status.success() {
        return Err(format!(
            "ffprobe could not read the target video: {}",
            String::from_utf8_lossy(&probe.stderr).trim()
        )
        .into());
    }

    let probe_output = String::from_utf8(probe.stdout)?;
    let values: HashMap<&str, &str> = probe_output
        .lines()
        .filter_map(|line| line.split_once('='))
        .collect();
    let width = values
        .get("width")
        .ok_or("ffprobe did not report target video width")?
        .parse::<u32>()?;
    let height = values
        .get("height")
        .ok_or("ffprobe did not report target video height")?
        .parse::<u32>()?;
    if width == 0 || height == 0 {
        return Err("ffprobe reported invalid target video dimensions".into());
    }
    Ok((width, height))
}

fn read_raw_frame(stdout: &mut ChildStdout, frame: &mut [u8]) -> Result<bool, Box<dyn Error>> {
    let mut first_byte = [0];
    match stdout.read(&mut first_byte)? {
        0 => return Ok(false),
        _ => frame[0] = first_byte[0],
    }
    stdout.read_exact(&mut frame[1..])?;
    Ok(true)
}
