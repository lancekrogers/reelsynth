# Walks: every task as a new user does it

Each walk below is a test that uses the app the way someone new to it would. The test presses
only what the screen names, and only through the panel: taps, keys and encoders. After every
step it checks two things: that the text fits the window, and that the line at the top says what
to do next. To save a picture of each step at 1280x800, 800x480 and 400x800, set
`REELSYNTH_PNG_DIR`:

```sh
REELSYNTH_PNG_DIR=<dir> just test -p reel-app --test walk_tape
```

Each walk writes its pictures into its own folder, `<dir>/walk-*`. That folder also gets
`steps.tsv`, which lists each step with the hint and the status shown at that moment.

The walks run on a simulated sound output, inputs and MIDI keyboard. They open no device and no
window. They run in the hardware layout (the private build's default) and, in the build for sale
(`just test-release`), in the studio look. In the hardware layout keys carry icons instead of
words, so a step may name a key the panel shows as its icon; holding help shows every key's name.

## The presses beside the hardware's guide

Each walk was checked against the hardware's own guide. Where the guide's press exists here it
is the same press; what the app adds sits beside it and moves no key.

| Task | The hardware's press | Here |
| --- | --- | --- |
| Settings | SHIFT then the output key (COM) | the same; also MENU, then Settings |
| Mixdowns | the output key | the same; also MENU, then Mixdowns |
| Pick a track, record | T1-T4; REC held and PLAY records at once; REC held while playing records; SHIFT then REC arms, and PLAY then counts in | the same; also REC tapped arms and PLAY or REC again counts in (MENU switches the count-in off); REC while the tape plays records from there |
| Go to the start | STOP with << (the older model's guide) | the same, held or tapped one after the other, from any screen |
| Undo, redo a tape edit | TAPE held with << or >> | the same, or TAPE tapped in tape mode, then << or >>; also MENU, Ctrl or Cmd+Z |
| Tape browser | SHIFT then TAPE | the same; also MENU, then Tapes |
| Erase a track | in the tape browser | MENU, then "Erase a track" |
| Engine, effect, modulator chooser | SHIFT then T1, T3, T4 | the same |
| Tempo | the metronome key; presses tap | the same |
| Sounds, kits and their folders | SHIFT then a sound key; there SHIFT then T1 makes a folder, LIFT then DROP copies, T1 to T4 rename and delete | the same: T1 and T2 name and delete the folder, T3 and T4 the sound; in a tall window, buttons under the list; also MENU |
| Sequencer | the sequencer key; SHIFT for its chooser | the same |
| Sampling | the input key (microphone) | the same; SHIFT then it lists WAV files (on the hardware it opens the input screen, as here on the vocoder and the input processor) |
| Help | the help key; with another key, help on that key; SHIFT then help opens the built-in guide | the help key, and with help on any press says what that control does and does nothing; SHIFT then help opens MENU, as does the square key beside the volume knob |
| Lessons | none | offered once on the first launch; MENU, first row; F12. Back, Skip step and Quit beside the top line (Page Up, Page Down) |
| Jump between beat markers | SHIFT with << or >> | the same with the loop off; with it on they move the loop by its length |
| Tape grid resolution | SHIFT then STOP | the same; also MENU |
| Merge drop | SHIFT then DROP | the same; also MENU |
| Chop, memories | keys 6, 7 and 8 in tape and mixer mode | the same, held or tapped; SHIFT with 6 steps the chop's length, with 7 or 8 clears the memory |
| Mixdown sides | T3 in the mixdowns; T1 plays, T2 completes, T4 records | the same; also the rows of the list |
| Volume | the volume knob | the volume knob, or [ and ]; mixdowns are made before it |

## 0. The lessons

The first launch offers eight lessons on the display (Start, All lessons, Not now); after that
they are MENU's first row and F12. Each step is one sentence on the top line with its keys or
encoders pulsing; it completes when the app sees it done. A press off the step still works and
the display says what it was. Lessons run on a practice tape: the user's tape, sounds, mix and
settings come back as they were on Quit or at the end. Walked by mouse and touch in both
layouts in `tests/learn_walk.rs`; the offer, keys and "What is this?" in `tests/learn.rs`.

## 1. First run: choose an output, play, add a MIDI keyboard

Test: `walk_first_run.rs` `first_run_finds_an_output_plays_and_chooses_a_midi_keyboard`.
Pictures: `walk-first-run`.

1. The default output fails to start. The top line says so and says to open MENU, then
   Settings.
2. Press MENU, then Settings. Tap the USB interface, then tap it again to use it. Close: a key
   plays through it.
3. Open MENU, then Settings again. Choose the MIDI keyboard and close: its notes play.

Proven:

- Each choice is kept.
- A missing device is shown, never silently replaced.

## 2. Play a sound and change it

Test: `walk_sound.rs` `play_a_sound_and_change_it`. Pictures: `walk-sound`.

1. Play a note, then turn the four encoders.
2. T2 opens the envelope. Change the attack.
3. SHIFT on T1 lists the engines. Choose String and turn its encoders.
4. Key 2 picks another sound. Key 1 comes back to the edited one.
5. MENU, then "Undo changes since the last save" brings the saved sound back.

Proven:

- Every encoder changes what is heard.
- The display names each encoder's job.
- Changing the engine keeps the envelope, effect and modulator.

## 3. Add an effect and a modulator and hear them

Test: `walk_effects.rs` `add_an_effect_and_a_modulator_and_hear_them`. Pictures: `walk-effects`.

1. Hold a key and let go to hear the sound dry.
2. Choose Delay from MENU, or by pressing SHIFT on T3. Hold a key and let go again: the echo is
   heard.
3. Turn up the feedback, and sync the delay to the tempo.
4. On T4, SHIFT lists the modulators. Choose Tremolo and hear the level pulse. Speed it up.
5. Switch both off: the sound is dry again.

Proven: every change is measured in the audio the walk records, not only on the screen.

The other modulators have their own walks in `walk_modulators.rs`:

- `clap_into_the_microphone_to_duck_a_chord`, pictures in `walk-follower`. The follower's source
  is turned to the input; nothing listens until SAMPLE is pressed twice, and the input is never
  heard;
- `let_chance_move_one_value_then_another`, pictures in `walk-randomiser`;
- `sweep_the_sound_with_the_mod_wheel`, pictures in `walk-controllers`.

## 4. Sample a sound and play it on keys; make a drum kit; load a file

Tests in `walk_samplers.rs`:

- `sample_a_sound_and_play_it_on_keys`, pictures in `walk-sampler`;
- `make_a_drum_kit`, pictures in `walk-drum-kit`;
- `a_wav_file_plays_on_one_tap_and_loads_on_the_second`, pictures in `walk-load-file`.

Sampling a sound:

1. Press SAMPLE. The input is chosen once, in Settings.
2. Set the threshold and gain, hold REC while the source plays, then let go.
3. Play keys: C4 sounds exactly as recorded, and other keys play it in tune.
4. Zoom in and trim the start.

Making a drum kit:

1. Record one take of four hits: each hit lands on its own key, C4 to D#4.
2. Pick a key, then LIFT, and pick another key, then DROP, to copy a slice.
3. Loop a slice and hold it.
4. Name the kit and save it.

Loading a file: SHIFT then SAMPLE lists audio files. One tap plays a preview, and a second tap
loads the file. A file that cannot be read is listed and says why.

## 5. Record four tracks, fix one, change speed and loop

Test: `walk_tape.rs` `record_four_tracks_fix_one_change_speed_and_loop`. Pictures: `walk-tape`.

1. Press TAPE. T1 picks track 1 and REC arms it: the display says ARMED - TRACK 1.
2. Press PLAY. The count-in sounds and shows large, then recording starts: play keys.
3. Press STOP: the take is stored. Press << to go back to the start and listen.
4. Do the same for tracks 2, 3 and 4, each with a different sound.
5. Slow the tape down.
6. Lift a take with LIFT and put it back with DROP.
7. Use MENU to undo, then redo (on the panel: TAPE, then << to undo and >> to redo).
8. Set loop in and loop out on keys 1 and 2, then switch the loop on with key 3.

Proven: what the tape plays matches what an offline render of the same edits gives, sample for
sample.

## Recording from every hand, in both layouts

Tests: `record_flow.rs`. Pictures: `record-flow`, at 1280x800 and 800x480, of each state.

Each case runs through the window's own passes with the tape's workers on their own threads, by
mouse, touch and the computer's keys, and reads the tape back afterwards:

- REC, then PLAY: armed, the count-in, recording, and the take's length after STOP.
- REC held with PLAY, and REC held while a key is played: recording starts at once.
- REC twice: the count-in, then recording; with the setting off, the second REC disarms.
- PLAY, then REC: the display says the tape is not recording until REC records from there.
- PLAY with no track armed and keys played: STOP says nothing was recorded, and why.
- Record level 0, a sampler with nothing sampled, no output: each is named after STOP.
- Recording on the synth screen, then STOP and the left arrow: the take plays back.
- The input key opened and closed, or left by another mode: the keys still sound and record.
- A MIDI keyboard's notes are recorded.
- Every tape press (play, stop, loop, speed, track, lift, drop, split, undo, redo) is
  confirmed in large words.

## 6. Run a sequencer and record it to tape

Test: `walk_sequencer.rs` `run_a_sequencer_and_record_it_to_tape`. Pictures: `walk-sequencer`.

1. The first press of SEQ lists the seven sequencers. Choose the note loop.
2. Enter eight steps with keys, including a rest.
3. Hold C4 to play the loop, and add E4 to it.
4. Press the blue encoder: each key now plays the next note. Press it again for the tempo, then
   use SHIFT to rotate the loop and play it backwards.
5. Press TEMPO. Turn the tempo down, tap TEMPO four times in time, then set it exactly with
   SHIFT and the blue encoder.
6. Add swing, and switch hold on.
7. Choose the step grid. Tap steps 1, 5, 9 and 13 on the picture itself.
8. Press SHIFT: move the notes a step later and back, change the order the steps play in, erase
   a step, and choose where the played section starts. Press SHIFT again and play the grid.
9. Press TAPE, arm a track, press PLAY: the sequencer is recorded until STOP.

## Hold a chord on the arpeggiator, then latch a drone under it

Test: `walk_key_sequencers.rs` `hold_a_chord_on_the_arpeggiator_then_latch_a_drone_under_it`.
Pictures: `walk-key-sequencers`.

1. Press SEQ and choose the arpeggiator. Hold C4, E4 and G4: they play one after another.
2. Turn the pattern to down. Press SHIFT, turn octaves to 2, and press SHIFT again.
3. Switch hold on and let go of the keys: it plays on. SEQ stops it.
4. In MENU, choose the note latch. Turn the split up to C4.
5. Press C4 and let go: it stays on. Keys below the split play as usual.
6. Press the orange encoder to let go of every latched note.

## Play two loops, draw a line and drop notes in a container

Tests: `walk_motion_sequencers.rs` `play_two_loops_at_once_and_put_a_note_in_one`,
`draw_a_line_play_it_take_some_back_and_wipe_it` and
`drop_notes_in_the_container_and_let_them_out`. Pictures: `walk-pairs`, `walk-line`,
`walk-bounce`.

1. Press SEQ and choose the paired loops. Hold C4: its loop plays. Hold E4 as well: its loop
   joins in step. Switch hold on and let go; a key now adds its loop or takes it away.
2. Press SHIFT, then keys: the notes go into the loop last pressed, at the cursor. SHIFT and the
   orange encoder choose what a second key does: join, replace or fill in.
3. Choose the drawn line. Turn the blue encoder to draw along and the second one to draw up and
   down, then hold a key to play it. SHIFT and orange start it with no key held; SHIFT and blue
   to the left take it back; a press on blue wipes the page, and the next brings it back.
4. Choose the bouncing notes. Press keys to drop notes in: each plays when it hits a side. Turn
   the rotation and the heaviness, or use SHIFT and blue to turn the container by hand. Turn
   shape to the end to let the notes out.

## 7. Mix four tracks

Test: `walk_mix.rs` `mix_four_tracks`. Pictures: `walk-mix`.

1. Press MIXER, then PLAY. Each strip shows its level moving and the name of the sound recorded
   on its track.
2. The four encoders, left to right, set the levels of tracks 1 to 4. SHIFT pans.
   SHIFT with T1 to T4 mutes a track.
3. T2 is the EQ (raise the high band), T3 the master effect, and T4 the master out with the
   drive.
4. SHIFT then MIXER shows the sound path and names whatever stops the sound.

Proven: each change is measured in the output.

## 8. Master and export

Test: `walk_export.rs` `master_and_export`. Pictures: `walk-export`.

1. In MIXER, set track 2 down, switch on the master effect and raise the drive.
2. Press MENU, then "Mixdowns: record what you hear, play, export" (the output key opens the
   same list). Press Record.
3. Press TAPE, then PLAY, and play to the end. Press STOP.
4. Back in Mixdowns, press "Stop recording": the mixdown is stored. Play it back.
5. Press Record again: it asks before recording over, and starts on No.
6. Use "Use mixdown 2 instead", then go back to mixdown 1.
7. Choose Export. Open a folder and press "Export here": the full path of the file is shown.
8. MENU, then "Export the four tracks as WAV files", then "Export here".
9. MENU, then "Mix down the tape and export it" does the whole mixdown in one press, offline.
10. MENU, then "Rename the last export".

Proven: every file is read back with an independent WAV reader.

- The mixdown export matches the offline render below -90 dB.
- Each track matches its tape track exactly.
- Nothing is written outside the chosen folder.
- An existing file is never replaced.

## Chop, remember, merge, resample and keep a sound on tape

Test: `walk_tape_tricks.rs` `chop_remember_merge_resample_and_keep_a_sound_on_tape`. Pictures:
`walk-tape-tricks`.

1. Record a take on track 1 and one on track 2. Go to the start and press PLAY.
2. Tap key 6: the tape repeats in time. Tap it again: it plays on.
3. Tap key 7 and turn the gray encoder down: the tape slows and memory 1 keeps the speed. Tap
   key 7 again: the speed is what it was.
4. MENU, then "Beat markers": the lines on the tape come closer. "On to the next beat marker"
   moves the head to one.
5. MENU, then "Lift the takes under the head on all tracks", then "Drop all that is lifted
   merged": the two takes are one, on one track.
6. Pick track 4. MENU, then "Resample everything heard", then PLAY, and STOP: the track holds
   what was heard.
7. In SYNTH press LIFT, then in TAPE press DROP: the sound is kept on the tape.
8. Press the output key. T3 turns to mixdown 2 (side B), T4 records, T2 completes, T1 plays.
   In the studio look open the list from MENU and tap its rows.

## Each track on outputs of its own

Test: `walk_channels_out.rs` `give_each_track_a_pair_of_its_own_and_come_back`. Pictures:
`walk-outs-hardware` and `walk-outs-studio`.

1. SHIFT, the output key, T1; or MENU, then System. Turn blue to the last setting, system.
2. Turn orange: on the system's default output it says to choose the output by name first.
3. Press orange for all settings, tap the interface, tap it again, and close the list.
4. Turn orange to 8: the display shows track 3 on 5-6. Turn on to 10: it is on 7-8, with the
   main out on 1-2. Turn back to 2.

Proven: the choice on the display is what the output carries; `channels_out.rs` reads the
channels back.

## Keep sounds in folders of your own

Tests in `walk_folders.rs`: `make_a_folder_fill_it_and_empty_it_again` by the keys, and
`the_same_by_tapping_where_the_list_covers_the_keys` in a tall window. Pictures:
`walk-folders-hardware` and `walk-folders-studio`.

1. SHIFT, then sound key 1. The first encoder turns through the folders, the saved sounds and the
   engines; the second picks a sound.
2. Pick a starting sound and press LIFT. SHIFT then T1, type a name, Done: the list shows the new
   folder, empty.
3. DROP puts a copy in it, and key 1 loads it. Dropped twice, the second copy takes the next free
   number, and the app says so.
4. SHIFT, key 1: the list opens on that folder. T3 names the sound, and the key that holds it
   follows. T4, then T4 again, deletes it; the key keeps playing what it has.
5. T2, then T2 again, deletes the folder. One with anything in it stays, and the app says what it
   holds.

Sounds saved before there were folders stay where they were, under "Saved sounds". Folders are
plain folders inside `sounds` in the data folder, so files can also be moved there by hand. What
else can go wrong (a folder removed outside the app, one that does not allow changes, a file that
cannot be read) is in `sound_folders.rs`, and the files themselves in reel-core's `folders.rs`.

## 9. Quit and come back

Tests in `quit_and_return.rs`:

- `quit_and_come_back` (pictures in `walk-return`);
- `quitting_while_recording_keeps_the_take`;
- `a_killed_app_loses_nothing`.

Quit and come back:

1. Record, set a mix and raise the EQ's low band.
2. Start recording a mixdown, then quit.
3. A plain launch reopens the same mode, page, mix, head position and track names, with the
   mixdown stored whole.

Quitting while recording keeps the take.

Killing the app mid-take and mid-mixdown: the next start recovers both, says so once, and leaves
no temporary files behind.

## Still unclear to a new user

These were found by the walks and are not yet resolved.

- Renaming the last export starts with the old name in the field, as every name field does, so
  the old name has to be erased first.
- The one-press mix-down runs on the window's thread: a long tape makes the window wait a moment.
- The step grid is the only place where taps on the screen picture enter steps. Everywhere else,
  keys do it.
- The tape's style and its speed range are the app's own choices where the hardware's are not
  known (see PARITY.md).
