use super::{
    player::Player,
    plots::Waveform,
    theme,
    track_eq::TrackEq,
    worker::{self, Event, TrackResult},
};
use crate::{
    analysis::playback_spectrum::PlaybackSpectrum,
    audio,
    config::{EqBand, Settings},
};
use eframe::egui;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
};

pub struct Track {
    pub path: PathBuf,
    pub status: String,
    pub result: Option<Arc<TrackResult>>,
    pub(super) eq: TrackEq,
    /// Recovered immutable input remains usable if its original file moved.
    pub recovered_source: Option<Arc<audio::Audio>>,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum JobKind {
    Analyze,
    Master,
    Export,
    ReviewedExport,
    Suggest,
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum TrackScope {
    #[default]
    Selected,
    Queue,
}
pub struct MasterCraftApp {
    pub(super) recovery: super::recovery_state::RecoveryState,
    pub(super) support_report: super::support_report_state::SupportReportState,
    pub(super) updates: super::update_state::UpdateState,
    pub(super) experience: super::user_experience::UserExperience,
    pub(super) preferences: Option<super::desktop_preferences::PreferencePersistence>,
    pub studio: super::studio::Studio,
    pub brand: super::brand_art::BrandArt,
    pub settings: Settings,
    pub root: PathBuf,
    pub tracks: Vec<Track>,
    pub selected: Option<usize>,
    pub(super) track_scope: TrackScope,
    pub(super) export_queue: super::export_queue::ExportQueue,
    pub busy: bool,
    pub status: String,
    pub progress: f32,
    pub error: Option<String>,
    pub eq_dirty: bool,
    pub eq_live: super::eq_live_control::EqLiveState,
    pub tab: usize,
    pub selected_band: usize,
    pub(super) tx: Sender<Event>,
    pub(super) rx: Receiver<Event>,
    pub(super) active_job: Option<JobKind>,
    pub(super) cancel: Arc<AtomicBool>,
    pub player: Player,
    pub waveform: Waveform,
    pub eq_waveform: Waveform,
    pub playback_spectrum: PlaybackSpectrum,
    pub suggested_eq: Option<Vec<EqBand>>,
    pub suggestion_note: Option<String>,
    pub loaded: Option<usize>,
    pub loaded_eq: bool,
    pub volume: f32,
    pub match_levels: bool,
    pub(super) capture: Option<super::ui_capture::UiCapture>,
    pub(super) capture_session: bool,
    pub(super) capture_keep_open: bool,
    pub(super) capture_settings_scroll: Option<f32>,
    pub(super) capture_workspace_scroll: Option<f32>,
}
impl MasterCraftApp {
    pub fn new(cc: &eframe::CreationContext<'_>, files: Vec<PathBuf>, auto_master: bool) -> Self {
        Self::with_initial_settings(cc, files, auto_master, None)
    }
    pub fn with_initial_settings(
        cc: &eframe::CreationContext<'_>,
        files: Vec<PathBuf>,
        auto_master: bool,
        initial: Option<Settings>,
    ) -> Self {
        Self::with_preferences_root(cc, files, auto_master, initial, None)
    }
    /// Renderer diagnostics use private preferences and recovery before the first frame.
    #[doc(hidden)]
    pub fn for_doctor_capture(
        cc: &eframe::CreationContext<'_>,
        files: Vec<PathBuf>,
        private_root: PathBuf,
    ) -> Self {
        Self::with_preferences_root(cc, files, false, None, Some(private_root))
    }
    /// Diagnostic renderer runs isolate preferences and recovery before construction.
    #[doc(hidden)]
    pub fn with_private_capture_root(
        cc: &eframe::CreationContext<'_>,
        files: Vec<PathBuf>,
        auto_master: bool,
        initial: Option<Settings>,
        private_root: PathBuf,
    ) -> Self {
        Self::with_preferences_root(cc, files, auto_master, initial, Some(private_root))
    }
    fn with_preferences_root(
        cc: &eframe::CreationContext<'_>,
        files: Vec<PathBuf>,
        auto_master: bool,
        initial: Option<Settings>,
        private_root: Option<PathBuf>,
    ) -> Self {
        theme::apply(&cc.egui_ctx);
        let root = crate::paths::app_root();
        let settings_path = private_root
            .as_ref()
            .map_or_else(crate::paths::settings_file, |root| {
                root.join("preferences/rust-settings.json")
            });
        let explicit_eq = initial.as_ref().map(TrackEq::capture);
        let (mut settings, mut error) =
            super::desktop_preferences::load_mastering_settings(&settings_path, initial);
        if settings.out_dir == *"output" {
            settings.out_dir = private_root.as_ref().unwrap_or(&root).join("output");
        }
        let (tx, rx) = mpsc::channel();
        let settings_valid = error.is_none();
        let desktop_path = settings_path.with_file_name("desktop-preferences.json");
        let (mut desktop, desktop_valid) = if desktop_path.exists() {
            match super::desktop_preferences::DesktopPreferences::load(&desktop_path) {
                Ok(value) => (value, true),
                Err(e) => {
                    let message = format!(
                        "Desktop preferences could not be loaded; file preserved. Use Save settings to replace it: {e:#}"
                    );
                    error = Some(error.map_or_else(
                        || message.clone(),
                        |previous| format!("{previous}\n{message}"),
                    ));
                    (Default::default(), false)
                }
            }
        } else {
            (Default::default(), true)
        };
        desktop.resolve_output(&settings.out_dir);
        let mut studio = super::studio::Studio::new(settings.out_dir.clone());
        desktop.apply(&mut studio);
        let preferences = Some(super::desktop_preferences::PreferencePersistence::new(
            settings_path.clone(),
            &settings,
            settings_valid,
            desktop_path,
            &desktop,
            desktop_valid,
        ));
        let mut app = Self {
            recovery: super::recovery_state::RecoveryState::load(
                private_root
                    .as_ref()
                    .map(|root| root.join("recovery"))
                    .or_else(crate::paths::recovery_root),
                settings_path.with_file_name("recovery-preferences.json"),
            ),
            support_report: Default::default(),
            updates: super::update_state::UpdateState::load(
                settings_path.with_file_name("update-preferences.json"),
            ),
            experience: super::user_experience::UserExperience::load(
                settings_path.with_file_name("interface-preferences.json"),
            ),
            preferences,
            studio,
            brand: super::brand_art::BrandArt::new(&cc.egui_ctx),
            settings,
            root,
            tracks: vec![],
            selected: None,
            track_scope: TrackScope::Selected,
            export_queue: Default::default(),
            busy: false,
            status: "Ready for a new session".into(),
            progress: 0.,
            error,
            eq_dirty: false,
            eq_live: Default::default(),
            tab: 0,
            selected_band: 3,
            tx,
            rx,
            active_job: None,
            cancel: Arc::new(AtomicBool::new(false)),
            player: Player::default(),
            waveform: Waveform::default(),
            eq_waveform: Waveform::default(),
            playback_spectrum: PlaybackSpectrum::default(),
            suggested_eq: None,
            suggestion_note: None,
            loaded: None,
            loaded_eq: false,
            volume: desktop.volume(),
            match_levels: desktop.match_levels(),
            capture: None,
            capture_session: false,
            capture_keep_open: false,
            capture_settings_scroll: None,
            capture_workspace_scroll: None,
        };
        app.add_paths(files);
        if let Some(eq) = explicit_eq {
            eq.apply(&mut app.settings);
            for track in &mut app.tracks {
                track.eq = eq.clone();
            }
        }
        if auto_master && !app.tracks.is_empty() {
            app.start_tracks(false, TrackScope::Queue, &cc.egui_ctx);
        }
        app
    }
    pub fn capture_ui_once(&mut self, destination: PathBuf, failed: Arc<AtomicBool>) {
        self.capture_session = true;
        self.experience.suppress_automatic_offer();
        self.capture = Some(super::ui_capture::UiCapture::new(destination, failed));
    }
    #[doc(hidden)]
    pub fn configure_doctor_capture(&mut self, ctx: &egui::Context) -> anyhow::Result<()> {
        let capture = self
            .capture
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("Doctor capture requires an active UI capture"))?;
        capture.require_doctor_scan();
        self.tab = 3;
        super::studio::doctor_capture::request(ctx);
        Ok(())
    }
    #[doc(hidden)]
    pub fn configure_recovery_capture(
        &mut self,
        root: PathBuf,
        wait: bool,
        restore: bool,
        keep_open: bool,
    ) {
        self.recovery.shutdown(false);
        self.recovery = super::recovery_state::RecoveryState::diagnostic(root);
        self.recovery.capture_wait = wait;
        self.recovery.diagnostic_restore = restore;
        self.capture_keep_open = keep_open;
    }
    pub fn capture_learning_at(&mut self, view: &str) {
        use super::user_experience::HelpPage;
        match view {
            "welcome" => self.experience.welcome_open = true,
            "tour" => self.experience.tour_open = true,
            "terms" => self.experience.help_page = Some(HelpPage::Terms),
            "mcp" => self.experience.help_page = Some(HelpPage::Assistant),
            "updates" => self.experience.help_page = Some(HelpPage::Updates),
            "report" => self.experience.help_page = Some(HelpPage::ReportProblem),
            "report-preview" => {
                self.experience.help_page = Some(HelpPage::ReportProblem);
                self.support_report.title = "Example: export stops before saving".into();
                self.support_report.details="1. Load the example WAV.\n2. Prepare a master.\n3. Choose Export.\nExpected: a saved WAV. Observed: an error message.\nThis is a demonstration report; no recording is attached.".into();
                let context = super::support_report_state::context(self);
                self.support_report.build(context);
            }
            "recovery" => self.experience.help_page = Some(HelpPage::Recovery),
            _ => self.experience.help_page = Some(HelpPage::Start),
        }
        self.experience.request_dialog_focus = true;
    }
    pub fn capture_settings_at(&mut self, offset: f32) {
        self.capture_settings_scroll = Some(offset);
    }
    pub fn capture_workspace_at(&mut self, offset: f32) {
        self.capture_workspace_scroll = Some(offset);
    }
    pub fn add_paths(&mut self, files: Vec<PathBuf>) {
        for file in files {
            if file.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&file) {
                    self.add_paths(
                        entries
                            .filter_map(|e| e.ok().map(|e| e.path()))
                            .filter(|p| p.is_file())
                            .collect(),
                    );
                }
                continue;
            }
            if audio::supported(&file) && !self.tracks.iter().any(|t| t.path == file) {
                self.tracks.push(Track {
                    path: file,
                    status: "Ready".into(),
                    result: None,
                    eq: TrackEq::default(),
                    recovered_source: None,
                });
            }
        }
        if self.selected.is_none() && !self.tracks.is_empty() {
            self.select_track(Some(0));
        }
    }
    pub fn pick_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("Audio", audio::EXTENSIONS)
            .pick_files()
        {
            self.add_paths(files);
        }
    }
    pub(super) fn example_path(&self) -> Option<PathBuf> {
        super::bundled_resources::file(
            &self.root,
            &[
                "Examples/demo-input.wav".into(),
                "examples/audio/demo-input.wav".into(),
            ],
        )
    }
    pub(super) fn add_example(&mut self) {
        if let Some(path) = self.example_path() {
            self.add_paths(vec![path]);
            self.status =
                "Example added · Analyze to learn about the mix, or Master to prepare a preview"
                    .into();
        }
    }
    pub fn start(&mut self, analysis: bool, ctx: &egui::Context) {
        self.start_tracks(analysis, self.track_scope, ctx);
    }
    fn start_tracks(&mut self, analysis: bool, scope: TrackScope, ctx: &egui::Context) {
        if self.busy || self.tracks.is_empty() {
            return;
        }
        if let Err(e) = self.settings.validate() {
            self.error = Some(format!("{e:#}"));
            return;
        }
        let files = self.batch_inputs(scope);
        if files.is_empty() {
            return;
        }
        let queue = files.len() > 1;
        self.busy = true;
        self.active_job = Some(if analysis {
            JobKind::Analyze
        } else {
            JobKind::Master
        });
        self.error = None;
        self.cancel.store(false, Ordering::Relaxed);
        self.progress = 0.;
        self.player.stop();
        self.status = match (analysis, queue) {
            (true, true) => "Analyzing queue",
            (false, true) => "Mastering queue",
            (true, false) => "Analyzing selected track",
            (false, false) => "Mastering selected track",
        }
        .into();
        worker::batch(
            files,
            self.settings.clone(),
            analysis,
            self.tx.clone(),
            self.cancel.clone(),
            ctx.clone(),
            self.root.clone(),
        );
    }
    pub(super) fn batch_inputs(&self, scope: TrackScope) -> Vec<worker::BatchInput> {
        self.tracks
            .iter()
            .enumerate()
            .filter(|(i, _)| scope == TrackScope::Queue || self.selected == Some(*i))
            .map(|(i, track)| worker::BatchInput {
                index: i,
                path: track.path.clone(),
                audio: track.recovered_source.clone(),
                previous: track.result.clone(),
                eq: self.track_eq(i),
            })
            .collect()
    }
    pub fn export_revision(&mut self, ctx: &egui::Context) {
        if let Some((i, result)) = self.current() {
            if result.report.as_ref().is_some_and(|report| {
                super::mastering_preview_state::direction_changed(report, &self.settings)
            }) {
                self.error = Some("The mastering direction has changed. Re-master to prepare those choices before exporting. The previous preview is still available for comparison.".into());
                return;
            }
            self.busy = true;
            self.active_job = Some(JobKind::Export);
            self.error = None;
            self.cancel.store(false, Ordering::Relaxed);
            self.status = "Exporting selected revision".into();
            super::eq_jobs::export_selected(
                i,
                self.tracks[i].path.clone(),
                result,
                self.settings.clone(),
                self.tx.clone(),
                self.cancel.clone(),
                ctx.clone(),
            );
        }
    }
    pub fn current(&self) -> Option<(usize, Arc<TrackResult>)> {
        self.selected.and_then(|i| {
            self.tracks
                .get(i)
                .and_then(|t| t.result.clone())
                .map(|r| (i, r))
        })
    }
    pub(super) fn mastering_direction_changed(&self) -> bool {
        self.current()
            .and_then(|(_, result)| {
                result.report.as_ref().map(|report| {
                    super::mastering_preview_state::direction_changed(report, &self.settings)
                })
            })
            .unwrap_or(false)
    }
    pub fn suggest_eq(&mut self, ctx: &egui::Context) {
        if let Some((index, result)) = self.current() {
            self.busy = true;
            self.active_job = Some(JobKind::Suggest);
            self.error = None;
            self.cancel.store(false, Ordering::Relaxed);
            self.status = "Measuring a deterministic EQ suggestion".into();
            worker::suggest_eq(
                index,
                result,
                self.settings.clone(),
                self.tx.clone(),
                self.cancel.clone(),
                ctx.clone(),
            );
        }
    }
    pub fn save_settings(&mut self) {
        self.persist_preferences(true, true);
    }
}
