# Parity

One row per behaviour of the hardware model this instrument follows (the newer model where the two differ). Row ids are neutral and stable; the wording is ours.

Status:

- `done`: built and proven by the test or measurement named in the proof column.
- `later`: not built in the first version; the note says why, and what of it is built.
- `out`: no equivalent on a computer, or outside an instrument app; the note says why.
- `differs`: done another way than the hardware; the note says how.

Where the hardware's behaviour is not known, the note gives the choice made (see the decisions). Proofs are test function names in `crates/*/tests`; the test `every_done_row_names_tests_that_exist` checks that each one exists.

## Counts

`just parity` prints how many rows and guide procedures have each status; the counts are not kept
here, so changes to the rows never collide over them.

## The official guide, procedure by procedure

Every procedure in the hardware's official field guide for the newer model, chapter by chapter, in function
words: the presses and what the guide says happens. **same** means the app does what the guide
says and a test drives those presses through the window in the hardware layout; **differs** says
how and why; **not built** names what is missing; **unconfirmed** marks presses the guide leaves
unclear, with what the app does; **out** marks presses that need a part a computer lacks (battery,
radio, power switch, USB modes, bootloader, tilt sensor). Every open procedure ends with the row
it belongs to in brackets. Page numbers are the guide's.

| Id | Guide: presses → result | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| G1 | Overview p.5: power switch (right side) up → unit starts, shows logo and firmware version, lands on tape screen | differs |  | No power switch: the window opens on the synth screen with the last session's sounds and tape [M15] |
| G2 | Overview p.5: power switch down → unit powers off; state is kept automatically | differs |  | No power switch: closing the window keeps everything, as M15 proves [M15] |
| G3 | Overview p.5: hold help → level meter LEDs show battery level | out |  | No battery (H10) [H10] |
| G4 | Overview p.6: synth or drum mode key, then keyboard → enter mode and hear the sounds as you play | same | `basics_a_mode_key_then_the_keys_play_its_sounds` |  |
| G5 | Overview p.6: REC (hold) + play keyboard → record what you play to tape | same | `rec_held_and_a_key_records_from_that_note` | Whether the guide means a key or PLAY with REC held is unclear; both record at once |
| G6 | Overview p.6: mixer key → adjust track levels and EQ of the mix | same | `basics_mixer_encoders_set_track_levels_and_shift_mutes` | EQ is T2 on the mixer |
| G7 | Help p.7: help → quick help overlay for the current screen | same | `help_held_shows_until_let_go_and_tapped_stays` | Help names each key's job; tapped, it stays |
| G8 | Help p.7: help + another key → more help on that key's topic | same | `help_then_any_control_says_what_it_does_and_does_nothing` | With help on, a press of any control says what it does in the current mode, with SHIFT if SHIFT is on, and does nothing; help names every key at once too |
| G9 | Help p.7: hold SHIFT + help → opens built-in user guide; T1-T4 and encoders navigate its sections | differs | `shift_and_help_open_the_menu` | SHIFT and help open MENU, a list of every task in words, not a built-in guide [H1] |
| G10 | Overview p.7: SHIFT + other key or encoder → secondary function: fine tuning, menus | same | `shift_tapped_then_an_encoder_works_with_one_pointer` |  |
| G11 | Overview p.7: T1 → synth/drum: engine screen; tape: track 1; mixer: mixer screen | same | `basics_t1_to_t4_change_meaning_with_the_mode` |  |
| G12 | Overview p.7: T2 → synth/drum: envelope; tape: track 2; mixer: equalizer | same | `basics_t1_to_t4_change_meaning_with_the_mode` |  |
| G13 | Overview p.7: T3 → synth/drum: FX; tape: track 3; mixer: master FX | same | `basics_t1_to_t4_change_meaning_with_the_mode` |  |
| G14 | Overview p.7: T4 → synth/drum: LFO; tape: track 4; mixer: master out | same | `basics_t1_to_t4_change_meaning_with_the_mode` |  |
| G15 | Overview p.8: turn blue/ochre/gray/orange encoder → changes the parameter drawn in the same color on screen | same | `basics_each_encoder_changes_its_own_parameter` |  |
| G16 | Overview p.8: SHIFT + turn encoder → usually fine tuning of that parameter | differs |  | SHIFT and an encoder reach a second row of parameters on most screens rather than a finer step [U4] |
| G17 | Overview p.8: tap encoder → usually confirm, return to default, or extra feature | differs |  | A tap confirms a chooser and zooms the sampler and tape; it does not return a value to its default [A3] |
| G18 | Overview p.8: SHIFT + tap encoder → further shifted feature (varies per screen; unclear) | unconfirmed |  | The guide's shifted tap varies per screen and is not listed [U4] |
| G19 | Overview p.9: keys 1-8 (synth or drum mode) → load stored preset slot 1-8 (engine, envelope, FX, LFO together) | same | `basics_keys_1_to_8_load_their_sounds` |  |
| G20 | Overview p.9: SHIFT + key 1-8 → preset browser: blue encoder picks engine, ochre picks preset | same | `basics_shift_and_a_sound_key_open_the_sound_list` | A list of the starting and saved sounds; the same key confirms |
| G21 | Overview p.9: hold SHIFT + DROP (with a preset loaded) → randomize the preset | differs |  | Randomise is a MENU row: DROP keeps its tape job here [M11] |
| G22 | Overview p.10: hold key 1-8 for two seconds → saves a snapshot of the sound to the snapshot folder, named by date; saving overlay | same | `basics_holding_a_sound_key_saves_the_sound` |  |
| G23 | Overview p.10: SHIFT + key 1-8, browse to snapshot folder → browse your saved snapshots | same | `basics_shift_and_a_sound_key_open_the_sound_list` | Saved sounds are listed under the starting ones |
| G24 | Overview p.10: SHIFT + T1 (in preset browser) → create a new user folder | not built |  | No user folders [F4] |
| G25 | Overview p.10: LIFT then DROP (in preset browser) → copy and paste user presets between folders | not built |  | No copying between folders [F4] |
| G26 | Overview p.10: T1-T4 + encoders (in preset browser) → rename or delete user presets and folders; folder must be empty to delete | differs |  | Renaming and deleting saved sounds is in MENU [U6] |
| G27 | Synth p.11: synth mode key → enter synth mode; engine shown under T1 | same | `basics_a_mode_key_then_the_keys_play_its_sounds` |  |
| G28 | Synth p.11: SHIFT + T1 → engine browser; blue encoder scrolls the list | same | `basics_shift_and_t1_choose_the_engine_and_t1_confirms` |  |
| G29 | Synth p.11: T1 or tap blue encoder (in engine browser) → confirm engine choice (changes engine only, not the other modules) | same | `basics_shift_and_t1_choose_the_engine_and_t1_confirms` |  |
| G30 | Synth p.12: guitar-amp engine encoders → blue volume, ochre compressor, gray tone, orange overdrive; tap any = show value | not built |  | This engine [E13] |
| G31 | Synth p.12: input key, blue encoder, input key (amp engine) → choose and confirm the audio input source the amp processes | not built |  | This engine [E13] |
| G32 | Synth p.12: T2 (on amp screen) → opens the tuner | not built |  | This engine [M7] |
| G33 | Synth p.13: stacked-wave cluster engine encoders → blue wave number, ochre wave envelope, gray spread, orange unison-style amount (coined label; unclear) | same | `the_wave_stack_picture_shows_each_value_in_its_colour`; `the_oscillator_engine_screens_fit_at_every_size`; `tapping_an_engine_encoder_names_its_value` | The unison-style amount is each wave's own slow wander in pitch |
| G34 | Synth p.13: digital wave-shaper engine encoders → blue wave shaper, ochre octave, gray detune and ring mod, orange digital amount; tap any = value pop-up | same | `the_wave_shaper_picture_shows_each_value_in_its_colour`; `the_oscillator_engine_screens_fit_at_every_size`; `tapping_an_engine_encoder_names_its_value` | Detune and ring modulation share one turn. A tap names the value and what it does on the status line; the value itself is always shown |
| G35 | Synth p.14: filtered dual-wave engine encoders → blue waveform, ochre modulation, gray filter cutoff, orange filter resonance | same | `the_dual_wave_screen_shows_what_is_playing_and_changes_as_it_plays`; `the_dual_wave_screen_fits_at_every_size` |  |
| G36 | Synth p.14: digital bit-pattern engine encoders → blue filter, ochre wave number, gray wave modifier, orange noise | same | `the_bit_pattern_picture_shows_each_value_in_its_colour`; `the_oscillator_engine_screens_fit_at_every_size`; `tapping_an_engine_encoder_names_its_value` |  |
| G37 | Synth p.15: wave engine with chorus encoders → blue wave type and length, ochre filter, gray phase, orange chorus; tap any = value pop-up | same | `the_spectral_wave_picture_shows_each_value_in_its_colour`; `the_oscillator_engine_screens_fit_at_every_size`; `tapping_an_engine_encoder_names_its_value` | A tap names the value and what it does on the status line; the value itself is always shown |
| G38 | Synth p.15: dual-oscillator subtractive engine encoders → blue envelope crossfader, ochre waveform, gray envelope, orange cross modulation | same | `the_two_layer_picture_shows_each_row_in_its_colours`; `the_layered_engine_screens_fit_at_every_size`; `shift_turns_and_explains_the_second_layer_and_the_filter` | What each value does beyond its name is unconfirmed; chosen: see E8 |
| G39 | Synth p.15: hold SHIFT + encoders (dual-oscillator engine) → second oscillator and filter: blue frequency, ochre waveform, gray envelope, orange filter cutoff | same | `shift_turns_and_explains_the_second_layer_and_the_filter`; `the_second_row_shows_pitch_wave_shape_and_cutoff_in_words`; `the_two_layer_picture_shows_each_row_in_its_colours` | What each value does beyond its name is unconfirmed; chosen: see E8 |
| G40 | Synth p.16: FM engine encoders → blue FM amount, ochre frequency, gray topology, orange detune; tap any = value pop-up | same | `basics_the_fm_engine_s_encoders_are_named_as_in_the_guide` |  |
| G41 | Synth p.16: phase distortion engine encoders → blue phase shift, ochre distortion amount, gray phase filter, orange phase tilt | same | `basics_each_built_engine_names_and_turns_its_encoders_as_in_the_guide` | Phase shift, distortion, phase filter, phase tilt |
| G42 | Synth p.17: pulse engine encoders → blue filter, ochre amplitude, gray second pulse, orange modulation | same | `the_pulse_pair_picture_shows_each_value_in_its_colour`; `the_oscillator_engine_screens_fit_at_every_size`; `tapping_an_engine_encoder_names_its_value` |  |
| G43 | Synth p.17: sampler engine encoders → blue start, ochre loop in, gray loop out, orange end; tap = zoom on that point | same | `basics_each_built_engine_names_and_turns_its_encoders_as_in_the_guide` | Start, loop in, loop out, end; a tap zooms |
| G44 | Synth p.17: SHIFT + sampler engine encoders → blue direction, ochre fine tune, gray loop fade, orange gain; SHIFT + tap ochre = finer tune | same | `basics_each_built_engine_names_and_turns_its_encoders_as_in_the_guide` | Direction, fine tune, loop fade, gain |
| G45 | Synth p.18: physical string engine encoders → blue tension, ochre decay, gray detune, orange impulse | same | `basics_each_built_engine_names_and_turns_its_encoders_as_in_the_guide` | Tension, impulse decay, detune, impulse type |
| G46 | Synth p.18: noisy analog-voltage engine encoders → blue modulation, ochre ground noise, gray phase filter, orange detune | same | `the_noisy_saws_picture_shows_each_value_in_its_colour`; `the_layered_engine_screens_fit_at_every_size` | The older guide names the first two ampere modulation and induction wave shaper; the newer names are used. What each value does is unconfirmed; chosen: see E9 |
| G47 | Synth p.19: vocoder engine encoders → blue waveform, ochre formant, gray bands, orange mix; modulator is the current input source (not resample) | not built |  | This engine [E12] |
| G48 | Synth p.20: play keyboard (sampler engine) → chromatic playback from start point, loops region if enabled, plays to end on release | same | `sample_a_sound_and_play_it_on_keys` |  |
| G49 | Synth p.20: hold SHIFT (sampler main view) → shows play direction, tuning, loop fade, gain and whole stereo waveform | same | `basics_each_built_engine_names_and_turns_its_encoders_as_in_the_guide` |  |
| G50 | Synth p.20: tap any encoder (sampler) → zoomed view around that point for exact zero positions; tap again to exit | same | `sample_a_sound_and_play_it_on_keys` |  |
| G51 | Sampling and input p.21: synth key with sampler engine, then input key → recording standby screen with microphone as input | same | `sample_a_sound_and_play_it_on_keys` | The computer's chosen input in place of the microphone |
| G52 | Sampling and input p.21: gray / orange encoder (standby) → set threshold and gain | differs |  | The input screen sets gain; there is no threshold [A5] |
| G53 | Sampling and input p.21: hold any keyboard key and speak into mic → records a sample; recording banner with seconds scale 0-6 (unclear limit) | same | `sample_a_sound_and_play_it_on_keys` |  |
| G54 | Sampling and input p.21: release key, then play keyboard → sample plays across the keyboard | same | `sample_a_sound_and_play_it_on_keys` |  |
| G55 | Sampling and input p.21: encoders after sampling → trim start and end points | same | `sample_a_sound_and_play_it_on_keys` |  |
| G56 | Envelope p.22: T2 (synth mode) → ADSR envelope: blue attack, ochre decay, gray sustain, orange release | same | `basics_t2_is_the_envelope_and_shift_its_play_settings` |  |
| G57 | Envelope p.22: hold SHIFT on envelope screen → play mode settings: blue play mode (poly etc.), ochre portamento, gray bend range, orange volume | same | `basics_t2_is_the_envelope_and_shift_its_play_settings` |  |
| G58 | Effects p.23: T3 (synth or drum) → FX screen; adds the selected effect, one at a time | same | `basics_t3_and_t4_switch_the_effect_and_modulator_on_and_off` |  |
| G59 | Effects p.23: SHIFT + T3, blue encoder, T3 → effect browser, scroll, confirm effect | same | `basics_t3_and_t4_switch_the_effect_and_modulator_on_and_off` |  |
| G60 | Effects p.23: T3 again → toggle the effect on/off | same | `basics_t3_and_t4_switch_the_effect_and_modulator_on_and_off` |  |
| G61 | Effects p.23: mixer key, then T3 → master effect on main mix; not recorded to tape, captured in mixdown | same | `mixer_track_and_master_levels_change_what_is_heard` | The master effect is on the mix, not on the tape |
| G62 | Effects p.23: pitch-shifting delay encoders → blue frequency, ochre delay, gray feedback, orange sideband | same | `the_sideband_delay_screen_moves_a_climb_its_repeats_and_their_direction` | The guide gives only the four names; repeats move in Hz, see X8 |
| G63 | Effects p.24: delay encoders → blue range, ochre speed, gray feedback, orange level | same | `basics_each_built_effect_and_modulator_turns_its_encoders` | Delay |
| G64 | Effects p.24: phaser encoders → blue frequency, ochre feedback, gray speed, orange depth | same | `the_phaser_screen_moves_its_notches_their_peaks_a_wave_and_a_swing` |  |
| G65 | Effects p.25: 3D feedback-plate encoders → blue x size, ochre y size, gray z feedback, orange mix | same | `the_feedback_plate_screen_moves_two_sides_a_stack_and_a_mix_meter` |  |
| G66 | Effects p.25: large-space reverb encoders → blue distance, ochre gate, gray color, orange mix | same | `the_gated_space_picture_draws_a_listener_a_gate_and_a_mix_meter` |  |
| G67 | Effects p.26: dual resonant filter encoders → blue low frequency, ochre filter follow, gray feedback, orange high frequency | same | `the_dual_filter_screen_moves_two_edges_their_peaks_and_a_lifted_band` | Labelled low and high on screen; the fourth control and follow are chosen, see X4 |
| G68 | Effects p.26: telephone-line encoders → blue tone, ochre codec degradation, gray baud, orange telemetry | same | `the_voice_codec_screen_moves_a_band_a_wave_its_symbols_and_the_data` | The guide gives only the four names; what each does is chosen, see X5 |
| G69 | Effects p.27: hard-hitting low-pass encoders → blue frequency, ochre punch, gray rounds, orange power | same | `the_dynamic_low_pass_screen_moves_a_cutoff_an_opening_a_corner_and_a_wave`; `a_hit_opens_the_cutoff_by_the_punch_and_it_falls_back_in_60_ms` | The guide gives only the four names; what punch and rounds do is chosen, see X13 |
| G70 | Effects p.27: coil reverb encoders → blue tone, ochre turns, gray damping, orange mix | same | `the_coil_reverb_screen_moves_a_bar_a_coil_a_tail_and_a_mix_meter` |  |
| G71 | Effects p.28: rate and bit reducer encoders → blue rate, ochre bits, gray model, orange mix | same | `the_bit_reducer_screen_moves_its_samples_bits_converter_and_mix_meter` | The guide does not say what model chooses; see X11 |
| G72 | Modulators p.29: T4 (synth or drum) → add LFO to the sound; T4 again toggles it on/off | same | `basics_t3_and_t4_switch_the_effect_and_modulator_on_and_off` |  |
| G73 | Modulators p.29: SHIFT + T4 → LFO browser to change LFO type | same | `basics_t3_and_t4_switch_the_effect_and_modulator_on_and_off` |  |
| G74 | Modulators p.29: random LFO encoders → blue speed, ochre amount, gray destination, orange envelope; tap orange = pick parameter | not built |  | This modulator; value, tremolo and velocity are built [L3] |
| G75 | Modulators p.30: element LFO, blue encoder → select source: tilt/g-force, external input, envelope (T2), sum of main out | not built |  | This modulator; value, tremolo and velocity are built [L2] |
| G76 | Modulators p.30: element LFO ochre / gray / orange encoders → amount, destination (engine, envelope, FX, main), parameter; tap orange = parameter (gain shown) | not built |  | This modulator; value, tremolo and velocity are built [L2] |
| G77 | Modulators p.30: SHIFT + input key (for element LFO) → input screen: choose input, set gain, tune radio | not built |  | This modulator; value, tremolo and velocity are built [L2] |
| G78 | Modulators p.30: tilt or shake the unit (element LFO, g-force source) → modulates the chosen parameter | out |  | No tilt or motion sensor in a computer (H9); the other sources are L2 [L2] |
| G79 | Modulators p.31: SHIFT + T4, pick MIDI LFO, encoders → blue/ochre/gray/orange assign parameter for incoming MIDI CC 1-4 | not built |  | This modulator; value, tremolo and velocity are built [L6] |
| G80 | Modulators p.31: SHIFT + encoders (MIDI LFO) → destination 1-4 for each CC | not built |  | This modulator; value, tremolo and velocity are built [L6] |
| G81 | Modulators p.32: tremolo LFO encoders → blue speed, ochre pitch amount, gray volume level, orange pitch envelope; negative values invert | same | `basics_each_built_effect_and_modulator_turns_its_encoders` | Tremolo |
| G82 | Modulators p.32: SHIFT + blue / SHIFT + orange (tremolo LFO) → fine speed / LFO shape (sine, saw, exp, square, blip) | not built |  | This modulator; value, tremolo and velocity are built [L1] |
| G83 | Modulators p.33: value LFO encoders → blue speed, ochre amount, gray destination, orange parameter; destination synced to notes or free (internal tempo) | same | `basics_each_built_effect_and_modulator_turns_its_encoders` | Value |
| G84 | Modulators p.33: tap blue (value LFO) → change shape: square, ramp, saw, sine | not built |  | This modulator; value, tremolo and velocity are built [L1] |
| G85 | Modulators p.33: SHIFT + blue / tap orange (value LFO) → fine speed / select parameter | not built |  | This modulator; value, tremolo and velocity are built [L1] |
| G86 | Modulators p.34: velocity LFO encoders → blue destination amount, ochre volume amount, gray destination, orange parameter; key velocity drives it | same | `basics_each_built_effect_and_modulator_turns_its_encoders` | Velocity |
| G87 | Drum p.35: drum mode key → enter drum mode; T1-T4 and keys 1-8 active (T1 engine, T2 envelope, T3 FX, T4 LFO) | same | `basics_a_mode_key_then_the_keys_play_its_sounds` |  |
| G88 | Drum p.35: SHIFT + key 1-8, encoders, key 1-8 → kit browser (blue engine, ochre kit), confirm with 1-8 | not built |  | The drum sampler's kits browser and the drum synth [D1] |
| G89 | Drum p.36: press a keyboard key, set in point, set out point, press same key again → assigns that slice of the sample to the key | same | `sample_a_sound_and_play_it_on_keys` | Slices on the drum sampler |
| G90 | Drum p.36: drum sampler encoders → blue tuning, ochre in point, gray out point, orange play mode | not built |  | The drum sampler's kits browser and the drum synth [D1] |
| G91 | Drum p.36: tap blue / ochre / gray (drum sampler) → fine tuning / in point zoom / out point zoom; tap again exits zoom | not built |  | The drum sampler's kits browser and the drum synth [D1] |
| G92 | Drum p.36: SHIFT + drum sampler encoders → blue direction, ochre panning, gray fade amount, orange gain | not built |  | The drum sampler's kits browser and the drum synth [D5] |
| G93 | Drum p.36: SHIFT + tap ochre / gray (drum sampler) → stereo L+R or stacking A+B / attack-release | not built |  | The drum sampler's kits browser and the drum synth [D5] |
| G94 | Drum p.37: dual-oscillator drum synth encoders → blue pitch, ochre waveform, gray envelope, orange cross modulation (first oscillator) | not built |  | The drum sampler's kits browser and the drum synth [D7] |
| G95 | Drum p.37: hold SHIFT + encoders (drum synth) → second oscillator and filter: pitch, waveform, envelope, filter cutoff | not built |  | The drum sampler's kits browser and the drum synth [D7] |
| G96 | Drum p.38: T2 (drum mode) → transient envelope: blue attack, ochre gain, gray release, orange timing | differs |  | Attack, gain, release and timing are the drum sampler's own encoders on T1; T2 is the envelope as in synth mode [D6] |
| G97 | Tape p.39: tape mode key → enter tape mode; T1-T4 = tracks, keys 1-8 = tape tricks, edit keys active; REC/PLAY/STOP always active | same | `tape_t_keys_pick_the_track`; `tape_keys_1_2_3_and_5_loop_and_reverse` |  |
| G98 | Tape p.39: pick sound, tape key, T1-T4 → select the track to record on; find an empty spot | same | `tape_t_keys_pick_the_track` |  |
| G99 | Tape p.39: orange encoder → set recording level | same | `tape_orange_sets_the_record_level` |  |
| G100 | Tape p.39: hold REC + play keyboard, then STOP → records the take; stop when done, rewind and play to listen | same | `rec_held_and_a_key_records_from_that_note` | Whether "hold record and start playing" means a key or PLAY is unclear; both record at once |
| G101 | Tape p.39: tape screen encoders → blue scrub, ochre loop out point, gray tape speed, orange recording level | same | `tape_blue_scrubs_and_with_shift_slides_the_take`; `tape_ochre_moves_loop_out_and_with_shift_loop_in`; `tape_gray_changes_the_speed_and_with_shift_steps_it`; `tape_orange_sets_the_record_level` | Ochre moved the zoom before; a tap on ochre zooms now |
| G102 | Tape p.39: SHIFT + tape screen encoders → blue slide a take, ochre loop in point, gray tape speed %, orange recording pan | differs | `tape_blue_scrubs_and_with_shift_slides_the_take`; `tape_ochre_moves_loop_out_and_with_shift_loop_in` | Slide, loop in and speed steps as the guide says; SHIFT and orange is a finer record level, not record pan: the tape records the keys in stereo as they are [T8] |
| G103 | Tape p.40: REC → record | same | `tape_rec_play_stop_record_play_and_stop` | What a tap of REC alone does is unclear in the guide; here it arms (U3) |
| G104 | Tape p.40: PLAY → play | same | `tape_rec_play_stop_record_play_and_stop` |  |
| G105 | Tape p.40: STOP → stop | same | `tape_rec_play_stop_record_play_and_stop` |  |
| G106 | Tape p.40: left / right arrows → rewind / fast-forward tape; also octave shift | same | `tape_arrows_rewind_and_wind_and_change_octaves_elsewhere` |  |
| G107 | Tape p.40: LIFT → lift (erase) a take | same | `tape_lift_drop_split_and_their_shift_presses` |  |
| G108 | Tape p.40: DROP → place the last lifted take stored in memory | same | `tape_lift_drop_split_and_their_shift_presses` |  |
| G109 | Tape p.40: SPLIT → split a take | same | `tape_lift_drop_split_and_their_shift_presses` |  |
| G110 | Tape p.40: tape key + left arrow (unclear: may be SHIFT) → undo | unconfirmed | `tape_key_and_the_arrows_undo_and_redo` | The picture leaves it unclear whether the tape key or SHIFT goes with the arrow; the tape key does here [T24] |
| G111 | Tape p.40: tape key + right arrow (unclear: may be SHIFT) → redo | unconfirmed | `tape_key_and_the_arrows_undo_and_redo` | As above [T24] |
| G112 | Tape p.40: key 1 → loop in: sets loop in point | same | `tape_keys_1_2_3_and_5_loop_and_reverse` |  |
| G113 | Tape p.40: key 2 → loop out: sets loop out point | same | `tape_keys_1_2_3_and_5_loop_and_reverse` |  |
| G114 | Tape p.40: key 3 → loop on/off toggle | same | `tape_keys_1_2_3_and_5_loop_and_reverse` |  |
| G115 | Tape p.40: key 4 → break: stops the tape | unconfirmed | `break_held_ends_on_let_go_and_tapped_stays` | The guide says only that break stops the tape; here the tape runs on silently in time while it is held, and comes back in place [T31] |
| G116 | Tape p.40: key 5 → reverse tape direction | same | `tape_keys_1_2_3_and_5_loop_and_reverse` |  |
| G117 | Tape p.40: key 6 → chop: tempo-locked repeat effect | not built |  | Chop [T33] |
| G118 | Tape p.40: key 7 → memo 1: memorize parameters | not built |  | Memories [T34] |
| G119 | Tape p.40: key 8 → memo 2: memorize parameters | not built |  | Memories [T34] |
| G120 | Tape p.41: SHIFT + REC → arm recording | same | `tape_shift_and_rec_arm_then_play_counts_in` |  |
| G121 | Tape p.41: PLAY while recording is armed → count-in based on current tempo, then records | same | `tape_shift_and_rec_arm_then_play_counts_in` |  |
| G122 | Tape p.41: SHIFT + PLAY → play in reverse | same | `tape_shift_and_play_plays_backwards` |  |
| G123 | Tape p.41: SHIFT + STOP → tape grid resolution, 1 bar down to 8th notes, based on tempo | not built |  | The tape's beat grid [T28] |
| G124 | Tape p.41: SHIFT + LIFT → lift all four tracks within the active loop | same | `tape_lift_drop_split_and_their_shift_presses` |  |
| G125 | Tape p.41: SHIFT + DROP → merge drop: drops lifted takes onto one track, merged | not built |  | Merge drop: SHIFT and DROP drops as DROP does [T27] |
| G126 | Tape p.41: SHIFT + SPLIT → join two nearby takes on the same track | same | `tape_lift_drop_split_and_their_shift_presses` |  |
| G127 | Tape p.41: SHIFT + left / right arrow → jump between beat markers | differs |  | SHIFT and the arrows move the loop by its length; beat markers are not built [T28] |
| G128 | Tape p.41: SHIFT + synth key / SHIFT + drum key → revert preset: discard changes to the active sound | same | `tape_shift_and_a_mode_key_reverts_the_sound` |  |
| G129 | Tape p.42: SHIFT + tape key → tape browser: blue tape style, ochre tape (up to 8 tapes) | differs | `tape_shift_and_tape_open_the_tapes` | The tapes are a list: tap one to load it; New, Rename, Erase and the style are rows, not encoder taps [T38] |
| G130 | Tape p.42: tap blue / ochre / gray / orange (tape browser) → rename / load / new / erase-delete tape | differs | `tape_shift_and_tape_open_the_tapes` | As above [T38] |
| G131 | Tape p.42: tape style choice → studio 4-track, vintage 4-track (slowest speed), portable cassette 4-track, small magneto-optical disc; each 6 min, 4 stereo tracks | differs |  | Tape styles are named for their sound, not for machines; one length [T6] |
| G132 | Mixer p.43: mixer key, then T1 → mixer: blue/ochre/gray/orange = track 1-4 level; tap = mute track | same | `basics_mixer_encoders_set_track_levels_and_shift_mutes` | A tap does not mute; SHIFT and T1-T4 do |
| G133 | Mixer p.43: SHIFT + mixer encoders → track 1-4 pan | same | `basics_shift_and_the_mixer_encoders_pan_the_tracks` |  |
| G134 | Mixer p.43: SHIFT + T1-T4 (mixer) → mute the track | same | `basics_mixer_encoders_set_track_levels_and_shift_mutes` |  |
| G135 | Mixer p.44: T2 (mixer) → 3-band EQ: blue low, ochre mid, gray high, orange EQ amount | same | `basics_t1_to_t4_change_meaning_with_the_mode` |  |
| G136 | Mixer p.44: tap blue / ochre / gray / orange (EQ) → toggle low / mid / high / whole EQ | differs |  | A tap does not switch an EQ band; the amount turns the whole EQ [K4] |
| G137 | Mixer p.44: T3 (mixer) → master effect, same effects as synth/drum, on main mix | same | `basics_t1_to_t4_change_meaning_with_the_mode` |  |
| G138 | Mixer p.45: T4 (mixer) → master out: blue left volume, ochre right volume, gray drive, orange release | same | `mixer_track_and_master_levels_change_what_is_heard` |  |
| G139 | Mixer p.45: SHIFT + blue / ochre (master out) → stereo link left/right | differs |  | No stereo link [K6] |
| G140 | Mixer p.46: SHIFT + mixer key → sound path overview; warning symbol where a critical level is zero | same | `basics_shift_and_the_mixer_key_show_the_sound_path` |  |
| G141 | Sequencers p.47: sequencer key → toggle the selected sequencer on/off | same | `run_a_sequencer_and_record_it_to_tape` |  |
| G142 | Sequencers p.47: SHIFT + sequencer key, blue encoder, tap blue or sequencer key → sequencer browser, select type, enable it | same | `run_a_sequencer_and_record_it_to_tape` |  |
| G143 | Sequencers p.48: arpeggiator encoders → blue note value, ochre trigger mode, gray trigger pattern, orange hold | unconfirmed | `sequencers_the_arpeggiators_encoders_and_shift_row`; `the_note_value_sets_the_spacing`; `trigger_modes_decide_when_it_starts_again`; `the_order_and_octaves_shape_the_pattern` | The guide names the gray encoder 'trigger pattern', as on the note loop; here it is the order the keys play in, and ochre's modes are our reading of their names [Q8] |
| G144 | Sequencers p.48: SHIFT + arpeggiator encoders → blue note length, ochre type, gray pause/skip, orange swing | unconfirmed | `sequencers_the_arpeggiators_encoders_and_shift_row`; `the_note_length_runs_from_one_clock_to_sixty_four`; `rests_and_skips_leave_out_every_nth_step` | Length is 1 to 64 ticks, 24 to the beat; the guide does not say what 'type' is: here it is the octave range, 1 to 4; pause is a rest, skip passes over a note [Q8] |
| G145 | Sequencers p.48: looping step sequencer encoders → blue note value, ochre swing, gray trigger pattern, orange hold; tap blue = manual mode | same | `sequencers_the_note_loops_encoders_manual_mode_and_shift_row`; `the_note_value_moves_the_note_loop_from_its_next_step`; `in_manual_mode_each_key_plays_the_next_note_from_that_key` | Manual mode: each key plays the next note |
| G146 | Sequencers p.48: SHIFT + looping step sequencer → gray rotate pattern, orange direction | same | `sequencers_the_note_loops_encoders_manual_mode_and_shift_row`; `directions_and_triggers_order_the_notes` |  |
| G147 | Sequencers p.49: two-player finger sequencer encoders (synth and drum) → blue move cursor, ochre swing, gray pattern length, orange hold | not built |  | This sequencer; four are built [Q6] |
| G148 | Sequencers p.49: SHIFT + finger sequencer → blue erase notes, orange play mode | not built |  | This sequencer; four are built [Q6] |
| G149 | Sequencers p.50: hold/latch sequencer encoders → blue break point, ochre mono/poly, gray transpose, orange hold; tap orange = clear | unconfirmed | `sequencers_the_note_latchs_encoders_and_clear`; `the_latch_keeps_keys_on_and_plays_keys_below_the_split_as_usual`; `one_voice_keeps_the_newest_and_hold_off_lets_go_with_the_keys` | The guide does not explain the break point: here it is a keyboard split, and keys below it play as usual [Q9] |
| G150 | Sequencers p.50: pattern grid sequencer encoders → blue move cursor, ochre swing, gray pattern length, orange hold | same | `sequencers_the_step_grids_encoders_and_shift_row`; `the_step_grid_shift_row_erases_moves_and_chooses_what_plays` |  |
| G151 | Sequencers p.50: SHIFT + pattern grid sequencer → blue erase notes, ochre offset notes, gray move section, orange play mode | same | `sequencers_the_step_grids_encoders_and_shift_row`; `the_step_grid_shift_row_erases_moves_and_chooses_what_plays`; `the_grid_plays_the_section_from_its_start` | Offset moves the notes of the played section in time, wrapping inside it |
| G152 | Sequencers p.51: drawing sequencer encoders → blue draw x, ochre draw y, gray move x, orange move y | not built |  | This sequencer; four are built [Q7] |
| G153 | Sequencers p.51: SHIFT + drawing sequencer → blue erase, ochre use divider, gray use grid, orange hold | not built |  | This sequencer; four are built [Q7] |
| G154 | Sequencers p.51: bouncing-ball sequencer encoders → blue rotation speed, ochre heaviness, gray shape, orange bounciness; tap blue = manual mode | not built |  | This sequencer; four are built [Q5] |
| G155 | Tempo p.52: metronome/tempo key → tempo screen | same | `basics_the_tempo_key_and_blue_set_the_bpm` |  |
| G156 | Tempo p.52: blue encoder or tap blue → set song BPM / tap tempo; SHIFT + blue = fine BPM | same | `basics_the_tempo_key_and_blue_set_the_bpm` |  |
| G157 | Tempo p.52: ochre encoder → sync mode: free, beat match, MIDI sync, pocket-device sync | differs |  | Free and MIDI clock only [C6] |
| G158 | Tempo p.52: gray encoder → tape speed (link shows BPM and tape speed coupled) | differs |  | Tape speed is on the tape screen's gray encoder [C1] |
| G159 | Tempo p.52: orange encoder / tap orange → metronome level / metronome on-off | same | `basics_the_tempo_key_and_blue_set_the_bpm` | Metronome level and on/off |
| G160 | Tempo p.52: left / right arrows (tempo screen) → nudge tempo | not built |  | Nudging the tempo [C1] |
| G161 | Tempo p.53: SHIFT + ochre (pocket sync) → switch to 1/16 sync pulse; output splits into sync (L) and audio (R) | not built |  | Sync pulse out [C6] |
| G162 | MIDI and COM p.53: ochre to MIDI sync → follow external clock; tape speed follows if linked | differs |  | MIDI clock is followed (C5) when chosen in settings, not with ochre on the tempo screen [C5] |
| G163 | Sampling and input p.54: input key → toggle the input source on/off or prepare sampling | same | `sample_a_sound_and_play_it_on_keys` |  |
| G164 | Sampling and input p.54: SHIFT + input key → input screen | differs |  | SHIFT and the input key list WAV files to load [A6] |
| G165 | Sampling and input p.54: input screen encoders → blue source (mic/line, FM radio, USB audio, resample), ochre stereo/mono or radio freq, gray threshold, orange gain | differs |  | The computer's input and gain; no radio [A6] |
| G166 | Sampling and input p.54: tap ochre (input screen) → auto scan FM radio | out |  | No radio receiver (H7) [H7] |
| G167 | Output and COM p.55: output (COM) key → output screen; T1-T4 operate it; blue encoder selects mixdown or radio | same | `mixing_down_from_the_menu_writes_a_file_with_the_sound_in_it` | The output key lists mixdowns |
| G168 | Output and COM p.55: T4 (mixdown) → start capturing; then go anywhere and play | same | `mixing_down_from_the_menu_writes_a_file_with_the_sound_in_it` |  |
| G169 | Output and COM p.55: T2 (mixdown) → stop / complete the mixdown | same | `mixing_down_from_the_menu_writes_a_file_with_the_sound_in_it` |  |
| G170 | Output and COM p.55: T3 (mixdown) → switch side A/B to prepare another recording | not built |  | Sides A and B [O1] |
| G171 | Output and COM p.55: T1 (mixdown) → play the mixdown | same | `mixing_down_from_the_menu_writes_a_file_with_the_sound_in_it` |  |
| G172 | Output and COM p.56: T1 or blue (FM transmit) → toggle transmit on (live)/off | out |  | No radio transmitter (H7) [O4] |
| G173 | Output and COM p.56: T2 + ochre (FM transmit) → pick frequency / fine tune | out |  | No radio transmitter (H7) [O4] |
| G174 | Output and COM p.56: T3 or tap gray (FM transmit) → sync frequency with a nearby paired radio | out |  | No radio transmitter (H7) [O4] |
| G175 | Output and COM p.57: SHIFT + output key → COM screen | differs | `shift_and_the_output_key_open_settings` | SHIFT and the output key open settings [N7] |
| G176 | MIDI and COM p.57: tap blue (COM) → advertise as Bluetooth LE MIDI device | differs |  | The system pairs Bluetooth MIDI devices (on macOS in Audio MIDI Setup) and they then show as MIDI ports; the app does not advertise itself [H6] |
| G177 | Output and COM p.57: tap orange (COM) → toggle USB charging (reduces USB noise) | out |  | No USB charging: the computer powers itself (N5) [N5] |
| G178 | Output and COM p.57: T1 (COM) → system settings; T1 again goes back | differs | `shift_and_the_output_key_open_settings` | Settings list [N8] |
| G179 | MIDI and COM p.57: T2 (COM) → control: unit becomes a MIDI controller keyboard | not built |  | Controller mode is not built [N3] |
| G180 | MIDI and COM p.57: T3 (COM) → list connected USB/BLE MIDI devices; SHIFT + COM to return | differs |  | MIDI devices are listed in settings [N7] |
| G181 | Output and COM p.57: T4 (COM) → MTP file transfer to a computer | out |  | No file transfer mode: the files are on the computer already (N4) [N4] |
| G182 | Output and COM p.57: hold SHIFT + T4 (COM) → disk mode (mass storage); eject before unplugging | out |  | No disk mode: the files are on the computer already (N4) [N4] |
| G183 | Output and COM p.58: blue encoder / other encoders (settings) → select setting / change parameter and value | not built |  | The settings are a list: the arrows pick a row and change its value; the guide's settings are N8, N9, N10 [N8] |
| G184 | Output and COM p.58: keyboard settings → velocity, detune cents, detune notes | not built |  | Computer-key and touch velocity are on the settings page; detuning is not built [N8] |
| G185 | Output and COM p.59: system settings → brightness, country, input, power off, count in on/off, USB mode (2, 8, 10 channels) | differs |  | Count-in on or off is in MENU [O5] |
| G186 | Output and COM p.59: power switch off with power-off set to delayed → countdown; flip switch back to abort, COM for instant off | out |  | No power switch: closing the window keeps everything [M15] |
| G187 | MIDI and COM p.60: MIDI settings → out channel, filters for clock, notes, other, song position origin | differs |  | MIDI input, channel and output are in settings [N9] |
| G188 | Output and COM p.60: clock / battery / monitor settings → set date-time; battery percent and input limit; MIDI monitor | not built |  | Date and time are the computer's; no battery (H10); the MIDI monitor is not built [N10] |
| G189 | MIDI and COM p.61: control screen encoders → blue MIDI channel 1-16, ochre encoders relative/absolute, gray octave | not built |  | Control mode [N3] |
| G190 | MIDI and COM p.61: list screen encoders → blue device, ochre parameter (clock, notes, other, timestamp), orange value | not built |  | MIDI devices are listed in settings; per-device clock, note and timestamp filters are not built [N9] |
| G191 | Output and COM p.62: tap orange (disk mode/MTP) → eject | out |  | No disk mode to eject (N4) [N4] |
| G192 | Output and COM p.62: connect, hold SHIFT + COM, press T4 → MTP mode for importing/exporting presets | out |  | No file transfer mode: sounds are files on the computer (N4) [N4] |
| G193 | Output and COM p.62: connect, hold SHIFT + COM, keep SHIFT, press T4 → disk mode; snapshots stored as audio files | out |  | No disk mode: the files are on the computer already (N4) [N4] |
| G194 | Output and COM p.70: hold COM while switching power on → bootloader | out |  | No bootloader: the app is updated as an app [H13] |
| G195 | Output and COM p.70: key 1 (bootloader) → mass storage for manual firmware update | out |  | No firmware: the app is updated as an app [H13] |
| G196 | Output and COM p.70: key 7 then press orange (bootloader) → factory reset, erases all user data | out |  | No bootloader; deleting the app's data folder resets it [H13] |


