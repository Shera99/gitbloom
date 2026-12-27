# gitbloom

Turn the git history of your project into a short video: files fly out of their folders, light up when they change, and the whole codebase blooms in under half a minute.

![A 51-commit project growing into a bloom of files](assets/demo.gif)

```sh
gitbloom path/to/repo                 # → <project>.mp4, 1920x1080
gitbloom path/to/repo --vertical      # 1080x1920 for phones
gitbloom --poster picture.png         # just the final picture
```

- **One binary.** No ffmpeg, no Python, no browser. It only needs `git`.
- **Fast.** A 51-commit, 500-file project renders in about 8 seconds, a synthetic one with 8,000 commits and 20,000 files in about 40 seconds (Apple Silicon Mac).
- **Local.** Nothing is uploaded anywhere.

## Install

Download the archive for your system from [Releases](https://github.com/Shera99/gitbloom/releases/latest), unpack it and run `gitbloom`.

On an Apple Silicon Mac, from a terminal:

```sh
curl -L https://github.com/Shera99/gitbloom/releases/latest/download/gitbloom-aarch64-apple-darwin.tar.gz | tar xz
./gitbloom-aarch64-apple-darwin/gitbloom path/to/repo
```

The binaries are not signed. If you download with a browser, macOS blocks the file until you run `xattr -d com.apple.quarantine gitbloom`; Windows SmartScreen may ask you to confirm.

From source (Rust 1.90+ and a C++ compiler for the bundled video encoder):

```sh
cargo install --git https://github.com/Shera99/gitbloom
```

## Options

| Option | Meaning |
|---|---|
| `-o, --output FILE` | video file (default `<project>.mp4`) |
| `-s, --seconds N` | length of the growth part, 3–600 (default 25) |
| `--vertical`, `--square`, `--size WxH` | picture format |
| `--fps N` | 10–60 (default 30) |
| `--title TEXT` | title instead of the folder name |
| `--no-messages` | hide commit messages |
| `--exclude TEXT` | skip paths containing TEXT (repeatable) |
| `--poster FILE` | save only the final picture as PNG |

Check what is on screen before you share a video of a private project: it shows folder names and commit messages. `--no-messages` hides the latter.

## How it reads history

- Merge commits are skipped; at the end the picture is matched to the files in `HEAD`.
- Lock files, `node_modules` and `vendor` are left out.
- Very deep trees are folded into their parent folders so the picture stays readable.

## Limitations

- No sound.
- The bundled font covers Latin, Cyrillic and Greek, not CJK.

## Licence

MIT. Video is encoded with [OpenH264](https://github.com/cisco/openh264) (BSD-2-Clause), built from source; H.264 patent terms may apply to redistributed binaries. Text uses the Ubuntu font (Ubuntu Font Licence). All third-party notices are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
