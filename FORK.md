# FORK.md

Fork of `storytold/filmcraft` for arranging and mixing film sound through `filmcraft-cli`.
Nothing here is upstreamed; `upstream` is a remote only.

## Base

- upstream commit `174a3214` — "deps: pin craft-libs at 69c746e9, with egui 399fc6e0 and winit 3fd7ae64 (#5519)"
- branch `kommander/fixes`, remote `upstream` = https://github.com/storytold/filmcraft.git

## Patches

| commit | what | test |
|---|---|---|
| `4f7e2335` | `essentialSound` ducking renders from its setting, not only from the panel's Generate Keyframes button: switching it on (or changing a Ducking setting while it is on) re-plans the clip's Volume keyframes in the same undoable edit; switching it off releases the lane to one static level | `filmcraft-engine` `essential_sound_tests::switching_ducking_on_ducks_the_mix` |
| `336292c5` | an encoded audio track is presented for exactly the export range: an explicit edit list of the range's sample count from the end of the priming, plus the `roll` sample group, instead of `media_start` spanning the encoder's trailing padding | `filmcraft-export` `settings_tests::exported_audio_is_exactly_as_long_as_the_range` |
| `1ff4d66d` | `audioBits` / `audioFloat` as flat export parameters (a sample size other than 16/24/32 is refused, not rounded), and a flat parameter no export command reads is reported in `warnings` instead of dropped in silence | `filmcraft-engine` `export_tests::a_sample_size_asked_for_flatly_arrives_or_is_reported` |
| `9b5ef5d4` | `--project` with nothing at that path starts a project named after the file, which `--save` writes; the lock is taken before deciding, so two runs don't start one project twice. A path in a folder that does not exist keeps its error | `filmcraft-cli` `cli::project_option_starts_a_project_that_is_not_there_yet`, `project_lock::tests` |
| `e0b62d3f` | a `run` script line that was cut short says the line's length and that the JSON is unfinished, instead of only naming the column (which read like a length limit; there is none) | `filmcraft-cli` `script_line_tests::a_cut_script_line_says_the_json_is_unfinished` |
| `8b3c03fa` | `mixer.gainReduction`: how much gain each strip's dynamics inserts take off over a range, as a maximum and per hop, for checking a mix against a limiting budget. `AudioEffect::gain_reduction_db` exposes what the DSP already measured; `LiveMix` carries it beside the meters | `filmcraft-engine` `mixer_tests::the_limiter_reports_how_much_gain_it_takes_off` |
| `31fb19b5` | `FILMCRAFT_BUILD_SUFFIX` at compile time becomes the `+suffix` of `--version`, so this build identifies itself | `filmcraft-cli` `cli::version_after_global_options` |

## Rebuild and install

```sh
cd ~/workspace/filmcraft
git fetch origin && git checkout kommander/fixes
export FILMCRAFT_BUILD_SUFFIX="kommander.$(git rev-parse --short HEAD)"
cargo build --release -p filmcraft-cli
SHA=$(git rev-parse --short HEAD)
mkdir -p ~/opt/filmcraft-ours/"$SHA"
cp target/release/filmcraft-cli ~/opt/filmcraft-ours/"$SHA"/
ln -sfn ~/opt/filmcraft-ours/"$SHA"/filmcraft-cli ~/.local/bin/.filmcraft-cli.new
mv -T ~/.local/bin/.filmcraft-cli.new ~/.local/bin/filmcraft-cli
filmcraft-cli --version   # 0.21.1+kommander.<sha>
```

The downloaded release stays in `~/opt/filmcraft/filmcraft-0.21.1-linux-x86_64/bin/filmcraft-cli`; point the
symlink back there to undo.

Checks for the crates touched here:

```sh
cargo fmt --check
for c in filmcraft-audio-dsp filmcraft-render filmcraft-export filmcraft-engine filmcraft-cli; do
  cargo clippy -p "$c" --all-targets -- -D warnings && cargo test -p "$c"
done
```

## Measured

| | before (0.21.1) | after |
|---|---|---|
| music while the voice speaks, `ducking.enabled` with `reduceDb` −6, against the same music over the film | −28.0 LUFS vs −28.0 (0.0 dB) | −34.0 LUFS vs −28.6 (5.4 dB) |
| AAC audio of a 10.000 s sequence in MP4 (edit list / ffprobe) | 10 005 ms, 480 256 samples presented | 10 000 ms, 480 000 samples presented |
| WAV audio of the same sequence | 480 000 samples | 480 000 samples (unchanged) |
| 24-bit WAV asked for as `audioBits: 24` | written 16-bit, no warning | written 24-bit |
| `hard_limiter` at a −30 dBFS ceiling on the Mix (demo, 2 s) | no readout exists | `maxReductionDb` −8.03, per-hop series |

## Known, not fixed

- **The export re-encodes the picture.** Upstream lists smart render as a missing feature
  (`docs/gaps.md` G13, `docs/target-app-parity.md`). An untouched export's video md5 still differs
  from the source's. Not built: see the report for its size.
- **A video export covers the whole sequence, audio tail included.** 951 frames for a 940-frame
  picture under a 31.7 s bed is the sequence being 31.70 s, not a rounding fault: pure-video exports
  are frame-exact at 23.976/24/25/29.97/30/60 fps. Trim the bed, or pass a `range`.
- **Lead-in silence on a cue frame needs no fix.** `timeline.place` takes `sourceIn` in seconds:
  `{"id":"timeline.place","params":{"item":<id>,"audioTrack":"A1","seconds":1.0,"sourceIn":{"seconds":0.3}}}`
  places the take so that the moment 0.3 s into the file lands on 1.0 s. Measured: a take whose hit
  is 0.3 s in has its onset at 1.3 s placed plainly, and at 1.0 s with that `sourceIn`.
  `sourceIn` also takes `{"frame": n}` and `{"timecode": "…"}`, or plain ticks; `duration` takes the
  same forms. `clip.slip` moves the source under a placed clip afterwards.
- Two pre-existing test failures on this machine, on the base commit as well: the two
  `loudness_mix_store_*` tests in `filmcraft-export` trip over each other in parallel (both pass
  alone), `export_tests::every_builtin_preset_exports_and_ffprobe_confirms` needs an ffprobe that
  knows APV (7.0.2 here does not), and `workflows::phone_vfr_…` fails a frame-diff tolerance.
