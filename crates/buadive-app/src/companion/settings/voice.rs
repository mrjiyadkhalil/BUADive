use super::super::*;

pub(super) fn voice_settings(s: &CompanionState, k: &Kit, stack: bool, overlays: &mut Vec<El>) -> El {
    let line = || if stack { col().w_full().gap(8.) } else { row().w_full().items_center().justify_between().gap(12.) };
    let label_column = || if stack { col().w_full() } else { col().grow(1.).shrink().min_w(0.) };
    let devices = std::iter::once(SelectOption::new("", "System default"))
        .chain(s.input_devices.iter().map(|name| SelectOption::new(name, name)));
    let current = s.cfg_snapshot.voice.input_device.as_deref().unwrap_or_default().trim();
    let microphone = Select::options("microphone-picker", devices)
        .current(Some(current)).placeholder("Device unavailable").label("Input device")
        .appearance(SelectAppearance::Field).fill().match_trigger_width().control_size(ControlSize::Large)
        .open_state(&s.microphone_picker, |s: &mut CompanionState| &mut s.microphone_picker)
        .on_choose(|s: &mut CompanionState, name, _| {
            s.select_microphone((!name.is_empty()).then(|| name.to_owned()));
        }).build(k, overlays);
    let meter_width = if stack { 60. } else { 136. };
    let listening = s.voice_ui.listening;
    let mic_status = if listening { "Listening" }
        else if !s.voice_ui.monitoring { "Muted" }
        else if s.cfg_snapshot.voice.wake_on_hey_dive { "Wake standby" }
        else { "Voice controls" };
    let level = if listening { (s.voice_ui.rms_level * 1800.).clamp(0., meter_width) } else { 0. };
    let name = if s.voice_ui.mic_name.is_empty() { "Waiting for microphone…" } else { &s.voice_ui.mic_name };
    let input = section_card("Microphone", col().w_full().gap(14.)
        .child(row().w_full().gap(12.).items_center()
            .child(col().grow(1.).shrink().min_w(0.).child(microphone))
            .child(Button::new("Refresh").variant(ButtonVariant::GhostMuted)
                .on_press(|s: &mut CompanionState| s.refresh_microphones())
                .build(k).key("btn-refresh-mics")))
        .child(row().w_full().gap(10.).items_center()
            .child(pill_badge(mic_status,
                if listening { success_color() } else { text_muted() }))
            .child(text(name.to_owned()).grow(1.).min_w(0.).shrink().truncate()
                .font(inter_style(13., 440.)).color(text_muted()))
            .child(row().w(meter_width).h(5.).radius(3.).fill(bg_hover())
                .child(el().w(level).h_full().radius(3.).fill(success_color()))))
            .children(cfg!(target_os = "macos").then(|| {
                row()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(10.0)
                    .child(
                        text("Sound from this Mac is left out. To leave out other people and noise, start listening and choose Voice Isolation.")
                            .font(inter_style(12.0, 400.0).lh(15.0))
                            .color(text_muted()),
                    )
                    .child(
                        Button::new("Voice Isolation")
                            .variant(ButtonVariant::GhostMuted)
                            .control_size(ControlSize::Small)
                            .on_press(|_: &mut CompanionState| {
                                #[cfg(target_os = "macos")]
                                buadive_voice::show_microphone_modes();
                            })
                            .build(k)
                            .key("btn-mic-modes"),
                    )
            }))
    );
    let legacy_speech = Select::options(
        "legacy-speech-picker",
        SpeechModel::LEGACY
            .iter()
            .map(|m| SelectOption::new(m.file_name(), format!("{} · Retired", m.display_name()))),
    )
    .label("Legacy models")
    .placeholder("Legacy models (Moonshine Medium · Retired)")
    .current(s.speech_model.is_legacy().then(|| s.speech_model.file_name()))
    .appearance(SelectAppearance::Field)
    .fill()
    .match_trigger_width()
    .control_size(ControlSize::Regular)
    .open_state(&s.legacy_speech_picker, |s: &mut CompanionState| {
        &mut s.legacy_speech_picker
    })
    .on_choose(|s: &mut CompanionState, file, _| {
        let picked = SpeechModel::from_path(file);
        s.choose_speech_model(picked);
    })
    .build(k, overlays);
    let voice_card = section_card("Speech recognition", col().w_full().gap(12.)
            .child(field_label("Cohere Transcribe 2 Nano is the main model. Speech is transcribed locally on this computer."))
            .child(super::super::welcome::speech_options(s, k, "seg-speech-model", stack))
            .child(legacy_speech)
            .children((s.speech_model == SpeechModel::ParakeetUltra).then(|| {
                toggle_row(
                    "Romanian speech (Română)",
                    "Write what you say with Romanian letters. Turn off for languages other than Romanian and English.",
                    s.cfg_snapshot.voice.romanian_speech,
                    "sw-romanian-speech",
                    |s: &mut CompanionState| {
                        s.cfg_snapshot.voice.romanian_speech = !s.cfg_snapshot.voice.romanian_speech;
                        s.commit_config(true);
                        if let Some(ref deps) = s.deps {
                            deps.voice.reload(s.cfg_snapshot.voice.clone());
                        }
                    },
                    k,
                )
            }))
            .children((s.speech_model == SpeechModel::Cohere2Nano).then(|| {
                toggle_row(
                    "Vietnamese speech (Tiếng Việt)",
                    "Use Vietnamese for speech recognition. Turn off to detect the language automatically.",
                    s.cfg_snapshot.voice.cohere_vietnamese,
                    "sw-cohere-vietnamese",
                    |s: &mut CompanionState| {
                        s.cfg_snapshot.voice.cohere_vietnamese = !s.cfg_snapshot.voice.cohere_vietnamese;
                        s.commit_config(true);
                        if let Some(ref deps) = s.deps {
                            deps.voice.reload(s.cfg_snapshot.voice.clone());
                        }
                    },
                    k,
                )
            }))
            .child(toggle_row(
                "Listen on startup",
                "The shortcut toggles listening. Stop cancels the task.",
                s.cfg_snapshot.voice.always_listening,
                "sw-always-listen",
                |s: &mut CompanionState| {
                    s.cfg_snapshot.voice.always_listening = !s.cfg_snapshot.voice.always_listening;
                    if s.cfg_snapshot.voice.always_listening {
                        if s.cfg_snapshot.voice.wake_on_hey_dive {
                            s.cfg_snapshot.voice.wake_on_hey_dive = false;
                            if let Some(deps) = &s.deps {
                                deps.voice.reload(s.cfg_snapshot.voice.clone());
                            }
                        }
                        if let Some(ref deps) = s.deps {
                            deps.voice.start_listening();
                        }
                    } else if let Some(ref deps) = s.deps {
                        deps.voice.stop_listening();
                    }
                    if let Some(ref deps) = s.deps {
                        s.voice_ui = deps.companion_voice();
                    }
                    s.commit_config(true);
                },
                k,
            ))
            .child(
                line()
                    .child(
                        label_column()
                            .gap(2.0)
                            .child(
                                text("Unload speech model when idle")
                                    .font(inter_style(13.0, 500.0).lh(16.0))
                                    .color(text_primary()),
                            )
                            .child(
                                text("Free memory after a pause. The shortcut reloads the model.")
                                    .font(inter_style(11.5, 400.0).lh(15.0))
                                    .color(text_dim())
                                    .wrap(),
                            ),
                    )
                    .child({
                        const IDLE_SECS: [u64; 5] = [0, 60, 300, 900, 1800];
                        let idle_idx = IDLE_SECS
                            .iter()
                            .position(|&v| v == s.cfg_snapshot.voice.idle_unload_secs)
                            .unwrap_or(2);
                        SegmentedControl::new(&["Never", "1m", "5m", "15m", "30m"], Some(idle_idx))
                            .key("seg-voice-idle-unload")
                            .fit()
                            .on_pick(|s: &mut CompanionState, idx: usize, _| {
                                s.cfg_snapshot.voice.idle_unload_secs = IDLE_SECS[idx];
                                s.commit_config(true);
                                if let Some(ref deps) = s.deps {
                                    deps.voice.reload(s.cfg_snapshot.voice.clone());
                                }
                            })
                            .build(k)
                    }),
            ),
    );

    #[cfg(target_os = "linux")]
    let voice_card = voice_card.child(toggle_row(
        "Filter side conversations with Jev",
        &format!(
            "When the intended listener is unclear, BUA Dive sends the final transcript to TypeSafe. Usage charges may apply. {}",
            if s.deps.is_some() && buadive_providers::jev::is_configured() {
                "Manage the key under Providers."
            } else {
                "Unavailable until you add a key under Providers or set TYPESAFE_API_KEY."
            }
        ),
        s.cfg_snapshot.jev_voice_filter,
        "sw-jev-voice-filter",
        |s: &mut CompanionState| {
            s.cfg_snapshot.jev_voice_filter = !s.cfg_snapshot.jev_voice_filter;
            s.commit_config(true);
        },
        k,
    ));
    let controls = col().w_full().gap(10.)
            .child(toggle_row(
                "Use my pointer for questions",
                "Point at a control and ask “What does this mean?” Its position and accessible label help the model answer.",
                s.cfg_snapshot.pointer_context,
                "sw-pointer-context",
                |s: &mut CompanionState| {
                    s.cfg_snapshot.pointer_context = !s.cfg_snapshot.pointer_context;
                    s.commit_config(true);
                },
                k,
            ))
            .child(toggle_row(
                "Wake with “Hey Dive”",
                "Keeps the mic and local speech model on in standby. Say “Hey Dive” alone or before a task. Stop returns to standby.",
                s.cfg_snapshot.voice.wake_on_hey_dive,
                "sw-wake",
                |s: &mut CompanionState| {
                    let voice = &mut s.cfg_snapshot.voice;
                    voice.wake_on_hey_dive = !voice.wake_on_hey_dive;
                    if voice.wake_on_hey_dive { voice.always_listening = false; }
                    if let Some(deps) = &s.deps {
                        deps.voice.stop_listening();
                        deps.voice.reload(voice.clone());
                    }
                    s.commit_config(true);
                },
                k,
            ));
    #[cfg(all(windows, target_arch = "x86_64"))]
    let controls = controls.child(spoken_replies(s, k, stack));
    let cloud_card = cloud_stt_card(s, k, stack);
    col().w_full().gap(16.).child(input)
        .child(section_card("Voice and pointer", controls))
        .child(cloud_card)
        .child(voice_card)
}