## Modes and sounds

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| M1 | Four modes: synth, drum, tape, mixer; the four keys under the screen change meaning with the mode | done | `each_screen_names_its_four_encoders`; `every_screen_renders_at_three_sizes_and_its_text_fits`; `mix_four_tracks` | The four modes and their screen keys work in every mode |
| M2 | A sound is four modules: engine, envelope, effect, modulator | done | `swapping_the_engine_keeps_envelope_effect_modulator_and_play`; `save_and_load_round_trip_exactly`; `module_values_survive_saving_and_loading_the_sound`; `add_an_effect_and_a_modulator_and_hear_them` | All four modules sound and are kept with the sound |
| M3 | Keys 1-8 pick one of eight sound slots in synth and in drum mode | done | `selecting_a_slot_plays_its_sound`; `play_a_sound_and_change_it` | Keys 1-8 on the panel, number keys 1-8 on a computer keyboard |
| M4 | In tape and mixer mode keys 1-8 are performance keys | done | `in_mixer_mode_keys_one_to_eight_are_the_tapes_tricks`; `loop_points_toggle_and_the_loop_of_a_take_repeat_the_tape`; `record_four_tracks_fix_one_change_speed_and_loop` | Keys 1-5 set the loop, break and reverse in tape and mixer mode; 6-8 are later (memo) |
| M5 | In tape mode the four keys pick tracks 1-4 | done | `record_overdub_and_a_second_track_through_the_panel_play_back_as_the_tape_holds_them`; `record_four_tracks_fix_one_change_speed_and_loop` | T1-T4 pick the track to arm, edit and watch |
| M6 | In mixer mode the four keys open mixer, EQ, master effect and master out | done | `each_screen_names_its_four_encoders`; `mix_four_tracks` | T1 mixer, T2 EQ, T3 master effect, T4 master out |
| M7 | A tuner for an external sound | later |  | After the first version: input processing is out |
| M8 | Revert a sound to its last saved version | done | `revert_restores_the_last_save_and_load`; `holding_a_sound_key_saves_and_revert_returns_to_the_save`; `play_a_sound_and_change_it` | SHIFT then SYNTH or DRUM, Shift+F5/F6, or the MENU |
| M9 | Erase a track, confirmed first | done | `undo_then_redo_is_sample_identical`; `lift_drop_split_join_erase_undo_and_redo_from_the_panel` | MENU, then "Erase a track" asks which track; the erase can be undone here (the newer model has undo; accepted as ease). SHIFT then TAPE opens the tape browser, as on the hardware |
| M10 | A signal path screen | done | `the_sound_path_names_every_level_at_zero`; `mix_four_tracks` | SHIFT then MIXER, or MENU 'Show the sound path' |
| M11 | Randomise the loaded sound | done | `randomise_stays_in_range_and_keeps_envelope_and_play`; `every_menu_task_runs_and_leaves_a_status` | A MENU row; the key the hardware uses for it is DROP here, which tape mode needs |
| M12 | Change only the engine, keeping envelope, effect and modulator | done | `swapping_the_engine_keeps_envelope_effect_modulator_and_play`; `play_a_sound_and_change_it` | SHIFT then T1 opens the engine chooser |
| M13 | Load a whole sound into a slot | done | `the_sound_chooser_loads_a_whole_sound_into_the_key`; `save_and_load_round_trip_exactly` | SHIFT then a sound key lists the starting and saved sounds |
| M14 | Choosers for the effect and the modulator | done | `every_screen_renders_at_three_sizes_and_its_text_fits`; `every_effect_and_modulator_names_its_encoders_in_plain_words`; `add_an_effect_and_a_modulator_and_hear_them` | SHIFT then T3 or T4, or MENU 'Choose the effect'; choosing switches it on |
| M15 | Nothing to save by hand: tape and sounds are kept as they change | done | `a_killed_app_loses_nothing`; `quit_and_come_back`; `quitting_while_recording_keeps_the_take` | Settings, sounds and the mix a second after each change and on quit; tapes after each take and edit; a killed process recovers its take and mixdown |
| M16 | Save a sound by holding its key; the copy is named from the date and time | done | `holding_a_sound_key_saves_and_revert_returns_to_the_save`; `a_save_without_a_name_is_named_from_the_date_and_time` | Hold the key 2 s, or MENU 'Save this sound'; the name uses UTC |

