//! gitbloom — ролик о том, как рос проект, из его истории git.

mod canvas;
mod history;
mod layout;
mod scene;
mod video;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
gitbloom — turn a git history into a short video

Usage: gitbloom [REPO] [options]

  REPO                 path to a git repository (default: current folder)
  -o, --output FILE    video file (default: <project>.mp4)
  -s, --seconds N      length of the growth part, 3-600 (default: 25)
      --vertical       1080x1920 for phones
      --square         1080x1080
      --size WxH       any other size, e.g. 1280x720
      --fps N          10-60 (default: 30)
      --title TEXT     title instead of the folder name
      --no-messages    hide commit messages
      --exclude TEXT   skip paths containing TEXT (repeatable)
      --poster FILE    save only the final picture as PNG, no video
  -h, --help           show this help
  -V, --version        show the version
";

#[derive(Debug)]
struct Args {
    repo: PathBuf,
    output: Option<PathBuf>,
    poster: Option<PathBuf>,
    size: (u32, u32),
    fps: u32,
    seconds: f64,
    title: Option<String>,
    messages: bool,
    exclude: Vec<String>,
}

fn parse_size(text: &str) -> Result<(u32, u32), String> {
    let bad = || format!("bad size '{text}': use WIDTHxHEIGHT with even numbers from 320 to 4096");
    let (w, h) = text.split_once('x').ok_or_else(bad)?;
    let ok = |v: &str| {
        v.parse::<u32>()
            .ok()
            .filter(|n| (320..=4096).contains(n) && n % 2 == 0)
    };
    Ok((ok(w).ok_or_else(bad)?, ok(h).ok_or_else(bad)?))
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        repo: PathBuf::from("."),
        output: None,
        poster: None,
        size: (1920, 1080),
        fps: 30,
        seconds: 25.0,
        title: None,
        messages: true,
        exclude: Vec::new(),
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "-o" | "--output" => a.output = Some(value()?.into()),
            "--poster" => a.poster = Some(value()?.into()),
            "-s" | "--seconds" => {
                a.seconds = value()?
                    .parse()
                    .ok()
                    .filter(|s| (3.0..=600.0).contains(s))
                    .ok_or("--seconds must be a number from 3 to 600")?;
            }
            "--fps" => {
                a.fps = value()?
                    .parse()
                    .ok()
                    .filter(|f| (10..=60).contains(f))
                    .ok_or("--fps must be a number from 10 to 60")?;
            }
            "--vertical" => a.size = (1080, 1920),
            "--square" => a.size = (1080, 1080),
            "--size" => a.size = parse_size(&value()?)?,
            "--title" => a.title = Some(value()?),
            "--no-messages" => a.messages = false,
            "--exclude" => a.exclude.push(value()?),
            s if s.starts_with('-') => return Err(format!("unknown option {s}, see --help")),
            _ => a.repo = arg.into(),
        }
    }
    Ok(a)
}

fn run(args: Args) -> Result<(), String> {
    let started = std::time::Instant::now();
    let history = history::load(&args.repo, &args.exclude)?;
    let name = history.name.clone();
    if history.paths.is_empty() {
        return Err("no files to show".into());
    }
    let (width, height) = args.size;
    let mut scene = scene::Scene::new(
        history,
        scene::Options {
            width,
            height,
            fps: args.fps,
            seconds: args.seconds,
            title: args.title,
            messages: args.messages,
        },
    )?;
    eprintln!(
        "{name}: {} commits, {} files",
        scene.commit_count(),
        scene.file_count()
    );

    let total = scene.frames();
    let target = if let Some(poster) = args.poster {
        for n in 0..total {
            scene.frame(n);
        }
        scene.save_png(&poster)?;
        poster
    } else {
        let output = args
            .output
            .unwrap_or_else(|| PathBuf::from(format!("{name}.mp4")));
        let mut video = video::Video::create(&output, width, height, args.fps);
        for n in 0..total {
            video.push(scene.frame(n))?;
            if n % args.fps as usize == 0 {
                eprint!("\rrendering {}%", n * 100 / total);
                let _ = std::io::stderr().flush();
            }
        }
        video.finish()?;
        eprint!("\r");
        output
    };
    eprintln!(
        "saved {} in {:.0} s",
        target.display(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.iter().any(|a| a == "-h" || a == "--help") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if raw.iter().any(|a| a == "-V" || a == "--version") {
        println!("gitbloom {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    match parse(raw.into_iter()).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Result<Args, String> {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn options() {
        let a = args("repo --vertical -s 10 --exclude docs/").unwrap();
        assert_eq!(a.size, (1080, 1920));
        assert_eq!(a.seconds, 10.0);
        assert_eq!(a.exclude, ["docs/"]);
        assert!(args("--seconds 1").is_err());
        assert!(args("--size 1001x500").is_err());
        assert!(args("--nope").is_err());
        assert!(args("-o").is_err());
    }
}