const CLOUD_STT_PRESETS: &[(&str, &str, &str)] = &[
    ("OpenAI (gpt-4o-mini)", "", "gpt-4o-mini-transcribe"),
    ("OpenAI Whisper", "", "whisper-1"),
    ("Groq (Fast)", "https://api.groq.com/openai/v1", "whisper-large-v3-turbo"),
    ("Fireworks", "https://api.fireworks.ai/inference/v1", "whisper-v3-turbo"),
    ("Together", "https://api.together.xyz/v1", "openai/whisper-large-v3"),
];

fn cloud_stt_card(s: &CompanionState, k: &Kit, stack: bool) -> El {
    let enabled = s.cfg_snapshot.voice.cloud.enabled;
    let mut body = col().w_full().gap(12.).child(toggle_row(
        "Use Cloud Speech API (OpenAI-compatible)",
        "Send spoken utterances to an OpenAI-compatible /audio/transcriptions endpoint instead of a local model. Works with OpenAI, Groq, Fireworks, Together, or any custom URL.",
        enabled,
        "sw-cloud-stt-enabled",
        |s: &mut CompanionState| {
            s.cfg_snapshot.voice.cloud.enabled = !s.cfg_snapshot.voice.cloud.enabled;
            s.apply_cloud_stt();
        },
        k,
    ));

    if enabled {
        let mut presets = row().w_full().flex_wrap().gap(6.0).items_center();
        presets = presets.child(field_label("Presets"));
        for &(label, url, model) in CLOUD_STT_PRESETS {
            let active = s.cloud_stt_url_edit.text.trim().eq_ignore_ascii_case(url)
                && s.cloud_stt_model_edit.text.trim().eq_ignore_ascii_case(model);
            let target_url = url.to_string();
            let target_model = model.to_string();
            presets = presets.child(
                row()
                    .key(format!("cloud-stt-preset-{label}"))
                    .px(8.0)
                    .py(4.0)
                    .radius(5.0)
                    .fill(if active { bg_hover() } else { bg_elevated() })
                    .border(
                        1.0,
                        if active {
                            text_primary().alpha(0.55)
                        } else {
                            border_subtle()
                        },
                    )
                    .hover(bg_hover())
                    .on_press(move |s: &mut CompanionState| {
                        s.cloud_stt_url_edit = TextEdit::new(&target_url);
                        s.cloud_stt_model_edit = TextEdit::new(&target_model);
                        s.apply_cloud_stt();
                    })
                    .child(
                        text(label)
                            .font(inter_style(11.0, if active { 600.0 } else { 400.0 }).lh(14.0))
                            .color(if active { text_primary() } else { text_muted() }),
                    ),
            );
        }

        let key_input = TextInput::new(&s.cloud_stt_key_edit)
            .secure()
            .width(None)
            .placeholder("sk-... / gsk_...")
            .on_edit(|s: &mut CompanionState| &mut s.cloud_stt_key_edit)
            .on_blur(|s: &mut CompanionState, _| s.apply_cloud_stt())
            .label("Cloud Speech API key")
            .build(k);

        let url_input = TextInput::new(&s.cloud_stt_url_edit)
            .width(None)
            .placeholder("https://api.openai.com/v1")
            .on_edit(|s: &mut CompanionState| &mut s.cloud_stt_url_edit)
            .on_blur(|s: &mut CompanionState, _| s.apply_cloud_stt())
            .label("Base URL (optional)")
            .build(k);

        let model_input = TextInput::new(&s.cloud_stt_model_edit)
            .width(None)
            .placeholder("whisper-1")
            .on_edit(|s: &mut CompanionState| &mut s.cloud_stt_model_edit)
            .on_blur(|s: &mut CompanionState, _| s.apply_cloud_stt())
            .label("Model")
            .build(k);

        let lang_input = TextInput::new(&s.cloud_stt_lang_edit)
            .width(None)
            .placeholder("auto (e.g. en, bn)")
            .on_edit(|s: &mut CompanionState| &mut s.cloud_stt_lang_edit)
            .on_blur(|s: &mut CompanionState, _| s.apply_cloud_stt())
            .label("Language (optional)")
            .build(k);

        let status_el = if let Some(ref err) = s.voice_ui.last_error {
            text(err.clone())
                .font(inter_style(12.0, 500.).lh(16.))
                .color(warning_color())
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
        } else {
            text(s.voice_ui.backend_label.clone())
                .font(inter_style(12.0, 500.).lh(16.))
                .color(if s.voice_ui.ready { success_color() } else { text_muted() })
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
        };

        body = body
            .child(presets)
            .child(
                (if stack { col() } else { row() })
                    .w_full()
                    .gap(12.)
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .gap(4.0)
                            .child(field_label("API key"))
                            .child(key_input),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .gap(4.0)
                            .child(field_label("Base URL (blank = OpenAI)"))
                            .child(url_input),
                    ),
            )
            .child(
                (if stack { col() } else { row() })
                    .w_full()
                    .gap(12.)
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .gap(4.0)
                            .child(field_label("Model"))
                            .child(model_input),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .gap(4.0)
                            .child(field_label("Language hint (optional)"))
                            .child(lang_input),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .items_center()
                    .child(
                        Button::new("Apply & reload")
                            .variant(ButtonVariant::Contrast)
                            .control_size(ControlSize::Small)
                            .on_press(|s: &mut CompanionState| s.apply_cloud_stt())
                            .build(k)
                            .key("btn-apply-cloud-stt"),
                    )
                    .child(status_el),
            );
    }

    section_card("Cloud Speech API", body)
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn spoken_replies(s: &CompanionState, k: &Kit, stack: bool) -> El {
    let on = s.cfg_snapshot.voice.feedback_mode != buadive_core::VoiceFeedbackMode::Silent;
    if matches!(s.speech_pack, SpeechPack::Ready) {
        return toggle_row(
            "Read replies aloud",
            "Piper · Lessac, English. The mic listens for “shush” or “quiet” during playback when speech recognition is ready.",
            on, "sw-read-replies", move |s| s.read_replies(!on), k,
        );
    }
    let mut line = if stack { col().w_full() } else { row().w_full().items_center().justify_between() };
    line = line.gap(14.).py(6.).child(col().min_w(0.).shrink().grow(1.).gap(4.)
        .child(text("Read replies aloud").font(inter_style(14., 510.)).color(text_primary()))
        .child(text("Piper · Lessac, English · 86 MB. Runs locally. The mic listens for “shush” or “quiet” during playback.")
            .w_full().wrap().font(inter_style(12.5, 420.).lh(18.)).color(text_dim())));
    match &s.speech_pack {
        SpeechPack::Installing(percent) => line.child(field_label(&format!("Installing {percent}%"))),
        status => {
            let failed = matches!(status, SpeechPack::Failed(_));
            let action = Button::new(if failed { "Retry" } else { "Install and enable" })
                .variant(ButtonVariant::Contrast).control_size(ControlSize::Small)
                .on_press(|s: &mut CompanionState| s.install_speech_pack()).build(k).key("install-piper");
            let mut block = col().w_full().child(line.child(action));
            if let SpeechPack::Failed(message) = status {
                block = block.child(field_label(&format!("Could not install the voice. {message}")));
            }
            block
        }
    }
}