## Panel and hardware

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| H1 | Panel groups: volume, help, tempo, mode keys, tape edit keys, transport, octave arrows, shift, screen, four screen keys, four encoders, input key, output key, sound keys, sequencer key, keyboard | done | `every_touch_target_is_at_least_44_points`; `every_screen_renders_at_three_sizes_and_its_text_fits`; `the_volume_knob_turns_what_is_heard_by_every_gesture_and_leaves_the_mix_alone`; `shift_and_the_output_key_open_settings` | The private build's hardware layout puts every group where the hardware has it on a 17 by 6 grid: the volume knob turns what reaches the speakers (mixdowns are made before it), the output key opens the mixdowns and with SHIFT the settings. The square key beside the knob, which the guide does not name, opens MENU here. The studio look (the build for sale) keeps its own arrangement and has no knob or output key |
| H2 | Keyboard size | done | `the_keyboard_starts_on_f_as_on_the_hardware`; `the_strip_shows_seven_to_fifteen_white_keys_and_octaves_shift_four_each_way`; `computer_keys_play_a_chromatic_octave_without_repeats_or_modifiers`; `midi_is_off_until_chosen_then_plays_bends_and_moves_encoders` | The hardware layout has the hardware's 14 white keys from F to E with round black keys between; the studio look shows 7 to 15 white keys by window width; computer keyboard rows and a MIDI keyboard, with octave shift over nine octaves |
| H3 | Octave shift with the arrow keys in synth and drum mode | done | `computer_keys_play_a_chromatic_octave_without_repeats_or_modifiers`; `list_keys_move_change_and_choose`; `the_number_row_with_alt_follows_the_panel_row` | The arrow keys on the panel (OCT - and OCT + in the studio look), Z and X or Left and Right on a computer keyboard, nine octaves. With Alt (Option), the number row is the panel's row of keys from the left: 1-4 the modes, 5-8 T1-T4, 9 the sequencer; Up and Down are LIFT and DROP, [ and ] the volume, \ the output key |
| H4 | Holding help while playing shows the note name | done | `the_display_names_the_last_note_and_its_velocity_with_help_held_too`; `play_a_sound_and_change_it` | The display always shows the last note and its velocity, help or not; help shows the job of each encoder |
| H5 | Audio in and out and MIDI through the computer's devices | done | `a_chosen_output_persists_and_a_missing_one_is_shown_never_replaced`; `first_run_finds_an_output_plays_and_chooses_a_midi_keyboard`; `midi_is_off_until_chosen_then_plays_bends_and_moves_encoders`; `sample_a_sound_and_play_it_on_keys`; `the_chosen_midi_keyboard_is_followed_out_and_back_in_at_any_address`; `a_midi_keyboard_missing_at_start_plays_once_plugged_in`; `a_midi_port_name_drops_the_address_the_system_gave_it` | Output, MIDI in and out and sound input through the computer's devices, chosen by stable id; the input opens only while sampling. The MIDI keyboard is followed by its name when it is unplugged and plugged in again, at whatever port it comes back; another keyboard at its old port is never taken for it |
| H6 | Bluetooth MIDI | differs |  | The system pairs Bluetooth MIDI devices (on macOS in Audio MIDI Setup) and they should then show as ordinary MIDI ports (N7); not tried with a device |
| H7 | Radio receive and transmit | out |  | No radio in a computer |
| H8 | Speaker and microphone | done | `first_run_finds_an_output_plays_and_chooses_a_midi_keyboard`; `sample_a_sound_and_play_it_on_keys` | The computer's speakers or any output; the microphone or any input for sampling |
| H9 | Tilt and motion sensors | out |  | A laptop has none; L2 and Q7 use them |
| H10 | Battery and charging | out |  | Hardware |
| H11 | Screen elements coloured like the encoder that changes them | done | `every_screen_renders_at_three_sizes_and_its_text_fits`; `no_pixel_is_left_undrawn_or_broken` | Every picture element takes the colour of the encoder that changes it |
| H12 | An animated picture per engine | done | `every_screen_renders_at_three_sizes_and_its_text_fits`; `no_pixel_is_left_undrawn_or_broken` | FM operators and routing per topology, a vibrating string, the bent phase wave; drawn from scratch |
| H13 | Bootloader, firmware update and factory reset by key | out |  | No bootloader or firmware: the app is updated as an app, and deleting its data folder resets it |

## Synth engines

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| E1 | Four-operator FM engine: amount, frequency, topology, detune | done | `fm_sidebands_sit_at_carrier_plus_minus_n_times_modulator`; `fm_amount_controls_sideband_level`; `play_a_sound_and_change_it` | Engine and panel |
| E2 | Waveguide string engine: tension, decay, detune, impulse type | done | `string_pitch_tracks_note_within_three_cents`; `string_decays_and_tension_lengthens_it`; `play_a_sound_and_change_it` | Engine and panel |
| E3 | Phase distortion engine: shift, amount, filter, tilt | done | `phase_spectrum_widens_with_distortion_amount`; `phase_filter_closes_distortion_over_the_note`; `every_screen_renders_at_three_sizes_and_its_text_fits` | Engine and panel |
| E4 | Engine stacking up to six oscillators | done | `the_wave_stack_plays_one_to_six_waves_across_its_spread`; `spread_sets_the_distance_between_the_lowest_and_highest_wave`; `the_wave_envelope_brings_the_waves_in_one_after_another`; `striking_again_brings_the_waves_in_again_without_a_click`; `unison_lets_a_wave_wander_in_pitch`; `the_wave_stack_picture_shows_each_value_in_its_colour` | Wave stack: one to six saws; the wave envelope brings each in after the one before, up to 0.5 s apart; spread sets up to 100 cents between the lowest and highest; unison lets each wander up to 12 cents on its own |
| E5 | Raw wave-shaper engine with octave, detune and ring modulation | done | `the_shaper_folds_a_sine_into_odd_harmonics`; `the_octave_steps_two_down_to_two_up`; `detune_adds_a_twin_and_the_top_half_rings_at_sum_and_difference`; `bit_crush_adds_harmonics_as_the_levels_run_out`; `the_wave_shaper_picture_shows_each_value_in_its_colour` | Wave shaper: a sine folded by a sine curve; two octaves down to two up; detune up to 50 cents over the lower half of its turn and ring modulation over the upper half; bit crush from 8 bits to 1.5 |
| E6 | Engine of two square waves with filter and modulation | done | `the_pulse_filter_follows_the_note_and_falls_twelve_db_an_octave`; `the_second_pulse_stands_at_its_interval_and_level`; `modulation_sweeps_the_pulse_widths_from_half_to_narrow`; `the_pulse_pair_picture_shows_each_value_in_its_colour` | Pulse pair: a two-pole low-pass that follows the note; amplitude is the second pulse's level and second pulse its interval, 0 to 24 semitones; modulation sweeps both widths between 50 and 8 percent |
| E7 | Engine built in the frequency domain with a coarse, low-resolution sound | done | `spectral_wave_lengths_put_their_images_where_the_steps_are`; `spectral_types_filter_and_phase_set_each_harmonic`; `chorus_sets_copies_either_side_in_pitch`; `the_spectral_wave_picture_shows_each_value_in_its_colour` | Spectral wave: four harmonic recipes filtered and phased harmonic by harmonic, then drawn as 8, 16, 32 or 64 held eight-bit steps a cycle; chorus adds two copies up to 20 cents either side |
| E8 | Two oscillators shaped by several envelopes, with a second row of parameters | done | `the_crossfade_goes_from_the_first_layer_to_the_second`; `each_layer_plays_its_own_five_waves`; `each_layer_falls_holds_or_rises_by_its_own_envelope`; `cross_mod_puts_sidebands_either_side_at_the_second_layers_pitch`; `the_second_frequency_steps_by_cents_then_semitones_two_octaves_either_way`; `the_shifted_cutoff_filters_both_layers_twelve_db_an_octave`; `striking_again_restarts_both_envelopes_without_a_click`; `turning_the_second_row_changes_the_note_that_is_playing`; `sounds_saved_before_the_second_row_load_and_save_unchanged`; `the_two_layer_picture_shows_each_row_in_its_colours` | Two-layer: two oscillators of five waves, each with one value for an envelope that falls (40 ms to 4 s), holds or rises under the sound's own; the crossfade goes from one to the other; cross modulation swings the first's phase by the second, up to 5 radians; the second stands up to two octaves either way, in cents near the first; a low-pass that follows the note takes both. The guides name the controls only; the rest is unconfirmed; chosen |
| E9 | Multi-oscillator engine with wave shaper or noise, filter and detune | done | `modulation_beats_the_saws_at_half_the_notes_pitch`; `ground_noise_adds_hum_at_one_pitch_on_every_key_and_hiss_between`; `the_phase_filter_cuts_two_notches_that_move_up_and_spare_the_note`; `detune_pulls_the_outer_saws_apart`; `the_noisy_saws_picture_shows_each_value_in_its_colour` | Noisy saws: four saws up to 80 cents apart; modulation beats their level at half the note's pitch; ground noise is a 50 Hz hum with hiss, the same on every key; the phase filter is four all-pass stages whose two notches move up from just above the note. The older guide names ampere modulation and an induction wave shaper, the newer modulation and ground noise: the newer is built. The guides name the controls only; the rest is unconfirmed; chosen |
| E10 | Noise engine seeded from the machine's processor id | done | `a_bit_row_repeats_once_a_cycle_whatever_its_length`; `every_row_differs_and_each_machine_has_its_own`; `noise_fills_the_gaps_between_the_harmonics`; `the_bit_filter_follows_the_note`; `the_machine_number_is_stable_and_can_be_given`; `the_bit_pattern_engine_follows_the_machine_number_it_is_given`; `the_bit_pattern_picture_shows_each_value_in_its_colour` | Bit pattern: sixteen rows of random steps drawn from a hash of the system's machine identifier (a processor id cannot be read everywhere), cut to 4 to 64 steps a cycle, with steps swapped for noise as it plays. The same sound differs between machines; `REELSYNTH_MACHINE` sets the source |
| E11 | Newer-model engine: waveform, modulation, resonant filter | done | `a4_plays_within_a_cent_of_440_hz`; `the_cutoff_cuts_twelve_db_an_octave_above_it_and_leaves_the_notes_below`; `resonance_lifts_the_harmonic_at_the_cutoff`; `modulation_spreads_the_two_waves_in_pitch_and_across_the_field`; `the_dual_wave_screen_shows_what_is_playing_and_changes_as_it_plays` | Dual wave: two waves that morph through sine, triangle, saw and square; modulation spreads them up to 14 cents apart and out to the left and right; a resonant two-pole low-pass. Its screen plots the output's left against its right beside the waveforms and the filter's response |
| E12 | Vocoder with the input as modulator | later |  | After the first version |
| E13 | Input processor: volume, compressor, tone, overdrive | later |  | After the first version: input processing |
| E14 | Number of engines | done | `fm_sidebands_sit_at_carrier_plus_minus_n_times_modulator`; `play_a_sound_and_change_it`; `sample_a_sound_and_play_it_on_keys` | Three engines and the two samplers in the first version; the rest are later rows |
| E15 | The phase engine's picture in two panels: the bent wave, and the levels of its harmonics | done | `the_phase_picture_has_a_phase_panel_and_a_filter_panel`; `the_filter_response_moves_with_the_filter_and_the_tilt`; `an_undistorted_untilted_wave_shows_only_its_first_harmonic`; `the_studio_look_keeps_one_phase_plot` | Hardware layout; the studio look keeps one plot. PHASE: one cycle of the engine's own wave over a dim sine, dashed guides at full level and at the knee the amount sets, DIST under it. FILTER: the first sixteen harmonics of that wave on a 40 dB scale, dashed where a note starts and solid where the filter closes the distortion to, a dot at the tilt's resonance, TILT under it |

## Sampling and the synth sampler

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| A1 | Chromatic stereo sampler: start, loop in, loop out, end | done | `each_key_plays_the_sample_at_its_pitch_within_a_cent`; `the_root_key_copies_the_sample_exactly`; `a_held_key_loops_the_region_without_a_click_and_plays_to_the_end_after`; `sample_a_sound_and_play_it_on_keys` | Start, loop in, loop out and end on the first screen; the envelope and play modes apply; the root key C4 plays the recording sample for sample |
| A2 | Sampler shifted row: direction, fine tune, loop fade, gain | done | `reverse_plays_the_region_backwards`; `the_shift_row_tunes_finely_and_sets_the_gain`; `a_held_key_loops_the_region_without_a_click_and_plays_to_the_end_after` | Direction, fine tune up to a semitone either way, loop fade up to half the loop, gain 12 dB either way |
| A3 | Zoom on a sample point by tapping its encoder | done | `sample_a_sound_and_play_it_on_keys` | A tap on a point's encoder zooms the picture on it and its turns get finer; a second tap shows the whole recording |
| A4 | Longest synth sample | done | `sampling_says_why_a_take_is_empty` | Chosen: 20 s (the older model allows 6 s; the newer model's limit is unconfirmed); the panel says when a take reaches it |
| A5 | Sampling: choose a source, set threshold and gain, hold a key to record, trim | done | `sampling_says_why_a_take_is_empty`; `sample_a_sound_and_play_it_on_keys`; `make_a_drum_kit` | SAMPLE opens sampling; source, threshold and gain on the encoders with a level meter; an empty take says why |
| A6 | Sources: microphone, line in, computer audio, resample of the output | done | `sample_a_sound_and_play_it_on_keys`; `a_wav_file_plays_on_one_tap_and_loads_on_the_second`; `samplers_allocate_nothing_when_played_sliced_swapped_or_tapped` | The sound input chosen in Settings (microphone, line or interface inputs), the output itself, or a WAV file; no radio (H7) |
| A7 | The sampler screen: the recording as one filled shape, and a cursor where the newest note plays | done | `the_recording_is_drawn_as_one_filled_shape`; `a_cursor_follows_the_note_playing_through_the_recording`; `the_studio_look_keeps_its_peak_bars` | In the hardware layout the outline is filled and mirrored about the middle (the studio look keeps its peak bars); in both looks, while a note plays, a bar crosses the recording at its place and a thin bar along the top fills to it; both samplers report the newest sounding note's place from the audio thread |

## Envelope and play mode

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| V1 | Attack, decay, sustain, release envelope on the second screen key | done | `release_starts_from_current_level`; `no_click_at_note_off`; `play_a_sound_and_change_it` | T2 screen with the four times and levels |
| V2 | Polyphonic play, eight voices | done | `polyphony_caps_and_steals`; `every_mode_plays_every_engine`; `every_play_mode_with_glide_and_bend_allocates_nothing`; `the_play_mode_row_changes_play_mode_glide_bend_and_volume` | The play-mode row is on the panel (SHIFT on the envelope screen) |
| V3 | Mono play | done | `mono_plays_one_voice_and_returns_to_the_held_note`; `legato_keeps_the_envelope_and_mono_restarts_it_from_where_it_is`; `the_play_mode_row_changes_play_mode_glide_bend_and_volume` | Newest key sounds; a new key restarts the envelope from its current level; on the play-mode row of the panel |
| V4 | Legato play | done | `legato_keeps_the_envelope_and_mono_restarts_it_from_where_it_is`; `mono_plays_one_voice_and_returns_to_the_held_note`; `the_play_mode_row_changes_play_mode_glide_bend_and_volume` | On the play-mode row of the panel |
| V5 | Unison play | done | `unison_voices_spread_by_the_set_width`; `unison_is_about_as_loud_as_one_voice_and_never_clips`; `the_play_mode_row_changes_play_mode_glide_bend_and_volume` | Eight voices over a spread in cents (default 20, our choice); on the play-mode row of the panel |
| V6 | Portamento | done | `portamento_reaches_the_target_in_the_set_time`; `string_glide_and_bend_do_not_click`; `the_play_mode_row_changes_play_mode_glide_bend_and_volume` | Glide linear in semitones over the set time, in mono, legato and unison; on the play-mode row of the panel |
| V7 | Pitch-bend range | done | `bend_of_two_semitones_measures_two_hundred_cents_on_every_engine`; `a_bent_string_sounds_like_the_note_it_reaches`; `the_play_mode_row_changes_play_mode_glide_bend_and_volume` | Bend input from MIDI and on the play-mode row of the panel |
| V8 | Sound volume | done | `volume_scales_the_output_exactly`; `the_play_mode_row_changes_play_mode_glide_bend_and_volume` | On the play-mode row of the panel |

## Effects

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| X1 | One effect per sound with on and off, four parameters, shifted fine tune | done | `an_effect_switched_off_leaves_the_sound_exactly_as_it_was`; `turning_a_module_value_reaches_the_sound_engine_and_says_what_it_is`; `switching_an_effect_on_or_off_or_moving_the_room_size_does_not_click` | T3 on the effect screen turns it on or off; SHIFT turns values finely on effect screens; on and off fade over 20 ms |
| X2 | Delay with time, feedback and level | done | `delay_echoes_land_at_the_set_time_and_fall_by_the_feedback_each_time`; `delay_leaves_echoes_after_the_note_and_puts_them_left_then_right`; `delay_time_follows_the_tempo_with_a_tap_and_shows_divisions` | Time (10 ms to 1.5 s, or 11 tempo divisions by a tap on the blue encoder), wobble speed, feedback, level; echoes alternate left and right |
| X3 | Feedback plate with x size, y size, z feedback and mix | done | `each_size_sets_one_echo_and_feedback_adds_their_sums`; `feedback_sets_how_long_the_plate_rings`; `plate_mix_runs_from_the_dry_sound_to_the_plate_alone`; `the_peak_stays_under_twice_full_scale_at_every_corner_of_every_effect`; `the_feedback_plate_screen_moves_two_sides_a_stack_and_a_mix_meter` | The guide calls it a three-dimensional feedback plate and explains no more; the design is chosen. Waves cross a plate in two directions, 1 to 100 ms each, and feedback returns every crossing to both, so echoes fall on every sum of the two sizes |
| X4 | Dual resonant filter with low frequency, follow, feedback and high frequency | done | `each_frequency_has_its_own_peak_which_feedback_raises`; `a_loud_sound_lifts_both_filters_by_the_follow_and_lets_them_back`; `feedback_also_pushes_a_loud_sound_into_distortion`; `the_peak_stays_under_twice_full_scale_at_every_corner_of_every_effect`; `the_dual_filter_screen_moves_two_edges_their_peaks_and_a_lifted_band` | Dual filter: a resonant high-pass at the low frequency (20 Hz to 2 kHz) into a resonant low-pass at the high one (200 Hz to 18 kHz). Both frequencies on one page, the fourth control and the follow are unconfirmed; chosen: blue and orange are the two filters, follow is how far the level of the sound lifts both (up to 4 octaves), feedback raises both peaks and the drive between them |
| X5 | Telephone-line degrader with tone, codec degradation, baud and telemetry | done | `tone_moves_the_band_the_line_carries`; `degradation_first_leaves_fewer_levels`; `degradation_then_loses_pieces_and_fills_each_with_the_one_before`; `baud_sets_how_many_symbols_a_second_are_sent`; `telemetry_sends_two_data_tones_while_there_is_sound`; `the_peak_stays_under_twice_full_scale_at_every_corner_of_every_effect`; `the_voice_codec_screen_moves_a_band_a_wave_its_symbols_and_the_data` | Voice codec. How the device works is unconfirmed; chosen: tone moves the band the line carries (120 Hz to 1.7 kHz up to 750 Hz to 6.8 kHz), degradation takes 8 bits down to 2 on a logarithmic scale and past half way loses up to 35 % of 20 ms pieces, baud is 600 to 9600 symbols a second, telemetry mixes in random data in two tones while there is sound |
| X6 | Low-pass filter with drive | done | `low_pass_attenuates_an_octave_above_cutoff_as_its_slope_says`; `resonance_lifts_the_cutoff_and_drive_adds_harmonics`; `low_pass_drive_darkens_a_bright_note_and_drive_brightens_it_again` | Cutoff, drive, resonance, output; the third value is a resonance |
| X7 | Reverb | done | `reverb_decay_time_rises_with_size`; `reverb_leaves_a_tail_that_lasts_longer_with_size` | Tone, size (0.4 to 7 s tail), damping, mix; our own eight-loop design |
| X8 | Delay whose repeats change pitch, with frequency, delay, feedback and sideband | done | `every_repeat_is_the_same_number_of_hz_further_along`; `sideband_goes_from_down_through_both_to_up`; `delay_sets_when_the_repeat_comes_and_feedback_how_loud_the_next_is`; `the_peak_stays_under_twice_full_scale_at_every_corner_of_every_effect`; `the_sideband_delay_screen_moves_a_climb_its_repeats_and_their_direction` | Sideband delay. The guide calls it a pitch-shifting delay, but names its controls frequency and sideband. Unconfirmed; chosen: each repeat is moved by a number of Hz (0 to 2 kHz) rather than by an interval, because only a frequency shift has sidebands to choose between. So repeats climb or fall and also drift out of tune, which an interval shift would not do. Sideband runs from all down through both to all up |
| X9 | Phaser with frequency, feedback, speed and depth | done | `three_notches_sit_around_the_frequency_and_feedback_sharpens_the_peaks_between`; `the_notches_pass_the_frequency_twice_a_sweep_at_the_speed_set`; `depth_is_how_far_the_notches_swing`; `the_peak_stays_under_twice_full_scale_at_every_corner_of_every_effect`; `the_phaser_screen_moves_its_notches_their_peaks_a_wave_and_a_swing` | Three notches from six all-pass stages, the middle one at the frequency (100 Hz to 6 kHz), swept at 0.05 to 8 Hz up to 2 octaves each way; the right side a quarter of a sweep behind. The number of notches is unconfirmed; chosen |
| X10 | Space effect with a gate | done | `the_space_rings_longer_the_further_away_it_is_heard`; `the_gate_cuts_the_tail_after_its_hold`; `color_tilts_the_space_from_dark_to_bright`; `mix_runs_from_the_dry_sound_to_the_space_alone`; `the_gated_space_picture_draws_a_listener_a_gate_and_a_mix_meter` | Gated space: distance sets how late (up to 60 ms) and how long (0.4 to 7 s) the space answers; the gate cuts it 1 s to 50 ms after the sound stops, or never at zero; color tilts it dark to bright; mix. Its picture is a listener set into a receding grid |
| X11 | Rate and bit reducer with rate, bits, model and mix | done | `rate_is_how_often_the_sound_is_sampled_again`; `each_bit_lowers_the_error_by_6_db_at_any_level`; `one_bit_is_still_heard_at_the_level_it_came_in_at`; `the_smooth_model_filters_the_images_the_plain_one_leaves`; `the_curved_model_keeps_quiet_detail_and_the_wrapped_one_folds_the_peaks_over`; `reducer_mix_runs_from_the_dry_sound_to_the_reduced_one`; `the_bit_reducer_steps_whole_bits_and_named_converters_on_both_pages`; `the_peak_stays_under_twice_full_scale_at_every_corner_of_every_effect`; `the_bit_reducer_screen_moves_its_samples_bits_converter_and_mix_meter` | Bit reducer: 300 Hz up to the rate of the sound, 1 to 16 whole bits measured against the recent peak so quiet sounds do not vanish. What model chooses is unconfirmed; chosen: one of four converters, plain, smooth (filtered), curved (logarithmic steps) and wrapped (peaks fold over) |
| X12 | The effect set doubles as the master effect | done | `the_master_effect_chooser_changes_only_the_master`; `a_recorded_mixdown_equals_the_offline_one` | The same effects, chosen with SHIFT then T3 on the master effect page |
| X13 | Hard-hitting low-pass with frequency, punch, rounds and power | done | `the_dynamic_low_pass_falls_24_db_an_octave_twice_the_low_pass_drive`; `a_hit_opens_the_cutoff_by_the_punch_and_it_falls_back_in_60_ms`; `punch_is_heard_as_a_bright_front_that_a_fixed_filter_lacks`; `rounds_takes_the_corner_from_a_ringing_peak_to_a_soft_bend`; `power_adds_harmonics_before_the_filter_so_the_cutoff_still_darkens_them`; `the_peak_stays_under_twice_full_scale_at_every_corner`; `the_dynamic_low_pass_screen_moves_a_cutoff_an_opening_a_corner_and_a_wave` | Dynamic low-pass, four poles: frequency is the resting cutoff (40 Hz to 18 kHz), power the drive into it (up to 30 dB). Punch and rounds are unconfirmed; chosen: punch is how far each hit opens the cutoff (up to 5 octaves) before it falls back, rounds the corner from a ringing peak (+11 dB) to a soft bend (-12 dB) |
| X14 | Coil reverb with tone, turns, damping and mix | done | `each_return_is_a_falling_chirp_whose_spread_grows_with_turns`; `damping_shortens_the_tail_to_the_time_it_shows`; `tone_opens_the_coil_from_dark_to_bright`; `mix_runs_from_the_dry_sound_to_the_coils_alone`; `the_coil_reverb_screen_moves_a_bar_a_coil_a_tail_and_a_mix_meter` | Our own two-coil design. How the device works is unconfirmed; chosen: turns set the coil's length and its chirp (4 kHz returns 6 to 32 ms before 500 Hz), damping the tail (6 s down to 0.4 s), tone a high cut (1 to 12 kHz) |

## Modulators

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| L1 | A modulator on any engine, envelope or effect parameter, with on and off | done | `value_follows_its_rate_moves_its_target_and_restarts_with_each_note_unless_free`; `a_value_modulator_walks_its_targets_and_names_the_value_it_moves` | Target engine, envelope or effect, and which of its four values, named on screen; T4 turns it on or off |
| L2 | External-source modulator: tilt, input, envelope, sum | later |  | After the first version: other modulators; no tilt sensor (H9) |
| L3 | Randomiser of a module's parameters with its own attack and decay | later |  | After the first version: other modulators |
| L4 | Tremolo: pitch and volume amounts (may be negative), five shapes | done | `tremolo_volume_moves_the_level_at_its_rate_and_depth`; `tremolo_pitch_swings_by_its_amount_and_a_negative_amount_inverts_it`; `add_an_effect_and_a_modulator_and_hear_them` | Speed, pitch (up to 2 semitones either way), volume (either way), fade-in up to 4 s; shapes sine, saw, exp, square, blip |
| L5 | Value: one parameter, four shapes, note-synced or free | done | `value_follows_its_rate_moves_its_target_and_restarts_with_each_note_unless_free`; `value_follows_the_tempo_when_its_clock_is_set_to_tempo` | Speed, amount (either way), target, value; shapes square, ramp, saw, sine on the SHIFT row |
| L6 | Four incoming MIDI controllers as modulation sources | later |  | After the first version: other modulators |
| L7 | Accessory-driven modulators of the older model | out |  | Need hardware accessories; the newer model lacks them |
| L8 | Velocity: key velocity to a destination and to volume | done | `velocity_scales_the_target_and_the_volume` | Amount (either way) of velocity on a value, and how much velocity changes the level |
| L9 | Retrigger per note or free-running; tempo-locked or free clock | done | `value_follows_its_rate_moves_its_target_and_restarts_with_each_note_unless_free`; `value_follows_the_tempo_when_its_clock_is_set_to_tempo`; `rates_and_echo_times_hold_at_44_1_khz` | SHIFT row: clock free (0.05 to 20 Hz) or tempo (10 divisions), restart each note or free; the tempo is fixed at 120 until the tempo key arrives |

## Drum mode

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| D1 | Twelve-second drum sampler; a slice per key set by in and out points | done | `a_slice_plays_exactly_its_frames_once`; `make_a_drum_kit`; `a_drum_take_is_cut_at_its_hits` | 12 s; tapping a key picks its slice and in and out apply as they turn (no confirming press); a take's hits land on keys from the left |
| D2 | Slice pitch, in, out, play mode (to end, loop, once); shifted direction and level | done | `play_modes_loop_while_held_or_run_to_the_end`; `keys_past_the_last_slice_wrap_and_a_slice_can_be_tuned`; `make_a_drum_kit` | Pitch, in, out, play mode on the main row; direction, in fine, out fine, level on the SHIFT row |
| D3 | Copy a slice with lift and drop | done | `make_a_drum_kit`; `a_drum_slice_copies_by_holding_too` | LIFT then DROP on the drum sampler's screen, tapped one after the other or with the key held |
| D4 | Stereo drum samples | done | `a_slice_plays_exactly_its_frames_once`; `make_a_drum_kit` | The left and right of the recording are kept and played apart |
| D5 | Stacked two-channel mode, pan and fade per slice | later |  | After the first version |
| D6 | Drum envelope as a transient shaper: attack, gain, release, timing | done | `the_shaper_is_exact_when_neutral_and_raises_the_onset_when_turned_up` | Attack, gain, release, timing on T1's encoders; neutral at the middle leaves the slices exact |
| D7 | Drum synth of two oscillators with a sound per key | later |  | After the first version: other engines |
| D8 | Load a prepared audio file of up to 12 s as a kit | done | `a_wav_file_plays_on_one_tap_and_loads_on_the_second` | WAV (PCM 8 to 32 bit, float) from a folder list; longer files are cut to 12 s for the drum sampler |
| D9 | Factory kit layout | out |  | No factory content is copied (naming rule); the drum kits are our own |
| D10 | A drum kit is a four-module sound like a synth sound | done | `sampler_and_drum_kit_sounds_round_trip_through_their_files`; `make_a_drum_kit` | A drum kit is a sound like any other with its recording's file name and its slices |

## Sequencers

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| Q1 | A sequencer per mode stores notes and plays the current sound | done | `a_step_holds_a_chord`; `the_sequences_and_tempo_come_back_after_a_restart`; `run_a_sequencer_and_record_it_to_tape` | Synth and drum mode each keep a note loop and a step grid of notes, kept with the session; they play the sound selected |
| Q2 | Sequencer chooser | done | `run_a_sequencer_and_record_it_to_tape` | The first SEQ with nothing entered opens the chooser; SHIFT then SEQ, or MENU 'Sequencer: note loop, grid, arpeggiator, latch', opens it any time |
| Q3 | Note-loop sequencer: up to 128 notes, transposed by the key played | done | `notes_land_on_their_frames_at_120_bpm`; `the_key_played_transposes_and_c4_plays_as_entered`; `swing_delays_every_second_sixteenth`; `directions_and_triggers_order_the_notes`; `notes_go_in_while_shift_is_held_and_octave_keys_add_rests_and_delete`; `run_a_sequencer_and_record_it_to_tape`; `in_manual_mode_each_key_plays_the_next_note_from_that_key`; `the_note_value_moves_the_note_loop_from_its_next_step` | Notes go in while SHIFT is held or after a tap on it; OCT + adds a rest, OCT - takes the last away; note value, swing, trigger, hold; by hand, a note per key; SHIFT: rotate, and forward, reverse or random |
| Q4 | Sixteen-step sequencer that can be latched to keep playing | done | `a_step_holds_a_chord`; `directions_and_triggers_order_the_notes`; `hold_keeps_it_playing_after_the_key_is_let_go`; `run_a_sequencer_and_record_it_to_tape`; `the_step_grid_shift_row_erases_moves_and_chooses_what_plays`; `the_grid_plays_the_section_from_its_start` | Sixteen steps of up to four notes; tap the grid, or SHIFT and keys at the cursor; cursor, swing, length, hold; SHIFT: erase, move the notes, the section played, and forward, reverse or back and forth |
| Q5 | Physics sequencer: notes bounce in a spinning container | later |  | After the first version: other sequencer types |
| Q6 | Two-layer performance sequencer | later |  | After the first version: other sequencer types |
| Q7 | Drawing sequencer | later |  | After the first version: other sequencer types |
| Q8 | Arpeggiator | done | `the_arpeggiator_plays_the_keys_held_up_on_sixteenths`; `trigger_modes_decide_when_it_starts_again`; `the_order_and_octaves_shape_the_pattern`; `hold_keeps_the_chord_until_a_new_one_is_played`; `hold_a_chord_on_the_arpeggiator_then_latch_a_drone_under_it` | Plays the keys held up, down, up and down, as played, at random or together, over one to four octaves |
| Q9 | Held-note sequencer of the newer model | done | `the_latch_keeps_keys_on_and_plays_keys_below_the_split_as_usual`; `one_voice_keeps_the_newest_and_hold_off_lets_go_with_the_keys`; `hold_a_chord_on_the_arpeggiator_then_latch_a_drone_under_it` | Keys stay on until pressed again or cleared; the hardware's break point is unconfirmed and taken as a keyboard split |
| Q10 | Number of sequencer types | done | `run_a_sequencer_and_record_it_to_tape` | Four sequencer types; the rest are later rows |

## Tempo and sync

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| C1 | Tempo drives sequencers, synced modulators and the tape | done | `notes_land_on_their_frames_at_120_bpm`; `following_the_tape_moves_the_tempo_with_its_speed`; `rec_arms_in_words_and_count_in_clicks_before_recording` | One tempo for the sequencers, tempo-following effects and modulators and the count-in |
| C2 | Set tempo by encoder or tapping; shifted fine | done | `run_a_sequencer_and_record_it_to_tape` | TEMPO opens the tempo screen; the blue encoder sets whole BPM, SHIFT first sets tenths; each further TEMPO press is a tap (the last five taps count) |
| C3 | Free mode: tempo and tape speed independent | done | `notes_land_on_their_frames_at_120_bpm` | Free is the default: tape speed leaves the tempo alone |
| C4 | Beat-matched tape: tempo tied to tape speed, bar markers on the tape | done | `following_the_tape_moves_the_tempo_with_its_speed`; `bars_are_marked_on_the_tape_when_the_tempo_follows_it` | The violet encoder on the tempo screen ties the tempo to the tape's speed; bar lines then show on the tape |
| C5 | Follow MIDI clock; nudge by one clock | done | `midi_clock_moves_the_steps_within_one_block`; `midi_clock_from_the_keyboard_drives_the_sequencer_and_stays_out_of_the_panel`; `clock_start_continue_and_stop_are_their_own_messages` | The green encoder follows the clock of the MIDI keyboard chosen in Settings; the blue encoder then nudges one clock; start restarts and stop stops the sequencer |
| C6 | Click sync: clock on the left channel, audio on the right | later |  | After the first version: sync modes beyond MIDI clock |
| C7 | Double-rate click for modular gear | later |  | After the first version: sync modes beyond MIDI clock |
| C8 | Metronome | done | `the_metronome_clicks_on_each_beat_and_only_when_on` | The orange encoder on the tempo screen; it clicks while the tape or a sequencer plays, heard but never recorded |
| C9 | Bluetooth MIDI clock | differs |  | A Bluetooth MIDI device paired by the system should be an ordinary MIDI port whose clock is followed as C5 says; not tried with a device |

## Tape

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| T1 | Four tracks per tape | done | `four_tracks_record_apart_and_play_together` |  |
| T2 | Stereo tracks stored as 32-bit float | done | `tape_is_stereo_end_to_end`; `chunk_file_is_a_header_then_little_endian_stereo_f32` | The older model's tracks may be mono (unconfirmed) |
| T3 | Six minutes per track at normal speed | done | `a_six_minute_track_plays_within_the_cache` |  |
| T4 | Tape sample rate | done | `the_tape_runs_at_44_1_khz` | 44.1 kHz, as on the older model |
| T5 | Up to eight tapes | done | `eight_tapes_list_create_rename_and_erase`; `the_browser_makes_loads_renames_styles_and_erases_tapes` | Load is lazy: 0.2 ms to load and hand over a small tape on the development Mac (test host); a full tape on the target machine is measured in target-machine work |
| T6 | Four tape styles: clean, fine, worn, lofi | done | `styles_are_deterministic_and_clean_is_transparent`; `the_browser_makes_loads_renames_styles_and_erases_tapes` | Our own colouring; a style changes playback only, never the takes or their audio |
| T7 | Tape speed changes any time, also while recording; slower tape loses top end | done | `record_at_one_play_at_two_is_octave_up_and_half_duration`; `ramped_record_replayed_with_the_same_ramp_recovers_the_input`; `half_speed_and_a_speed_change_match_the_offline_tape`; `speed_and_reverse_from_the_panel` | How the device makes slow tape duller is unconfirmed; chosen: band-limited writing and reading |
| T8 | Speed range, shifted speed steps, speed shown in percent | done | `speed_runs_from_a_quarter_to_four_times_and_shift_steps_through_the_named_speeds`; `speed_and_reverse_from_the_panel` | 25 % to 400 %, a quarter semitone a step; SHIFT steps 25, 50, 66.7, 74.9, 100, 133.5, 149.8, 200, 400 % |
| T9 | Record: pick a track, set the level, arm and play | done | `rec_held_with_play_records_at_once_as_on_the_hardware`; `rec_held_and_a_key_records_from_that_note`; `rec_then_play_records_by_mouse_touch_and_keys_in_both_layouts`; `shift_and_tape_open_the_tapes_and_shift_and_rec_arms`; `record_overdub_and_a_second_track_through_the_panel_play_back_as_the_tape_holds_them` | As the guide says: REC held with PLAY records at once, with no count-in; REC held while a key is played records from that note (the guide's "hold record and start playing"; whether the hardware means a key or PLAY there is unconfirmed, so both work); SHIFT then REC arms and PLAY counts in. Unconfirmed: the guide names REC "record" but does not say what a tap alone does or what REC does while the tape plays; here REC tapped arms like SHIFT then REC, REC again while armed starts recording (a setting, on), and REC while the tape plays records at once and REC again ends it. A key while armed and stopped starting the recording is a setting, off, because it changes what a key does |
| T10 | Count-in when recording starts | done | `rec_arms_in_words_and_count_in_clicks_before_recording`; `rec_then_play_records_by_mouse_touch_and_keys_in_both_layouts`; `run_a_sequencer_and_record_it_to_tape` | Four clicks at the tempo set when PLAY is pressed with a track armed, shown large on the display; switched off in MENU (on the hardware in its settings). REC held with PLAY skips it, as on the hardware |
| T11 | Recording always overdubs | done | `overdub_sums_with_what_is_on_tape`; `record_overdub_and_a_second_track_match_the_offline_tape` |  |
| T12 | Rewind and fast-forward | done | `rewind_forward_and_jumps` | Held, or tapped to keep winding |
| T13 | Jump to the start or to the end of the last take | done | `rewind_forward_and_jumps` | STOP held or tapped first; also Home and End |
| T14 | Reverse play | done | `reverse_plays_the_same_frames_backwards`; `speed_and_reverse_from_the_panel` |  |
| T15 | Record with the reels still, moving the tape by hand; pitch follows the motion | done | `scrubbing_moves_the_head_by_the_turn_and_records_only_what_it_crosses`; `reels_still_recording_follows_the_blue_encoder_and_slide_stops_at_a_neighbour` | A MENU row; SHIFT then REC arms, as on the hardware |
| T16 | Takes drawn on the tracks; scrub the head | done | `tapping_a_lane_picks_the_track_and_moves_the_head`; `every_screen_renders_at_three_sizes_and_its_text_fits` | Takes drawn as blocks on four lanes, the take under the head outlined; a tap on a lane moves the head |
| T17 | Slide a take until it meets the next one | done | `reels_still_recording_follows_the_blue_encoder_and_slide_stops_at_a_neighbour` |  |
| T18 | Lift: take a take off the tape into the lift buffer | done | `a_single_track_buffer_drops_onto_the_chosen_track_and_again_after_it`; `record_four_tracks_fix_one_change_speed_and_loop` | The lift buffer is named on screen with its track and length |
| T19 | Drop: paste the lifted take at the head; dropping again pastes the next copy after it | done | `drop_elsewhere_shifts_the_audio_exactly_and_repeated_drop_advances`; `lift_drop_split_join_erase_undo_and_redo_from_the_panel` |  |
| T20 | Split a take | done | `split_then_join_is_identity`; `lift_drop_split_join_erase_undo_and_redo_from_the_panel` |  |
| T21 | Join a take with its neighbour | done | `split_then_join_is_identity`; `join_across_a_gap_renders_the_same_audio`; `lift_drop_split_join_erase_undo_and_redo_from_the_panel` |  |
| T22 | Lift all four tracks | done | `lift_all_keeps_the_takes_in_place_relative_to_each_other`; `lift_all_region_lift_and_drop_back_on_their_tracks` | DROP puts each take back on its own track |
| T23 | Lift the region between the loop points | done | `region_lift_cuts_at_the_points_and_drops_back_exactly`; `lift_all_region_lift_and_drop_back_on_their_tracks` | LIFT with the loop on lifts between the points; SHIFT then LIFT does it on all tracks |
| T24 | Undo of tape changes | done | `undo_restores_after_record_overdub_and_edits`; `lift_drop_split_join_erase_undo_and_redo_from_the_panel` | Named: Undo k/n: what |
| T25 | Redo | done | `undo_then_redo_is_sample_identical`; `lift_drop_split_join_erase_undo_and_redo_from_the_panel` |  |
| T26 | Keys for undo and redo | done | `ctrl_or_cmd_z_undoes_and_with_shift_redoes`; `tape_held_on_the_keyboard_with_the_arrows_undoes_from_any_mode`; `tape_tapped_then_the_arrows_undo_and_redo_with_one_pointer`; `undo_then_redo_is_sample_identical` | TAPE held with << or >>, as on the hardware, or TAPE tapped in tape mode then the arrows (TAPE lights until another key); MENU rows naming the step, Ctrl or Cmd+Z, Ctrl or Cmd+Shift+Z |
| T27 | Drop that merges into the take under it | later |  | After the first version: keys unconfirmed |
| T28 | Jump between beat markers | later |  | After the first version: keys unconfirmed |
| T29 | Loop in, loop out, loop on and off, loop the current take | done | `loops_wrap_on_the_frame_both_ways_with_no_misses`; `loop_points_toggle_and_the_loop_of_a_take_repeat_the_tape` |  |
| T30 | Move the loop; step a bar when stopped | later |  | After the first version: moving the loop is built; stepping the head a bar at a time while stopped is not (<<, >> and a tap on the tape picture move the head) |
| T31 | Break: the tape stops while the loop keeps time silently | done | `break_mutes_the_tape_within_five_milliseconds_and_keeps_it_moving`; `loop_points_toggle_and_the_loop_of_a_take_repeat_the_tape` | Held, or tapped to stay on |
| T32 | Reverse as a performance key | done | `speed_and_reverse_from_the_panel` | Held, or tapped to stay on |
| T33 | Tempo-locked repeat | later |  | After the first version |
| T34 | Two encoder memories recalled while held, blended when both are held | later |  | After the first version |
| T35 | Store a sound on tape as data; bounce four tracks into a sampler | later |  | After the first version: sounds are kept as files here, so a sound stored on tape as data adds nothing; bouncing what is heard into a sampler is the resample source (T36) |
| T36 | Resample everything heard onto a track | later |  | After the first version: the output can be sampled into a sampler; bouncing everything heard onto a tape track is not built (a mixdown records it instead) |
| T37 | Erase a whole track | done | `lift_drop_split_join_erase_undo_and_redo_from_the_panel` | MENU, then "Erase a track", then T1-T4; undoable here |
| T38 | Tape browser: load, new, erase, rename | done | `eight_tapes_list_create_rename_and_erase`; `the_browser_makes_loads_renames_styles_and_erases_tapes`; `shift_and_tape_open_the_tapes_and_shift_and_rec_arms` | SHIFT then TAPE, as on the hardware, or MENU, then Tapes; rename by typing; erase asks with a second tap |
| T39 | Bar markers with beat match; a bar is four beats of four steps | done | `bars_are_marked_on_the_tape_when_the_tempo_follows_it` | Bar lines over the tape while the tempo follows it; a bar is four beats of four steps |
| T40 | The tape screen: the counter over the reels, reels that show the tape on them, the transport sign between them, the ruler under them | done | `the_tape_counter_reads_zero_at_the_start_and_follows_the_head`; `the_fuller_reel_has_the_wider_tape_pack`; `the_ruler_has_ticks_and_a_band_between_the_loop_points`; `the_sign_between_the_reels_says_stopped_running_or_recording` | Hardware layout only. The counter reads minutes, seconds and 24ths of a second (m:ss:ff) at the head, as the reference performance shows it (its last field steps six each quarter second), centred over the reels; each reel is a ring with a disc and a hub, and its tape pack widens as tape winds onto it; two bars while stopped, a play arrow (turned in reverse) while running, a dot while recording; the ruler has ticks, a band between the loop points in the loop encoder's colour, and a bar for the head |

## Mixer and master

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| K1 | Track level 0 to 99; shifted pan | done | `levels_follow_their_curve_and_80_is_unity`; `pan_keeps_power_and_the_centre_is_unity`; `level_pan_and_mute_act_on_their_own_track_only`; `mix_four_tracks` | Level gain (L/80) squared: 80 is unity, 40 is -12 dB, 99 is +3.7 dB; equal-power pan with the centre at unity |
| K2 | Track mute | done | `level_pan_and_mute_act_on_their_own_track_only`; `mix_four_tracks` | SHIFT then T1-T4 on the mixer page, or MENU |
| K3 | Three-band EQ with an amount; amount at zero bypasses | done | `each_eq_band_reaches_its_gain_at_its_centre`; `eq_at_amount_zero_or_flat_is_bit_transparent_and_a_switched_off_band_is_flat`; `mix_four_tracks` | Low shelf 120 Hz, mid peak 1.2 kHz, high shelf 6 kHz, 12 dB either way; amount scales all three, fully down takes the EQ out |
| K4 | EQ band on and off | done | `eq_at_amount_zero_or_flat_is_bit_transparent_and_a_switched_off_band_is_flat`; `every_menu_task_runs_and_leaves_a_status` | SHIFT then T1-T3 on the EQ page, or MENU |
| K5 | Master effect: not on the tape, included in a mixdown | done | `a_recorded_mixdown_equals_the_offline_one`; `master_and_export` | The master effect is after the tape; exported tracks are the raw tape |
| K6 | Master out: left, right, drive, release, linked stereo | done | `drive_reduces_more_as_it_rises_holds_the_ceiling_and_pumps_with_a_long_release`; `the_master_drive_and_eq_reach_the_output`; `mix_four_tracks` | SHIFT row: both levels and the link |
| K7 | How the master drive works | done | `drive_reduces_more_as_it_rises_holds_the_ceiling_and_pumps_with_a_long_release` | Chosen (device unconfirmed): a lift of up to 24 dB into a peak limiter with a ceiling of -1 dB and a 20 ms to 2 s release, so long releases pump |
| K8 | Signal path screen warns when a level on the path is zero | done | `the_sound_path_names_every_level_at_zero`; `mix_four_tracks` | The stages from the keys to the output; each one at zero is red and named in the top line |
| K9 | The mixer screen: a needle meter per track, the pan between L and R, the level as a number | done | `each_needle_rests_left_when_silent_and_swings_with_its_track`; `each_track_shows_its_level_as_a_number`; `the_studio_look_keeps_its_bar_meters` | Hardware layout; the studio look keeps its bar meters and faders. Each needle rests at the left when its track is silent and swings with the track's level on a -48 to +6 dB scale, red past 0 dB; the level reads 00 to 99 in the track's colour; the sound's name stays under each strip |

## Mixdown and export

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| O1 | Mixdown: start, stop, prepare another; two six-minute recordings kept | done | `master_and_export`; `a_mixdown_stops_at_its_longest_and_plays_back`; `a_mixdown_is_made_before_the_volume` | The output key, as on the hardware, or MENU, then Mixdowns; recording over a kept one asks |
| O2 | A mixdown includes EQ, master effect and drive | done | `a_recorded_mixdown_equals_the_offline_one`; `master_and_export` | Within -90 dB of the offline render |
| O3 | Export the four tracks as separate files | done | `master_and_export` | Four WAV files, 32-bit float |
| O4 | Transmit the mix by radio | out |  | No radio (H7) |
| O5 | Multichannel audio of the tracks | later |  | After the first version |
| O6 | Track files are the raw tape | done | `master_and_export` | Each exported track equals the tape's samples exactly |

## MIDI and connections

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| N1 | Play from a MIDI keyboard on a chosen channel | done | `midi_is_off_until_chosen_then_plays_bends_and_moves_encoders`; `a_chosen_midi_channel_ignores_the_others`; `note_on_with_velocity_zero_is_a_note_off`; `choosing_another_midi_keyboard_listens_on_every_channel_again`; `a_note_on_another_channel_says_which_and_what_is_listened_to` | Every channel by default, or one chosen on the settings page; choosing another keyboard goes back to every channel, and a note on another channel says which channel it came on |
| N2 | MIDI out of played and sequenced notes | done | `notes_reach_a_midi_output_only_once_one_is_chosen`; `sequencers_clock_and_click_allocate_nothing` | Played and sequenced notes go to the MIDI output chosen in Settings, off by default |
| N3 | Controller mode | later |  | After the first version |
| N4 | Show the files to a computer | out |  | The files are on the computer already (F1) |
| N5 | Charging setting | out |  | Hardware |
| N6 | Control-surface mappings for music software | out |  | Outside an instrument app |
| N7 | Bluetooth MIDI and a list of MIDI devices | later |  | The computer's MIDI inputs are listed and chosen by stable id (first_run_finds_an_output_plays_and_chooses_a_midi_keyboard); a device list screen is not built; Bluetooth MIDI is the system's pairing (H6) and was not tried |
| N8 | Keyboard velocity and detuning settings | later |  | After the first version: computer-key and touch velocity are on the settings page (settings_rows_change_with_left_and_right); a detuning setting is not built |
| N9 | MIDI channel, clock and note filters, song position | later |  | After the first version: the MIDI channel and following MIDI clock are built (a_chosen_midi_channel_ignores_the_others); song position and the clock and note filters are not |
| N10 | MIDI monitor | later |  | After the first version |
| N11 | MIDI controllers for engine, envelope, effect, modulator and master-effect parameters, and one to pick synth or drum | done | `midi_controllers_reach_the_envelope_effect_modulator_master_effect_and_sound_mode`; `the_encoder_controllers_follow_the_mixer_page_with_takeover` | CC 50-53 envelope, 54-57 effect, 58-61 modulator, 70-73 master effect, 93 synth (below 64) or drum; 46-49 stay the four encoders of the screen shown, with the takeover setting |
| N12 | Other MIDI controller numbers | out |  | Only the controller map of N11 is known; no other numbers are guessed |

## Files

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| F1 | Sounds, tapes and mixdowns are files | done | `master_and_export`; `saved_tape_loads_into_a_new_instance_identically`; `save_and_load_round_trip_exactly` | Sounds and tapes in the data folder, mixdowns as WAV, exports where chosen |
| F2 | A sound file carries its settings | done | `save_and_load_round_trip_exactly`; `unknown_lines_are_kept_when_the_file_is_written_again`; `files_this_version_cannot_read_are_reported_and_left_alone` | Our own versioned text format, no preview audio |
| F3 | Name length | done | `file_names_stay_in_the_folder_and_never_collide` | Up to 40 characters (the hardware allows 10) |
| F4 | Folders: synth and drum sounds (own and saved copies), tapes, mixdowns | done | `master_and_export`; `eight_tapes_list_create_rename_and_erase`; `file_names_stay_in_the_folder_and_never_collide` | Slots, saved sounds, tapes and mixdowns in the data folder |
| F5 | Moving files to and from the instrument | out |  | The files are on the computer already |
| F6 | Reading the hardware's sound files | out |  | The hardware's own sound-file format is not read; sounds are this app's own files (F2), and audio files load into the samplers |
| F7 | File formats for tapes and mixdowns | done | `saved_tape_loads_into_a_new_instance_identically`; `master_and_export` | Tapes are our own chunk files and a manifest; mixdowns and exports are WAV |

## Ease for a new user

| Id | Behaviour | Status | Proof | Notes |
| --- | --- | --- | --- | --- |
| U1 | The lift buffer is shown and named | done | `lift_all_region_lift_and_drop_back_on_their_tracks`; `record_four_tracks_fix_one_change_speed_and_loop` |  |
| U2 | A warning before a pass overdubs material | done | `an_overdub_is_announced_before_it_starts` |  |
| U3 | The armed state blinks with plain text | done | `rec_then_play_records_by_mouse_touch_and_keys_in_both_layouts`; `play_then_rec_says_not_recording_then_punches_in_and_out`; `every_tape_press_says_what_it_did_on_the_display` | The display shows the state in large words: ARMED with the track, the count-in, REC with the time on tape, PLAYING - NOT RECORDING; the next key to press pulses; each tape press is confirmed for a moment. After STOP it says how long the take is, or exactly why nothing was recorded (no track armed, record level 0, a sampler with nothing sampled, no output) |
| U4 | Shifted functions revealed while SHIFT is held; an on-screen SHIFT latch | done | `shift_works_held_and_as_tap_then_tap`; `every_screen_renders_at_three_sizes_and_its_text_fits` | Held SHIFT shows the shifted row; tapped SHIFT latches and lights |
| U5 | Parameter names and values always shown | done | `each_screen_names_its_four_encoders`; `every_screen_renders_at_three_sizes_and_its_text_fits` | Each encoder shows its name and value, the shifted value beneath |
| U6 | Rename a sound in the app; saved state shown | done | `a_sound_is_named_and_saved_by_touch_alone`; `a_tape_is_renamed_by_touch_and_cancel_keeps_the_old_name`; `file_names_stay_in_the_folder_and_never_collide` | MENU 'Name and save this sound' opens an on-screen keyboard with large keys (the computer's keys type too); the display marks a sound edited since its save |
| U7 | Different words for changing the engine and loading a sound | done | `every_command_is_in_a_menu_sheet_with_a_way_to_do_it` | 'Change the engine, keep the rest' and 'Load another sound' |
| U8 | A visible sequencer chooser | done | `run_a_sequencer_and_record_it_to_tape` | SEQ the first time lists the two sequencers; SHIFT then SEQ or the MENU later |
| U9 | Larger edit targets in the step sequencer | done | `run_a_sequencer_and_record_it_to_tape` | The step grid's sixteen steps are tapped on the screen picture itself |
| U10 | Show what each encoder memory holds | later |  | After the first version with T34 |
| U11 | Feedback on every encoder step | done | `turning_past_a_limit_says_so_and_stepped_values_move_one_state` | Every step shows the new value; a turn at a limit says so |
| U12 | Waveform with slice markers | done | `make_a_drum_kit` | The drum sampler draws its recording with the chosen key's in and out in the encoders' colours, other keys' slices faint |
| U13 | A screen and keys sized for the computer | done | `every_touch_target_is_at_least_44_points`; `menu_rows_fit_and_are_tall_enough_at_every_size` | Targets of at least 44 points at 1280x800, 800x480 and 400x800 (black keys excepted, decisions) |
| U14 | Normal file dialogs | done | `master_and_export` | An export dialog in the panel (works by touch): folders, name, never overwrites, full path shown |
| U15 | A panel that looks and works like the hardware's, with the ease kept beside it | done | `the_private_build_keeps_the_hardware_look_and_its_words`; `the_look_is_chosen_in_settings_and_kept`; `every_touch_target_is_at_least_44_points`; `tape_tapped_then_the_arrows_undo_and_redo_with_one_pointer` | The private build opens in the hardware layout: light keys with drawn icons on the hardware's grid, the speaker, the volume knob, the four colour encoders on square tiles, the display with reels, tracks and loop marks. The coach line and status sit above the panel; help shows every key's name; tap-then-tap stands in for every held pair. Settings switch to the studio look and the choice is kept; the build for sale has the studio look only (`no_listed_name_is_in_the_app_s_binary`) |
| U16 | STOP then an arrow goes to the start or end on any screen | done | `a_take_made_on_the_synth_screen_is_found_from_the_start_and_plays_back` | STOP held with an arrow does it on every screen, as in the older model's guide (unconfirmed for this model). Tapped one after the other it does it in TAPE always and on other screens only with the setting "STOP then an arrow, on any screen", off by default, because there the arrows change the octave |
| U17 | Lessons and "What is this?" (an addition: the hardware has none) | done | `lesson_3_record_a_first_track_walks_through`; `a_lesson_left_halfway_puts_everything_back`; `a_wrong_press_is_explained_and_still_does_its_job`; `every_control_in_both_layouts_has_an_explanation_alone_with_shift_and_in_each_mode` | Eight lessons in the guide's chapter order on a practice tape, offered once on the first launch and the first row of MENU; each step outlines its controls and completes from the app's state; the user's tape, sounds, mix and settings are put back byte for byte |
