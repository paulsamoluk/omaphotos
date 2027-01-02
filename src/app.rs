use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use iced::event;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::mouse;
use iced::time;
use iced::widget::{
    button, canvas, column, container, image as iced_image, mouse_area, operation, pick_list,
    responsive, row, scrollable, shader, slider, space, stack, text, text_input, toggler, tooltip,
};
use iced::window;
use iced::{
    Alignment, Background, Border, Color, Element, Event, Length, Padding, Point, Rectangle,
    Shadow, Size, Subscription, Task, Theme, Vector,
};

use crate::decoder::{
    DecodedPhoto, ThumbnailData, decode_photo, generate_thumbnail, paired_raw_ext,
    scan_folder_with_options,
};
use crate::export::{ExportPreset, ExportSummary, TrashSummary, export_photos, move_to_trash};
use crate::histogram::HistogramWidget;
use crate::icons::{IconKind, ToneCurveEvent, tone_curve_widget, toolbar_icon};
use crate::import::{
    ImportCandidate, ImportSummary, execute_import, refresh_duplicate_flags, scan_import_source,
};
use crate::library::{
    CropAspect, CullFlag, GridFilter, GridSort, LibraryIndex, LibraryScope, PhotoEdits,
    date_day_key, date_sort_key, format_day_label, format_month_label,
};
use crate::photo_shader::{
    CanvasEvent, FilterMode, PhotoCanvasProgram, RenderSettings, ViewTransform, detect_gpu_info,
};
use crate::settings::{
    AppSettings, DriveEntry, default_pictures_dir, list_external_drives, list_subfolders,
    settings_path,
};
use crate::theme::{AppPalette, system_fonts};
use crate::xmp;

static NEXT_PHOTO_ID: AtomicU64 = AtomicU64::new(1);

fn next_photo_id() -> u64 {
    NEXT_PHOTO_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Grid,
    Photo,
    Compare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Info,
    Edit,
    RenderLab,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridInfoField {
    Filename,
    Flag,
    Rating,
    Dimensions,
    Camera,
    Date,
}

#[derive(Debug, Clone, Copy)]
struct GridContextMenu {
    position: Point,
    target: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenFolderDialog,
    FolderSelected(Option<PathBuf>),
    NavigateFolder(PathBuf),
    SelectTreeFolder(PathBuf),
    ToggleTreeExpand(PathBuf),
    NavigateUp,
    ToggleFavoriteCurrent,
    RemoveFavorite(PathBuf),
    RefreshDrives,
    ToggleIncludeSubfolders,
    ToggleSidebar,
    ToggleSettings,
    ToggleImport,
    ImportPickSourceDialog,
    ImportSourceChosen(Option<PathBuf>),
    ImportSelectSource(PathBuf),
    ImportScanned {
        source: PathBuf,
        candidates: Vec<ImportCandidate>,
    },
    ImportThumbDecoded(Result<ThumbnailData, String>),
    ImportToggleCandidate(usize),
    ImportSelectAll,
    ImportSelectNewOnly,
    ImportSelectNone,
    ImportPickDestDialog,
    ImportDestChosen(Option<PathBuf>),
    ImportSubfolderChanged(String),
    ImportExecute,
    ImportFinished(Result<ImportSummary, String>),
    ImportOpenDestination(PathBuf),
    SetXmpSidecars(bool),
    SyncFolderXmpNow,
    SaveRenderDefaults,
    SetViewMode(ViewMode),
    OpenPhotoAt(usize),
    GridTileClicked(usize),
    GridSelectAllVisible,
    GridClearSelection,
    StartBatchTagging,
    StopBatchTagging,
    BatchTagInputChanged(String),
    ApplyBatchTags,
    ApplyBatchTagSuggestion(String),
    BatchSetCullFlag(CullFlag),
    SelectIndex(usize),
    NextPhoto,
    PrevPhoto,
    PhotoDecoded {
        path: PathBuf,
        icc_enabled: bool,
        result: Result<Arc<DecodedPhoto>, String>,
    },
    ThumbnailDecoded(u64, Result<ThumbnailData, String>),
    Canvas(CanvasEvent),
    SetFilter(FilterMode),
    ToggleLinearLight(bool),
    SetSharpen(f32),
    ToggleIcc(bool),
    ToggleCompare,
    ToggleSplitWipe,
    ToggleLoupe,
    ToggleFocusPeaking,
    ToggleClippingOverlay,
    SetPairRawFiles(bool),
    ToggleImmersion,
    ToggleFullscreen,
    ExitFullscreen,
    FullscreenMouseMoved,
    FullscreenHudTick,
    ToggleRenderLab,
    SetInspectorTab(InspectorTab),
    SetSettingsTab(SettingsTab),
    ToggleFilmstrip,
    FilmstripHover(bool),
    FilmstripWheel(f32),
    ZoomFit,
    ZoomActual,
    ZoomStep(f32),
    SetCullFlag(CullFlag),
    SetCullFlagAt(usize, CullFlag),
    SetRating(u8),
    ToggleTwoUpCompare,
    CompareStepRight(isize),
    StartTagEditing,
    StopTagEditing,
    TagInputChanged(String),
    CommitTagInput,
    ApplyTagSuggestion(String),
    RemoveTag(String),
    SetGridFilter(GridFilter),
    SetGridSort(GridSort),
    OpenLibraryScope(LibraryScope),
    ToggleLibraryTags,
    ToggleLibraryTimeline,
    SetCameraFilter(Option<String>),
    SetTagFilter(Option<String>),
    StartSearch,
    StopSearch,
    SearchQueryChanged(String),
    ResetGridFilters,
    ExportPicksDialog,
    OpenExportModal(bool),
    CloseExportModal,
    SetExportPreset(ExportPreset),
    ExportChooseDest,
    ExportPicksDestChosen(Option<PathBuf>),
    RunSmartExport,
    ExportFinished(Result<ExportSummary, String>),
    RotateActive(i8),
    SetStraighten(f32),
    SetCropAspect(CropAspect),
    SetCropScale(f32),
    SetCropOffsetX(f32),
    SetCropOffsetY(f32),
    SetExposure(f32),
    SetContrast(f32),
    SetHighlights(f32),
    SetShadows(f32),
    SetTemperature(f32),
    SetTint(f32),
    SetSaturation(f32),
    SetCurveShadows(f32),
    SetCurveMidtones(f32),
    SetCurveHighlights(f32),
    ToneCurve(ToneCurveEvent),
    SetVignette(f32),
    ResetPhotoEdits,
    CopyPhotoEdits,
    PastePhotoEdits,
    UndoEdit,
    RedoEdit,
    RequestTrashRejects,
    CancelTrashRejects,
    ConfirmTrashRejects,
    TrashFinished(Result<TrashSummary, String>),
    ClearActionNotice,
    SetGridThumbSize(f32),
    GridScrolled(f32),
    ToggleGridViewOptionsBar,
    SetGridShowInfo(bool),
    ToggleGridInfoField(GridInfoField),
    GridRightClickPos(Point),
    GridTileRightClicked(usize),
    GridBackgroundRightClicked(Point),
    CloseGridContextMenu,
    ContextMenuNoOp,
    ContextMenuOpenPhoto(usize),
    ContextMenuSetFlag(usize, CullFlag),
    ContextMenuSetRating(usize, u8),
    ContextMenuToggleOptionsBar,
    ContextMenuSelectAll,
    ContextMenuClearSelection,
    ModifiersChanged(Modifiers),
    KeyPressed(Key, Modifiers),
}

struct ImportState {
    open: bool,
    source_dir: Option<PathBuf>,
    scanning: bool,
    candidates: Vec<ImportCandidate>,
    thumbnails: HashMap<PathBuf, iced_image::Handle>,
    dest_base: PathBuf,
    new_subfolder: String,
    importing: bool,
    status: Option<String>,
    last_imported_dir: Option<PathBuf>,
    last_clicked: Option<usize>,
}

impl ImportState {
    fn new(default_dest: PathBuf) -> Self {
        Self {
            open: false,
            source_dir: None,
            scanning: false,
            candidates: Vec::new(),
            thumbnails: HashMap::new(),
            dest_base: default_dest,
            new_subfolder: String::new(),
            importing: false,
            status: None,
            last_imported_dir: None,
            last_clicked: None,
        }
    }

    fn effective_dest(&self) -> PathBuf {
        let sub = self.new_subfolder.trim();
        if sub.is_empty() {
            self.dest_base.clone()
        } else {
            self.dest_base.join(sub)
        }
    }
}

pub struct OmaphotosApp {
    palette: AppPalette,
    library: LibraryIndex,
    app_settings: AppSettings,

    view_mode: ViewMode,
    folder: Option<PathBuf>,
    tree_root: PathBuf,
    expanded_dirs: HashSet<PathBuf>,
    dir_children_cache: HashMap<PathBuf, Vec<PathBuf>>,
    external_drives: Vec<DriveEntry>,

    files: Vec<PathBuf>,
    current_index: usize,
    active_photo: Option<Arc<DecodedPhoto>>,
    compare_right_index: usize,
    compare_right_photo: Option<Arc<DecodedPhoto>>,
    loading_active: bool,
    error_message: Option<String>,

    /// Small cache of recently decoded full-res photos (keyed by (path, apply_icc))
    photo_cache: HashMap<(PathBuf, bool), Arc<DecodedPhoto>>,
    in_flight_decodes: HashSet<(PathBuf, bool)>,

    /// Disk-backed thumbnails for Grid View & Filmstrip
    thumbnails: HashMap<PathBuf, iced_image::Handle>,
    thumb_queue: VecDeque<PathBuf>,
    thumb_generation: Arc<AtomicU64>,

    settings: RenderSettings,
    transform: ViewTransform,
    viewport_logical: [f32; 2],
    scale_factor_bits: Arc<AtomicU32>,

    grid_filter: GridFilter,
    grid_sort: GridSort,
    library_scope: Option<LibraryScope>,
    library_tags_expanded: bool,
    library_timeline_expanded: bool,
    camera_filter: Option<String>,
    tag_filter: Option<String>,
    search_query: String,
    editing_search: bool,
    search_input_id: iced::widget::Id,
    confirm_trash_rejects: bool,
    action_notice: Option<String>,
    export_modal_open: bool,
    export_picks_mode: bool,
    export_preset: ExportPreset,
    export_dest: PathBuf,
    exporting_now: bool,
    copied_edits: Option<PhotoEdits>,
    edit_undo: HashMap<PathBuf, Vec<PhotoEdits>>,
    edit_redo: HashMap<PathBuf, Vec<PhotoEdits>>,
    last_edit_op: Option<(PathBuf, &'static str, Instant)>,
    grid_thumb_size: f32,
    grid_scroll_id: iced::widget::Id,
    grid_scroll_y: f32,
    show_grid_view_options: bool,
    grid_context_menu: Option<GridContextMenu>,
    last_right_click_pos: Point,
    grid_selected: HashSet<usize>,
    grid_anchor: Option<usize>,
    editing_batch_tags: bool,
    batch_tag_input: String,
    batch_tag_input_id: iced::widget::Id,
    batch_tag_status: Option<String>,

    immersion_mode: bool,
    fullscreen_mode: bool,
    fullscreen_prev_view: Option<ViewMode>,
    fullscreen_hud_until: Option<Instant>,
    show_render_lab: bool,
    inspector_tab: InspectorTab,
    show_filmstrip: bool,
    filmstrip_id: iced::widget::Id,
    filmstrip_hovered: bool,
    show_settings: bool,
    settings_tab: SettingsTab,
    settings_status: Option<String>,

    editing_tags: bool,
    tag_input: String,
    tag_input_id: iced::widget::Id,
    gpu_info: String,
    modifiers: Modifiers,
    import: ImportState,
}

impl OmaphotosApp {
    pub fn boot(initial_path: Option<PathBuf>) -> (Self, Task<Message>) {
        let app_settings = AppSettings::load();
        let initial_render = RenderSettings {
            filter_mode: app_settings.default_filter,
            linear_light: app_settings.default_linear_light,
            sharpen: app_settings.default_sharpen,
            apply_icc: app_settings.default_icc,
            ..RenderSettings::default()
        };

        let default_browse = app_settings
            .last_folder
            .clone()
            .filter(|p| p.is_dir())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/"));

        let mut dir_children_cache = HashMap::new();
        dir_children_cache.insert(default_browse.clone(), list_subfolders(&default_browse));
        let external_drives = list_external_drives();
        let default_import_dest = default_pictures_dir().unwrap_or_else(|| default_browse.clone());

        let mut app = Self {
            palette: AppPalette::load(),
            library: LibraryIndex::load(),
            app_settings,
            view_mode: ViewMode::Grid,
            folder: None,
            tree_root: default_browse,
            expanded_dirs: HashSet::new(),
            dir_children_cache,
            external_drives,
            files: Vec::new(),
            current_index: 0,
            active_photo: None,
            compare_right_index: 0,
            compare_right_photo: None,
            loading_active: false,
            error_message: None,
            photo_cache: HashMap::new(),
            in_flight_decodes: HashSet::new(),
            thumbnails: HashMap::new(),
            thumb_queue: VecDeque::new(),
            thumb_generation: Arc::new(AtomicU64::new(0)),
            settings: initial_render,
            transform: ViewTransform::default(),
            viewport_logical: [1200.0, 800.0],
            scale_factor_bits: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            grid_filter: GridFilter::All,
            grid_sort: GridSort::DateNewest,
            library_scope: None,
            library_tags_expanded: false,
            library_timeline_expanded: false,
            camera_filter: None,
            tag_filter: None,
            search_query: String::new(),
            editing_search: false,
            search_input_id: iced::widget::Id::new("omaphotos_search_input"),
            confirm_trash_rejects: false,
            action_notice: None,
            export_modal_open: false,
            export_picks_mode: true,
            export_preset: ExportPreset::Original,
            export_dest: default_pictures_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("Omaphotos Export"),
            exporting_now: false,
            copied_edits: None,
            edit_undo: HashMap::new(),
            edit_redo: HashMap::new(),
            last_edit_op: None,
            grid_thumb_size: 210.0,
            grid_scroll_id: iced::widget::Id::new("omaphotos_grid_scroll"),
            grid_scroll_y: 0.0,
            show_grid_view_options: false,
            grid_context_menu: None,
            last_right_click_pos: Point::ORIGIN,
            grid_selected: HashSet::new(),
            grid_anchor: None,
            editing_batch_tags: false,
            batch_tag_input: String::new(),
            batch_tag_input_id: iced::widget::Id::new("omaphotos_batch_tag_input"),
            batch_tag_status: None,
            immersion_mode: false,
            fullscreen_mode: false,
            fullscreen_prev_view: None,
            fullscreen_hud_until: None,
            show_render_lab: true,
            inspector_tab: InspectorTab::Info,
            show_filmstrip: true,
            filmstrip_id: iced::widget::Id::new("omaphotos_filmstrip"),
            filmstrip_hovered: false,
            show_settings: false,
            settings_tab: SettingsTab::General,
            settings_status: None,
            editing_tags: false,
            tag_input: String::new(),
            tag_input_id: iced::widget::Id::new("omaphotos_tag_input"),
            gpu_info: detect_gpu_info(),
            modifiers: Modifiers::empty(),
            import: ImportState::new(default_import_dest),
        };

        let startup_path = initial_path.or_else(|| {
            app.app_settings
                .last_folder
                .clone()
                .filter(|p| p.is_dir())
        });

        let task = if let Some(path) = startup_path {
            // Preserve the parent/saved tree_root so sibling folders stay visible around the active folder
            let target_dir = if path.is_file() {
                path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| path.clone())
            } else {
                path.clone()
            };
            let preferred_root = app
                .app_settings
                .last_tree_root
                .clone()
                .filter(|r| r.is_dir() && target_dir.starts_with(r))
                .or_else(|| target_dir.parent().map(|p| p.to_path_buf()))
                .unwrap_or_else(|| target_dir.clone());

            app.tree_root = preferred_root.clone();
            app.dir_children_cache.clear();
            app.expanded_dirs.clear();
            app.ensure_dir_children(&preferred_root);

            // Auto-expand intermediate ancestors between tree_root and target_dir
            let mut cur = target_dir.parent();
            while let Some(anc) = cur {
                if anc == preferred_root.as_path() || !anc.starts_with(&preferred_root) {
                    break;
                }
                let anc_buf = anc.to_path_buf();
                app.ensure_dir_children(&anc_buf);
                app.expanded_dirs.insert(anc_buf);
                cur = anc.parent();
            }

            let recursive = app.app_settings.include_subfolders;
            if path.is_file() {
                let files = scan_folder_with_options(&target_dir, recursive);
                let idx = files.iter().position(|p| p == &path).unwrap_or(0);
                app.view_mode = ViewMode::Photo;
                app.open_folder_with_index(target_dir, files, idx, false)
            } else {
                let files = scan_folder_with_options(&target_dir, recursive);
                app.view_mode = ViewMode::Grid;
                app.open_folder_with_index(target_dir, files, 0, false)
            }
        } else {
            Task::none()
        };

        (app, task)
    }

    pub fn title(&self) -> String {
        if let Some(path) = self.files.get(self.current_index) {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                return format!("{} — Omaphotos", name);
            }
        }
        "Omaphotos".to_string()
    }

    pub fn theme(&self) -> iced::Theme {
        self.palette.iced_theme()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = Vec::with_capacity(3);

        let kb = event::listen_with(|ev, status, _window| match ev {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                // Only fire global shortcuts when no text_input captured the key,
                // except Escape which always dismisses active text inputs / overlays.
                if status == event::Status::Ignored
                    || matches!(key.as_ref(), Key::Named(Named::Escape) | Key::Named(Named::F11))
                {
                    Some(Message::KeyPressed(key, modifiers))
                } else {
                    None
                }
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                Some(Message::ModifiersChanged(modifiers))
            }
            _ => None,
        });
        subs.push(kb);

        if self.filmstrip_hovered {
            let wheel = event::listen_with(|ev, _status, _window| match ev {
                Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                    let dy = match delta {
                        mouse::ScrollDelta::Lines { y, .. } => y * 90.0,
                        mouse::ScrollDelta::Pixels { y, .. } => y,
                    };
                    if dy.abs() > 0.01 {
                        Some(Message::FilmstripWheel(dy))
                    } else {
                        None
                    }
                }
                _ => None,
            });
            subs.push(wheel);
        }

        if self.fullscreen_mode {
            let fs_mouse = event::listen_with(|ev, _status, _window| match ev {
                Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                    Some(Message::FullscreenMouseMoved)
                }
                _ => None,
            });
            subs.push(fs_mouse);

            if self.fullscreen_hud_until.is_some() {
                subs.push(time::every(Duration::from_millis(400)).map(|_| Message::FullscreenHudTick));
            }
        }

        Subscription::batch(subs)
    }

    fn set_fullscreen(&mut self, enable: bool) -> Task<Message> {
        if enable {
            if self.files.is_empty() {
                return Task::none();
            }

            let mut load_task = Task::none();
            if self.view_mode == ViewMode::Grid {
                self.fullscreen_prev_view = Some(ViewMode::Grid);
                self.view_mode = ViewMode::Photo;
                load_task = self.load_current_and_neighbors();
            } else if !self.fullscreen_mode {
                self.fullscreen_prev_view = None;
            }

            self.show_settings = false;
            self.import.open = false;
            self.export_modal_open = false;
            self.editing_tags = false;
            self.editing_search = false;
            self.editing_batch_tags = false;
            self.grid_context_menu = None;
            self.fullscreen_mode = true;
            self.fullscreen_hud_until = Some(Instant::now() + Duration::from_millis(2500));

            let win_task = window::oldest()
                .and_then(|id| window::set_mode(id, window::Mode::Fullscreen));
            Task::batch([load_task, win_task])
        } else {
            if !self.fullscreen_mode {
                return Task::none();
            }
            self.fullscreen_mode = false;
            self.fullscreen_hud_until = None;
            if let Some(prev) = self.fullscreen_prev_view.take() {
                self.view_mode = prev;
            }
            window::oldest().and_then(|id| window::set_mode(id, window::Mode::Windowed))
        }
    }

    fn apply_active_edit(&mut self, op_key: &'static str, mutate: impl FnOnce(&mut PhotoEdits)) {
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };
        let old = self.library.get(&path).edits;
        let mut next = old;
        mutate(&mut next);
        if next == old {
            return;
        }
        let now = Instant::now();
        let coalesce = self.last_edit_op.as_ref().is_some_and(|(p, k, t)| {
            *p == path && *k == op_key && now.duration_since(*t) < Duration::from_millis(600)
        });
        if !coalesce {
            let stack = self.edit_undo.entry(path.clone()).or_default();
            stack.push(old);
            if stack.len() > 64 {
                stack.remove(0);
            }
        }
        self.edit_redo.remove(&path);
        self.last_edit_op = Some((path.clone(), op_key, now));
        self.library.set_edits(&path, next);
    }

    fn ensure_dir_children(&mut self, dir: &PathBuf) {
        if !self.dir_children_cache.contains_key(dir) {
            self.dir_children_cache
                .insert(dir.clone(), list_subfolders(dir));
        }
    }

    fn open_folder_with_index(
        &mut self,
        dir: PathBuf,
        files: Vec<PathBuf>,
        index: usize,
        reroot_tree: bool,
    ) -> Task<Message> {
        if reroot_tree || !dir.starts_with(&self.tree_root) {
            self.tree_root = dir.clone();
            self.expanded_dirs.clear();
            self.dir_children_cache.clear();
        }
        self.ensure_dir_children(&self.tree_root.clone());
        self.library_scope = None;
        self.folder = Some(dir.clone());
        self.app_settings.last_folder = Some(dir);
        self.app_settings.last_tree_root = Some(self.tree_root.clone());
        self.app_settings.save();

        // If XMP sidecars are enabled, import any existing .xmp ratings/picks/tags for this folder
        if self.app_settings.xmp_sidecars {
            for p in &files {
                if let Some(xm) = xmp::read_xmp_sidecar(p) {
                    if let Some(flag) = xm.flag {
                        self.library.set_flag(p, flag);
                    }
                    if let Some(rating) = xm.rating {
                        self.library.set_rating(p, rating);
                    }
                    if !xm.tags.is_empty() {
                        self.library.merge_xmp_tags(p, &xm.tags);
                    }
                }
            }
        }

        self.load_file_list(files, index)
    }

    fn open_library_scope(&mut self, scope: LibraryScope) -> Task<Message> {
        self.show_settings = false;
        self.import.open = false;
        self.view_mode = ViewMode::Grid;
        let files = self.library.query_scope(&scope);
        self.library_scope = Some(scope);
        self.load_file_list(files, 0)
    }

    fn load_file_list(&mut self, files: Vec<PathBuf>, index: usize) -> Task<Message> {
        self.files = files;
        self.current_index = index.min(self.files.len().saturating_sub(1));
        self.compare_right_index = if self.files.len() > 1 {
            (self.current_index + 1) % self.files.len()
        } else {
            self.current_index
        };
        self.active_photo = None;
        self.compare_right_photo = None;
        self.error_message = None;
        self.photo_cache.clear();
        self.in_flight_decodes.clear();
        self.thumbnails.clear();
        self.thumb_queue.clear();
        let generation = self.thumb_generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.transform = ViewTransform::default();
        self.grid_filter = GridFilter::All;
        self.camera_filter = None;
        self.tag_filter = None;
        self.search_query.clear();
        self.editing_search = false;
        self.confirm_trash_rejects = false;
        self.action_notice = None;
        self.grid_selected.clear();
        self.grid_anchor = None;
        self.editing_batch_tags = false;
        self.batch_tag_input.clear();
        self.batch_tag_status = None;
        self.grid_scroll_y = 0.0;

        if self.files.is_empty() {
            self.loading_active = false;
            return Task::none();
        }

        let mut tasks = Vec::new();
        tasks.push(self.reset_grid_scroll());
        tasks.push(self.load_current_and_neighbors());

        // Stream ALL thumbnails in the folder (no hard cap) with bounded concurrency (6 workers)
        // and generation-based instant cancellation when switching folders.
        self.thumb_queue = self.files.iter().cloned().collect();
        const THUMB_WORKERS: usize = 6;
        for _ in 0..THUMB_WORKERS {
            if let Some(t) = self.spawn_next_thumbnail(generation) {
                tasks.push(t);
            }
        }

        Task::batch(tasks)
    }

    fn spawn_next_thumbnail(&mut self, generation: u64) -> Option<Task<Message>> {
        let path = self.thumb_queue.pop_front()?;
        let gen_counter = Arc::clone(&self.thumb_generation);
        Some(Task::perform(
            async move {
                if gen_counter.load(Ordering::Relaxed) != generation {
                    return (generation, Err("cancelled".to_string()));
                }
                let res = tokio::task::spawn_blocking(move || {
                    if gen_counter.load(Ordering::Relaxed) != generation {
                        return Err("cancelled".to_string());
                    }
                    generate_thumbnail(&path, 220)
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
                (generation, res)
            },
            |(g, res)| Message::ThumbnailDecoded(g, res),
        ))
    }

    fn filtered_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                self.library.get(p).matches_filter(
                    self.grid_filter,
                    self.camera_filter.as_deref(),
                    self.tag_filter.as_deref(),
                    &self.search_query,
                    p,
                )
            })
            .map(|(i, _)| i)
            .collect();

        let fname_key = |idx: usize| -> String {
            self.files[idx]
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
        };

        match self.grid_sort {
            GridSort::Filename => {
                indices.sort_by(|&a, &b| fname_key(a).cmp(&fname_key(b)));
            }
            GridSort::DateNewest => {
                indices.sort_by(|&a, &b| {
                    let ma = self.library.get(&self.files[a]);
                    let mb = self.library.get(&self.files[b]);
                    let da = date_sort_key(ma.date_taken.as_deref());
                    let db = date_sort_key(mb.date_taken.as_deref());
                    match (da, db) {
                        (Some(ka), Some(kb)) => kb.cmp(&ka).then_with(|| fname_key(a).cmp(&fname_key(b))),
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => fname_key(a).cmp(&fname_key(b)),
                    }
                });
            }
            GridSort::DateOldest => {
                indices.sort_by(|&a, &b| {
                    let ma = self.library.get(&self.files[a]);
                    let mb = self.library.get(&self.files[b]);
                    let da = date_sort_key(ma.date_taken.as_deref());
                    let db = date_sort_key(mb.date_taken.as_deref());
                    match (da, db) {
                        (Some(ka), Some(kb)) => ka.cmp(&kb).then_with(|| fname_key(a).cmp(&fname_key(b))),
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => fname_key(a).cmp(&fname_key(b)),
                    }
                });
            }
            GridSort::Rating => {
                let flag_rank = |f: CullFlag| -> u8 {
                    match f {
                        CullFlag::Pick => 2,
                        CullFlag::Unflagged => 1,
                        CullFlag::Reject => 0,
                    }
                };
                indices.sort_by(|&a, &b| {
                    let ma = self.library.get(&self.files[a]);
                    let mb = self.library.get(&self.files[b]);
                    mb.rating
                        .cmp(&ma.rating)
                        .then_with(|| flag_rank(mb.flag).cmp(&flag_rank(ma.flag)))
                        .then_with(|| fname_key(a).cmp(&fname_key(b)))
                });
            }
            GridSort::Camera => {
                indices.sort_by(|&a, &b| {
                    let ma = self.library.get(&self.files[a]);
                    let mb = self.library.get(&self.files[b]);
                    match (ma.camera, mb.camera) {
                        (Some(ca), Some(cb)) => ca
                            .to_ascii_lowercase()
                            .cmp(&cb.to_ascii_lowercase())
                            .then_with(|| fname_key(a).cmp(&fname_key(b))),
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => fname_key(a).cmp(&fname_key(b)),
                    }
                });
            }
        }

        indices
    }

    fn available_cameras(&self) -> Vec<String> {
        let mut cams = BTreeSet::new();
        for p in &self.files {
            if let Some(cam) = self.library.get(p).camera {
                cams.insert(cam);
            }
        }
        cams.into_iter().collect()
    }

    fn available_folder_tags(&self) -> Vec<String> {
        let mut tags = BTreeSet::new();
        for p in &self.files {
            for t in self.library.get(p).tags {
                tags.insert(t);
            }
        }
        tags.into_iter().collect()
    }

    fn load_compare_right(&mut self) -> Task<Message> {
        let Some(right_path) = self.files.get(self.compare_right_index).cloned() else {
            self.compare_right_photo = None;
            return Task::none();
        };
        let icc = self.settings.apply_icc;
        if let Some(cached) = self.photo_cache.get(&(right_path.clone(), icc)).cloned() {
            self.compare_right_photo = Some(cached);
            Task::none()
        } else {
            if self
                .compare_right_photo
                .as_ref()
                .is_some_and(|p| p.path != right_path)
            {
                self.compare_right_photo = None;
            }
            if !self.in_flight_decodes.contains(&(right_path.clone(), icc)) {
                self.spawn_decode(right_path, icc)
            } else {
                Task::none()
            }
        }
    }

    fn load_current_and_neighbors(&mut self) -> Task<Message> {
        let Some(active_path) = self.files.get(self.current_index).cloned() else {
            self.active_photo = None;
            self.loading_active = false;
            return Task::none();
        };

        let icc = self.settings.apply_icc;
        let mut tasks = Vec::new();

        if let Some(cached) = self.photo_cache.get(&(active_path.clone(), icc)).cloned() {
            self.active_photo = Some(cached);
            self.loading_active = false;
            self.error_message = None;
        } else {
            if self
                .active_photo
                .as_ref()
                .is_some_and(|p| p.path != active_path)
            {
                self.active_photo = None;
            }
            self.loading_active = true;
            self.error_message = None;
            if !self.in_flight_decodes.contains(&(active_path.clone(), icc)) {
                tasks.push(self.spawn_decode(active_path, icc));
            }
        }

        let len = self.files.len();
        if len > 1 {
            let next_idx = (self.current_index + 1) % len;
            let prev_idx = (self.current_index + len - 1) % len;
            for idx in [next_idx, prev_idx] {
                if let Some(p) = self.files.get(idx).cloned() {
                    if !self.photo_cache.contains_key(&(p.clone(), icc))
                        && !self.in_flight_decodes.contains(&(p.clone(), icc))
                    {
                        tasks.push(self.spawn_decode(p, icc));
                    }
                }
            }
        }

        Task::batch(tasks)
    }

    fn spawn_decode(&mut self, path: PathBuf, icc_enabled: bool) -> Task<Message> {
        self.in_flight_decodes.insert((path.clone(), icc_enabled));
        let path_for_msg = path.clone();
        Task::perform(
            async move {
                let id = next_photo_id();
                tokio::task::spawn_blocking(move || {
                    decode_photo(&path, id, icc_enabled).map(Arc::new)
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |result| Message::PhotoDecoded {
                path: path_for_msg,
                icc_enabled,
                result,
            },
        )
    }

    fn current_fit_zoom(&self) -> f32 {
        let Some(photo) = &self.active_photo else {
            return 1.0;
        };
        let scale = f32::from_bits(self.scale_factor_bits.load(Ordering::Relaxed)).max(0.5);
        let vp_w = (self.viewport_logical[0] * scale).max(1.0);
        let vp_h = (self.viewport_logical[1] * scale).max(1.0);
        let margin = 20.0 * scale;
        let avail_w = (vp_w - margin * 2.0).max(1.0);
        let avail_h = (vp_h - margin * 2.0).max(1.0);
        (avail_w / photo.width as f32)
            .min(avail_h / photo.height as f32)
            .min(1.0)
    }

    fn step_filtered(&mut self, delta: isize) -> Task<Message> {
        let visible = self.filtered_indices();
        if visible.is_empty() {
            return Task::none();
        }
        let pos = visible
            .iter()
            .position(|&i| i == self.current_index)
            .unwrap_or(0);
        let next_pos = (pos as isize + delta).rem_euclid(visible.len() as isize) as usize;
        self.current_index = visible[next_pos];
        self.transform = ViewTransform::default();
        self.load_current_and_neighbors()
    }

    fn maybe_write_xmp(&mut self, path: &PathBuf) {
        if !self.app_settings.xmp_sidecars {
            return;
        }
        let meta = self.library.get(path);
        if let Err(e) = xmp::write_xmp_sidecar(path, meta.flag, meta.rating, &meta.tags) {
            self.error_message = Some(e);
        }
    }

    fn is_grid_visible(&self) -> bool {
        !self.fullscreen_mode
            && !self.show_settings
            && !self.import.open
            && !self.export_modal_open
            && self.view_mode == ViewMode::Grid
    }

    fn restore_grid_scroll_task(&self) -> Task<Message> {
        operation::scroll_to(
            self.grid_scroll_id.clone(),
            scrollable::AbsoluteOffset {
                x: None,
                y: Some(self.grid_scroll_y.max(0.0)),
            },
        )
    }

    fn reset_grid_scroll(&mut self) -> Task<Message> {
        self.grid_scroll_y = 0.0;
        operation::scroll_to(
            self.grid_scroll_id.clone(),
            scrollable::AbsoluteOffset {
                x: Some(0.0),
                y: Some(0.0),
            },
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let was_grid_visible = self.is_grid_visible();
        let was_sidebar = self.app_settings.show_sidebar;
        let task = self.update_inner(message);
        let is_grid_visible_now = self.is_grid_visible();

        let grid_remounted = (!was_grid_visible && is_grid_visible_now)
            || (was_grid_visible
                && is_grid_visible_now
                && was_sidebar != self.app_settings.show_sidebar);

        if grid_remounted && self.grid_scroll_y > 0.0 {
            Task::batch([task, self.restore_grid_scroll_task()])
        } else {
            task
        }
    }

    fn update_inner(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::OpenFolderDialog => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Open Photo Folder")
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::FolderSelected,
                );
            }
            Message::FolderSelected(Some(dir)) | Message::NavigateFolder(dir) => {
                if dir.is_dir() {
                    let fs_task = self.set_fullscreen(false);
                    self.view_mode = ViewMode::Grid;
                    self.show_settings = false;
                    self.import.open = false;
                    self.immersion_mode = false;
                    self.grid_context_menu = None;
                    let files = scan_folder_with_options(&dir, self.app_settings.include_subfolders);
                    return Task::batch([fs_task, self.open_folder_with_index(dir, files, 0, true)]);
                }
            }
            Message::FolderSelected(None) => {}
            Message::SelectTreeFolder(dir) => {
                if dir.is_dir() {
                    let fs_task = self.set_fullscreen(false);
                    self.view_mode = ViewMode::Grid;
                    self.show_settings = false;
                    self.import.open = false;
                    self.immersion_mode = false;
                    let files = scan_folder_with_options(&dir, self.app_settings.include_subfolders);
                    return Task::batch([fs_task, self.open_folder_with_index(dir, files, 0, false)]);
                }
            }
            Message::ToggleTreeExpand(dir) => {
                if self.expanded_dirs.contains(&dir) {
                    self.expanded_dirs.remove(&dir);
                } else {
                    self.ensure_dir_children(&dir);
                    self.expanded_dirs.insert(dir);
                }
            }
            Message::NavigateUp => {
                if let Some(parent) = self.tree_root.parent().map(|p| p.to_path_buf()) {
                    let prev_root = self.tree_root.clone();
                    self.view_mode = ViewMode::Grid;
                    let files =
                        scan_folder_with_options(&parent, self.app_settings.include_subfolders);
                    let task = self.open_folder_with_index(parent, files, 0, true);
                    self.ensure_dir_children(&prev_root);
                    self.expanded_dirs.insert(prev_root);
                    return task;
                }
            }
            Message::ToggleFavoriteCurrent => {
                let target = self
                    .folder
                    .clone()
                    .unwrap_or_else(|| self.tree_root.clone());
                self.app_settings.toggle_favorite(target);
            }
            Message::RemoveFavorite(dir) => {
                self.app_settings.remove_favorite(&dir);
            }
            Message::RefreshDrives => {
                self.external_drives = list_external_drives();
                self.dir_children_cache.clear();
                let root = self.tree_root.clone();
                self.ensure_dir_children(&root);
                let expanded: Vec<PathBuf> = self.expanded_dirs.iter().cloned().collect();
                for d in expanded {
                    self.ensure_dir_children(&d);
                }
            }
            Message::ToggleIncludeSubfolders => {
                self.app_settings.include_subfolders = !self.app_settings.include_subfolders;
                self.app_settings.save();
                if let Some(dir) = self.folder.clone() {
                    let files =
                        scan_folder_with_options(&dir, self.app_settings.include_subfolders);
                    return self.open_folder_with_index(dir, files, 0, false);
                }
            }
            Message::ToggleSidebar => {
                self.app_settings.show_sidebar = !self.app_settings.show_sidebar;
                self.app_settings.save();
                self.immersion_mode = false;
                return self.set_fullscreen(false);
            }
            Message::ToggleSettings => {
                self.grid_context_menu = None;
                self.show_settings = !self.show_settings;
                self.settings_status = None;
                if self.show_settings {
                    self.immersion_mode = false;
                    self.import.open = false;
                    return self.set_fullscreen(false);
                }
            }
            Message::ToggleImport => {
                self.grid_context_menu = None;
                self.import.open = !self.import.open;
                if self.import.open {
                    self.show_settings = false;
                    self.immersion_mode = false;
                    self.editing_tags = false;
                    self.external_drives = list_external_drives();
                    if let Some(cur) = &self.folder {
                        // Keep default destination sensible (Pictures if current folder is on an external drive)
                        let on_external = self
                            .external_drives
                            .iter()
                            .any(|d| cur.starts_with(&d.path));
                        if !on_external {
                            self.import.dest_base = cur.clone();
                        }
                    }
                    return self.set_fullscreen(false);
                }
            }
            Message::ImportPickSourceDialog => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Select Camera / SD Card / Source Folder")
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::ImportSourceChosen,
                );
            }
            Message::ImportSourceChosen(Some(dir)) | Message::ImportSelectSource(dir) => {
                if dir.is_dir() {
                    self.import.open = true;
                    self.import.source_dir = Some(dir.clone());
                    self.import.scanning = true;
                    self.import.candidates.clear();
                    self.import.thumbnails.clear();
                    self.import.status = None;
                    self.import.last_imported_dir = None;
                    self.import.last_clicked = None;

                    let scan_dir = dir.clone();
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || scan_import_source(&scan_dir))
                                .await
                                .unwrap_or_default()
                        },
                        move |candidates| Message::ImportScanned {
                            source: dir,
                            candidates,
                        },
                    );
                }
            }
            Message::ImportSourceChosen(None) => {}
            Message::ImportScanned {
                source,
                mut candidates,
            } => {
                if self.import.source_dir.as_ref() != Some(&source) {
                    return Task::none();
                }
                self.import.scanning = false;
                let dest = self.import.effective_dest();
                refresh_duplicate_flags(&mut candidates, &dest, true);

                let thumb_paths: Vec<PathBuf> =
                    candidates.iter().map(|c| c.path.clone()).collect();
                self.import.candidates = candidates;

                let sem = Arc::new(tokio::sync::Semaphore::new(4));
                let mut tasks = Vec::new();
                for p in thumb_paths {
                    let s = Arc::clone(&sem);
                    tasks.push(Task::perform(
                        async move {
                            let _permit = s.acquire_owned().await;
                            tokio::task::spawn_blocking(move || generate_thumbnail(&p, 180))
                                .await
                                .unwrap_or_else(|e| Err(e.to_string()))
                        },
                        Message::ImportThumbDecoded,
                    ));
                }
                return Task::batch(tasks);
            }
            Message::ImportThumbDecoded(Ok(thumb)) => {
                let handle = iced_image::Handle::from_rgba(thumb.width, thumb.height, thumb.rgba);
                self.import.thumbnails.insert(thumb.path, handle);
            }
            Message::ImportThumbDecoded(Err(_)) => {}
            Message::ImportToggleCandidate(idx) => {
                if idx < self.import.candidates.len() {
                    if self.modifiers.shift() {
                        // Shift+Click: select the contiguous range from anchor to clicked photo
                        let anchor = self.import.last_clicked.unwrap_or(idx);
                        let (lo, hi) = if anchor <= idx {
                            (anchor, idx)
                        } else {
                            (idx, anchor)
                        };
                        if !(self.modifiers.control() || self.modifiers.command()) {
                            for c in &mut self.import.candidates {
                                c.selected = false;
                            }
                        }
                        for i in lo..=hi {
                            if let Some(c) = self.import.candidates.get_mut(i) {
                                c.selected = true;
                            }
                        }
                    } else if self.modifiers.control() || self.modifiers.command() {
                        // Ctrl/Cmd+Click: toggle individual photo while preserving other selections
                        if let Some(c) = self.import.candidates.get_mut(idx) {
                            c.selected = !c.selected;
                        }
                        self.import.last_clicked = Some(idx);
                    } else {
                        // Plain click: select only this photo (classic Explorer/Finder/Lightroom behavior)
                        // Clicking the sole selected photo again deselects it.
                        let sole_selected = self.import.candidates[idx].selected
                            && self.import.candidates.iter().filter(|c| c.selected).count() == 1;
                        for (i, c) in self.import.candidates.iter_mut().enumerate() {
                            c.selected = !sole_selected && i == idx;
                        }
                        self.import.last_clicked = Some(idx);
                    }
                }
            }
            Message::ImportSelectAll => {
                for c in &mut self.import.candidates {
                    c.selected = true;
                }
            }
            Message::ImportSelectNewOnly => {
                for c in &mut self.import.candidates {
                    c.selected = !c.already_in_dest;
                }
            }
            Message::ImportSelectNone => {
                for c in &mut self.import.candidates {
                    c.selected = false;
                }
            }
            Message::ImportPickDestDialog => {
                let start_dir = self.import.dest_base.clone();
                return Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new()
                            .set_title("Choose Import Destination Folder");
                        if start_dir.is_dir() {
                            dlg = dlg.set_directory(&start_dir);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Message::ImportDestChosen,
                );
            }
            Message::ImportDestChosen(Some(dir)) => {
                self.import.dest_base = dir;
                let dest = self.import.effective_dest();
                refresh_duplicate_flags(&mut self.import.candidates, &dest, false);
            }
            Message::ImportDestChosen(None) => {}
            Message::ImportSubfolderChanged(val) => {
                self.import.new_subfolder = val;
                let dest = self.import.effective_dest();
                refresh_duplicate_flags(&mut self.import.candidates, &dest, false);
            }
            Message::ImportExecute => {
                if self.import.importing {
                    return Task::none();
                }
                let sources: Vec<PathBuf> = self
                    .import
                    .candidates
                    .iter()
                    .filter(|c| c.selected)
                    .map(|c| c.path.clone())
                    .collect();
                if sources.is_empty() {
                    return Task::none();
                }
                let dest = self.import.effective_dest();
                self.import.importing = true;
                self.import.status = Some(format!(
                    "Importing {} photo(s) to {}…",
                    sources.len(),
                    dest.display()
                ));

                let include_raw = self.app_settings.pair_raw_files;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || execute_import(sources, dest, include_raw))
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::ImportFinished,
                );
            }
            Message::ImportFinished(result) => {
                self.import.importing = false;
                match result {
                    Ok(summary) => {
                        let dest = summary.dest_dir.clone();
                        refresh_duplicate_flags(&mut self.import.candidates, &dest, false);
                        self.import.last_imported_dir = Some(dest.clone());
                        let folder_name = dest
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("destination");
                        self.import.status = Some(if summary.failed == 0 {
                            format!(
                                "Imported {} photo{} to \"{}\"",
                                summary.copied,
                                if summary.copied == 1 { "" } else { "s" },
                                folder_name
                            )
                        } else {
                            format!(
                                "Imported {} photo{} ({} failed) to \"{}\"",
                                summary.copied,
                                if summary.copied == 1 { "" } else { "s" },
                                summary.failed,
                                folder_name
                            )
                        });
                        // Refresh cached folder tree in case a new subfolder was created inside tree_root
                        self.dir_children_cache.clear();
                        let root = self.tree_root.clone();
                        self.ensure_dir_children(&root);
                        let expanded: Vec<PathBuf> = self.expanded_dirs.iter().cloned().collect();
                        for d in expanded {
                            self.ensure_dir_children(&d);
                        }
                    }
                    Err(err) => {
                        self.import.status = Some(format!("Import failed: {}", err));
                    }
                }
            }
            Message::ImportOpenDestination(dir) => {
                self.import.open = false;
                self.view_mode = ViewMode::Grid;
                let files = scan_folder_with_options(&dir, self.app_settings.include_subfolders);
                return self.open_folder_with_index(dir, files, 0, true);
            }
            Message::SetXmpSidecars(enabled) => {
                self.app_settings.xmp_sidecars = enabled;
                self.app_settings.save();
                if enabled {
                    // Immediately read any existing XMP sidecars in the open folder
                    let mut imported = 0usize;
                    for p in &self.files {
                        if let Some(xm) = xmp::read_xmp_sidecar(p) {
                            if let Some(flag) = xm.flag {
                                self.library.set_flag(p, flag);
                            }
                            if let Some(rating) = xm.rating {
                                self.library.set_rating(p, rating);
                            }
                            if !xm.tags.is_empty() {
                                self.library.merge_xmp_tags(p, &xm.tags);
                            }
                            imported += 1;
                        }
                    }
                    self.settings_status = Some(if imported > 0 {
                        format!(
                            "XMP sidecars enabled · imported metadata from {} sidecar(s).",
                            imported
                        )
                    } else {
                        "XMP sidecars enabled · Picks & ratings will write standard .xmp files."
                            .to_string()
                    });
                } else {
                    self.settings_status = Some(
                        "XMP sidecars disabled · Picks & ratings stay in Omaphotos index only."
                            .to_string(),
                    );
                }
            }
            Message::SyncFolderXmpNow => {
                let mut written = 0usize;
                let mut failed = 0usize;
                for p in &self.files {
                    let meta = self.library.get(p);
                    if meta.flag != CullFlag::Unflagged || meta.rating > 0 || !meta.tags.is_empty() {
                        match xmp::write_xmp_sidecar(p, meta.flag, meta.rating, &meta.tags) {
                            Ok(()) => written += 1,
                            Err(_) => failed += 1,
                        }
                    }
                }
                self.settings_status = Some(if failed == 0 {
                    format!("Synced {} rated/flagged photo(s) to .xmp sidecars.", written)
                } else {
                    format!(
                        "Synced {} sidecar(s), {} failed (check folder permissions).",
                        written, failed
                    )
                });
            }
            Message::SaveRenderDefaults => {
                self.app_settings.default_filter = self.settings.filter_mode;
                self.app_settings.default_linear_light = self.settings.linear_light;
                self.app_settings.default_icc = self.settings.apply_icc;
                self.app_settings.default_sharpen = self.settings.sharpen;
                self.app_settings.save();
                self.settings_status = Some(format!(
                    "Saved defaults: {} · Linear {} · ICC {} · CAS {}%",
                    self.settings.filter_mode.label(),
                    if self.settings.linear_light { "ON" } else { "OFF" },
                    if self.settings.apply_icc { "ON" } else { "OFF" },
                    (self.settings.sharpen * 100.0).round() as i32
                ));
            }
            Message::SetViewMode(mode) => {
                self.view_mode = mode;
                self.show_settings = false;
                self.import.open = false;
                self.grid_context_menu = None;
                if mode == ViewMode::Grid {
                    self.immersion_mode = false;
                    self.fullscreen_prev_view = None;
                    return self.set_fullscreen(false);
                } else {
                    return self.load_current_and_neighbors();
                }
            }
            Message::OpenPhotoAt(idx) => {
                if idx < self.files.len() {
                    self.current_index = idx;
                    self.view_mode = ViewMode::Photo;
                    self.show_settings = false;
                    self.editing_batch_tags = false;
                    self.grid_context_menu = None;
                    self.transform = ViewTransform::default();
                    return self.load_current_and_neighbors();
                }
            }
            Message::GridTileClicked(idx) => {
                if idx >= self.files.len() {
                    return Task::none();
                }
                self.batch_tag_status = None;
                let visible = self.filtered_indices();

                if self.modifiers.shift() {
                    // Shift+Click: select contiguous range in visible grid order
                    let anchor_idx = self.grid_anchor.unwrap_or(self.current_index);
                    let pos_a = visible.iter().position(|&i| i == anchor_idx).unwrap_or(0);
                    let pos_b = visible.iter().position(|&i| i == idx).unwrap_or(pos_a);
                    let (lo, hi) = if pos_a <= pos_b {
                        (pos_a, pos_b)
                    } else {
                        (pos_b, pos_a)
                    };
                    if !(self.modifiers.control() || self.modifiers.command()) {
                        self.grid_selected.clear();
                    }
                    for &file_idx in &visible[lo..=hi] {
                        self.grid_selected.insert(file_idx);
                    }
                    self.current_index = idx;
                } else if self.modifiers.control() || self.modifiers.command() {
                    // Ctrl/Cmd+Click: toggle photo in multi-selection
                    if !self.grid_selected.remove(&idx) {
                        self.grid_selected.insert(idx);
                    }
                    self.grid_anchor = Some(idx);
                    self.current_index = idx;
                } else {
                    // Plain click: clear multi-selection and open photo in Photo View
                    self.grid_selected.clear();
                    self.grid_anchor = Some(idx);
                    self.editing_batch_tags = false;
                    return self.update(Message::OpenPhotoAt(idx));
                }
            }
            Message::GridSelectAllVisible => {
                let visible = self.filtered_indices();
                self.grid_selected = visible.into_iter().collect();
                self.batch_tag_status = None;
            }
            Message::GridClearSelection => {
                self.grid_selected.clear();
                self.editing_batch_tags = false;
                self.batch_tag_input.clear();
                self.batch_tag_status = None;
            }
            Message::StartBatchTagging => {
                if !self.grid_selected.is_empty() {
                    self.editing_batch_tags = true;
                    self.batch_tag_status = None;
                    return operation::focus(self.batch_tag_input_id.clone());
                }
            }
            Message::StopBatchTagging => {
                self.editing_batch_tags = false;
                self.batch_tag_input.clear();
            }
            Message::BatchTagInputChanged(val) => {
                self.batch_tag_input = val;
            }
            Message::ApplyBatchTags => {
                let parts: Vec<String> = self
                    .batch_tag_input
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !parts.is_empty() && !self.grid_selected.is_empty() {
                    let indices: Vec<usize> = self.grid_selected.iter().copied().collect();
                    let mut tagged_count = 0usize;
                    for idx in indices {
                        if let Some(path) = self.files.get(idx).cloned() {
                            if self.library.add_tags(&path, &parts) {
                                self.maybe_write_xmp(&path);
                                tagged_count += 1;
                            }
                        }
                    }
                    self.batch_tag_status = Some(format!(
                        "Applied {} tag{} to {} photo{}",
                        parts.len(),
                        if parts.len() == 1 { "" } else { "s" },
                        tagged_count,
                        if tagged_count == 1 { "" } else { "s" }
                    ));
                }
                self.batch_tag_input.clear();
            }
            Message::ApplyBatchTagSuggestion(suggested) => {
                let mut parts: Vec<String> = self
                    .batch_tag_input
                    .rsplit_once(',')
                    .map(|(prefix, _)| {
                        prefix
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                parts.push(suggested);

                if !self.grid_selected.is_empty() {
                    let indices: Vec<usize> = self.grid_selected.iter().copied().collect();
                    let mut tagged_count = 0usize;
                    for idx in indices {
                        if let Some(path) = self.files.get(idx).cloned() {
                            if self.library.add_tags(&path, &parts) {
                                self.maybe_write_xmp(&path);
                                tagged_count += 1;
                            }
                        }
                    }
                    self.batch_tag_status = Some(format!(
                        "Applied {} tag{} to {} photo{}",
                        parts.len(),
                        if parts.len() == 1 { "" } else { "s" },
                        tagged_count,
                        if tagged_count == 1 { "" } else { "s" }
                    ));
                }
                self.batch_tag_input.clear();
                return operation::focus(self.batch_tag_input_id.clone());
            }
            Message::BatchSetCullFlag(flag) => {
                let indices: Vec<usize> = self.grid_selected.iter().copied().collect();
                for idx in indices {
                    if let Some(path) = self.files.get(idx).cloned() {
                        self.library.set_flag(&path, flag);
                        self.maybe_write_xmp(&path);
                    }
                }
            }
            Message::SelectIndex(idx) => {
                if idx < self.files.len() && idx != self.current_index {
                    self.current_index = idx;
                    self.transform = ViewTransform::default();
                    return self.load_current_and_neighbors();
                }
            }
            Message::NextPhoto => return self.step_filtered(1),
            Message::PrevPhoto => return self.step_filtered(-1),
            Message::PhotoDecoded {
                path,
                icc_enabled,
                result,
            } => {
                self.in_flight_decodes.remove(&(path.clone(), icc_enabled));
                let is_still_current = self
                    .files
                    .get(self.current_index)
                    .is_some_and(|p| p == &path)
                    && self.settings.apply_icc == icc_enabled;

                match result {
                    Ok(photo) => {
                        self.library.update_photo_info(
                            &path,
                            photo.width,
                            photo.height,
                            photo.exif.camera.clone(),
                            photo.exif.date_taken.clone(),
                        );

                        if self.photo_cache.len() >= 6 {
                            let active_key = self
                                .files
                                .get(self.current_index)
                                .map(|p| (p.clone(), self.settings.apply_icc));
                            if let Some(evict) = self
                                .photo_cache
                                .keys()
                                .find(|k| Some(*k) != active_key.as_ref())
                                .cloned()
                            {
                                self.photo_cache.remove(&evict);
                            }
                        }
                        let is_compare_right = self
                            .files
                            .get(self.compare_right_index)
                            .is_some_and(|p| p == &path)
                            && self.settings.apply_icc == icc_enabled;

                        self.photo_cache
                            .insert((path, icc_enabled), Arc::clone(&photo));

                        if is_still_current {
                            self.active_photo = Some(Arc::clone(&photo));
                            self.loading_active = false;
                            self.error_message = None;
                        }
                        if is_compare_right {
                            self.compare_right_photo = Some(photo);
                        }
                    }
                    Err(err) => {
                        if is_still_current {
                            self.loading_active = false;
                            self.error_message = Some(err);
                        }
                    }
                }
            }
            Message::ThumbnailDecoded(generation, result) => {
                if generation != self.thumb_generation.load(Ordering::Relaxed) {
                    return Task::none();
                }
                if let Ok(thumb) = result {
                    if thumb.orig_width > 0 && thumb.orig_height > 0 {
                        self.library.update_photo_info(
                            &thumb.path,
                            thumb.orig_width,
                            thumb.orig_height,
                            thumb.camera,
                            thumb.date_taken,
                        );
                    } else {
                        let existing = self.library.get(&thumb.path);
                        if existing.width == 0 || existing.height == 0 {
                            self.library.update_photo_info(
                                &thumb.path,
                                thumb.width,
                                thumb.height,
                                None,
                                None,
                            );
                        }
                    }
                    let handle =
                        iced_image::Handle::from_rgba(thumb.width, thumb.height, thumb.rgba);
                    self.thumbnails.insert(thumb.path, handle);
                }
                if let Some(next_task) = self.spawn_next_thumbnail(generation) {
                    return next_task;
                }
            }
            Message::Canvas(ev) => match ev {
                CanvasEvent::ViewportMeasured { logical_size } => {
                    self.viewport_logical = logical_size;
                }
                CanvasEvent::SetSplitX(x) => {
                    self.settings.split_x = x.clamp(0.02, 0.98);
                }
                CanvasEvent::ZoomAt {
                    factor,
                    cursor_from_center,
                    bounds_size,
                } => {
                    self.viewport_logical = bounds_size;
                    let old_zoom = if self.transform.fit_mode {
                        self.current_fit_zoom()
                    } else {
                        self.transform.zoom
                    };
                    let new_zoom = (old_zoom * factor).clamp(0.05, 16.0);
                    let ratio = new_zoom / old_zoom;

                    let old_pan = if self.transform.fit_mode {
                        [0.0, 0.0]
                    } else {
                        self.transform.pan
                    };

                    let new_pan_x =
                        cursor_from_center[0] - (cursor_from_center[0] - old_pan[0]) * ratio;
                    let new_pan_y =
                        cursor_from_center[1] - (cursor_from_center[1] - old_pan[1]) * ratio;

                    self.transform.fit_mode = false;
                    self.transform.zoom = new_zoom;
                    self.transform.pan = [new_pan_x, new_pan_y];
                }
                CanvasEvent::PanBy { delta_logical } => {
                    if self.transform.fit_mode {
                        self.transform.zoom = self.current_fit_zoom();
                        self.transform.fit_mode = false;
                    }
                    self.transform.pan[0] += delta_logical[0];
                    self.transform.pan[1] += delta_logical[1];
                }
                CanvasEvent::ToggleFitOrActual => {
                    if self.transform.fit_mode {
                        self.transform.fit_mode = false;
                        self.transform.zoom = 1.0;
                        self.transform.pan = [0.0, 0.0];
                    } else {
                        self.transform = ViewTransform::default();
                    }
                }
            },
            Message::SetFilter(mode) => {
                self.settings.filter_mode = mode;
                self.settings.compare_baseline = false;
            }
            Message::ToggleLinearLight(v) => {
                self.settings.linear_light = v;
                self.settings.compare_baseline = false;
            }
            Message::SetSharpen(v) => {
                self.settings.sharpen = v.clamp(0.0, 1.0);
                self.settings.compare_baseline = false;
            }
            Message::ToggleIcc(v) => {
                self.settings.apply_icc = v;
                if self.view_mode == ViewMode::Compare {
                    return Task::batch([
                        self.load_current_and_neighbors(),
                        self.load_compare_right(),
                    ]);
                }
                return self.load_current_and_neighbors();
            }
            Message::ToggleCompare => {
                self.settings.compare_baseline = !self.settings.compare_baseline;
                if self.settings.compare_baseline {
                    self.settings.split_wipe = false;
                }
            }
            Message::ToggleSplitWipe => {
                self.settings.split_wipe = !self.settings.split_wipe;
                if self.settings.split_wipe {
                    self.settings.compare_baseline = false;
                }
            }
            Message::ToggleLoupe => {
                self.settings.loupe_enabled = !self.settings.loupe_enabled;
            }
            Message::ToggleFocusPeaking => {
                self.settings.focus_peaking = !self.settings.focus_peaking;
            }
            Message::ToggleClippingOverlay => {
                self.settings.clipping_overlay = !self.settings.clipping_overlay;
            }
            Message::SetPairRawFiles(enabled) => {
                self.app_settings.pair_raw_files = enabled;
                self.app_settings.save();
                self.settings_status = Some(if enabled {
                    "RAW+JPEG sidecar pairing enabled for Import, Export & Trash.".to_string()
                } else {
                    "RAW+JPEG sidecar pairing disabled.".to_string()
                });
            }
            Message::ToggleImmersion => {
                if !self.fullscreen_mode && self.view_mode == ViewMode::Photo {
                    self.immersion_mode = !self.immersion_mode;
                }
            }
            Message::ToggleFullscreen => {
                return self.set_fullscreen(!self.fullscreen_mode);
            }
            Message::ExitFullscreen => {
                return self.set_fullscreen(false);
            }
            Message::FullscreenMouseMoved => {
                if self.fullscreen_mode {
                    let now = Instant::now();
                    let next_until = now + Duration::from_millis(2500);
                    // Avoid churning state on every pixel of motion if deadline is already fresh
                    let should_refresh = self
                        .fullscreen_hud_until
                        .map(|u| u.saturating_duration_since(now) < Duration::from_millis(2000))
                        .unwrap_or(true);
                    if should_refresh {
                        self.fullscreen_hud_until = Some(next_until);
                    }
                }
            }
            Message::FullscreenHudTick => {
                if let Some(until) = self.fullscreen_hud_until {
                    if Instant::now() >= until {
                        self.fullscreen_hud_until = None;
                    }
                }
            }
            Message::ToggleRenderLab => {
                self.show_render_lab = !self.show_render_lab;
                self.immersion_mode = false;
                return self.set_fullscreen(false);
            }
            Message::SetInspectorTab(tab) => {
                self.inspector_tab = tab;
            }
            Message::SetSettingsTab(tab) => {
                self.settings_tab = tab;
            }
            Message::ToggleFilmstrip => {
                self.show_filmstrip = !self.show_filmstrip;
                self.immersion_mode = false;
                if !self.show_filmstrip {
                    self.filmstrip_hovered = false;
                }
                return self.set_fullscreen(false);
            }
            Message::FilmstripHover(hovered) => {
                self.filmstrip_hovered = hovered;
            }
            Message::FilmstripWheel(dy) => {
                return operation::scroll_by(
                    self.filmstrip_id.clone(),
                    scrollable::AbsoluteOffset { x: -dy, y: 0.0 },
                );
            }
            Message::ZoomFit => {
                self.transform = ViewTransform::default();
            }
            Message::ZoomActual => {
                self.transform.fit_mode = false;
                self.transform.zoom = 1.0;
                self.transform.pan = [0.0, 0.0];
            }
            Message::ZoomStep(factor) => {
                let base = if self.transform.fit_mode {
                    self.current_fit_zoom()
                } else {
                    self.transform.zoom
                };
                self.transform.fit_mode = false;
                self.transform.zoom = (base * factor).clamp(0.05, 16.0);
            }
            Message::SetCullFlag(flag) => {
                if let Some(path) = self.files.get(self.current_index).cloned() {
                    self.library.set_flag(&path, flag);
                    self.maybe_write_xmp(&path);
                    if self.fullscreen_mode {
                        self.fullscreen_hud_until =
                            Some(Instant::now() + Duration::from_millis(1800));
                    }
                }
            }
            Message::SetCullFlagAt(idx, flag) => {
                if let Some(path) = self.files.get(idx).cloned() {
                    self.library.set_flag(&path, flag);
                    self.maybe_write_xmp(&path);
                }
            }
            Message::ToggleTwoUpCompare => {
                if self.files.len() < 2 {
                    return Task::none();
                }
                if self.view_mode == ViewMode::Compare {
                    self.view_mode = ViewMode::Photo;
                } else {
                    // If exactly 2 photos are selected in Grid View, compare those exact 2!
                    let mut sel: Vec<usize> = self.grid_selected.iter().copied().collect();
                    sel.sort_unstable();
                    if sel.len() >= 2 {
                        self.current_index = sel[0];
                        self.compare_right_index = sel[1];
                    } else {
                        let visible = self.filtered_indices();
                        let pos = visible
                            .iter()
                            .position(|&i| i == self.current_index)
                            .unwrap_or(0);
                        let next_pos = (pos + 1) % visible.len().max(1);
                        self.compare_right_index = visible
                            .get(next_pos)
                            .copied()
                            .unwrap_or((self.current_index + 1) % self.files.len());
                    }
                    self.view_mode = ViewMode::Compare;
                    self.show_settings = false;
                    self.import.open = false;
                    self.immersion_mode = false;
                    self.transform = ViewTransform::default();
                    let t1 = self.load_current_and_neighbors();
                    let t2 = self.load_compare_right();
                    return Task::batch([t1, t2]);
                }
            }
            Message::CompareStepRight(delta) => {
                let visible = self.filtered_indices();
                if visible.len() > 1 {
                    let pos = visible
                        .iter()
                        .position(|&i| i == self.compare_right_index)
                        .unwrap_or(0);
                    let next_pos =
                        (pos as isize + delta).rem_euclid(visible.len() as isize) as usize;
                    self.compare_right_index = visible[next_pos];
                    return self.load_compare_right();
                }
            }
            Message::SetRating(stars) => {
                if let Some(path) = self.files.get(self.current_index).cloned() {
                    let cur = self.library.get(&path).rating;
                    let next = if cur == stars { 0 } else { stars };
                    self.library.set_rating(&path, next);
                    self.maybe_write_xmp(&path);
                    if self.fullscreen_mode {
                        self.fullscreen_hud_until =
                            Some(Instant::now() + Duration::from_millis(1800));
                    }
                }
            }
            Message::StartTagEditing => {
                self.editing_tags = true;
                self.show_render_lab = true;
                self.inspector_tab = InspectorTab::Info;
                self.immersion_mode = false;
                let fs_task = self.set_fullscreen(false);
                return Task::batch([fs_task, operation::focus(self.tag_input_id.clone())]);
            }
            Message::StopTagEditing => {
                self.editing_tags = false;
                self.tag_input.clear();
            }
            Message::TagInputChanged(val) => {
                self.tag_input = val;
            }
            Message::CommitTagInput => {
                if let Some(path) = self.files.get(self.current_index).cloned() {
                    let parts: Vec<String> = self
                        .tag_input
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if self.library.add_tags(&path, &parts) {
                        self.maybe_write_xmp(&path);
                    }
                }
                self.tag_input.clear();
            }
            Message::ApplyTagSuggestion(suggested) => {
                if let Some(path) = self.files.get(self.current_index).cloned() {
                    // Commit any earlier comma-separated tokens + the clicked suggestion
                    let mut parts: Vec<String> = self
                        .tag_input
                        .rsplit_once(',')
                        .map(|(prefix, _)| {
                            prefix
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect()
                        })
                        .unwrap_or_default();
                    parts.push(suggested);
                    if self.library.add_tags(&path, &parts) {
                        self.maybe_write_xmp(&path);
                    }
                }
                self.tag_input.clear();
                return operation::focus(self.tag_input_id.clone());
            }
            Message::RemoveTag(tag) => {
                if let Some(path) = self.files.get(self.current_index).cloned() {
                    if self.library.remove_tag(&path, &tag) {
                        self.maybe_write_xmp(&path);
                    }
                }
            }
            Message::SetGridFilter(f) => {
                self.grid_filter = f;
                return self.reset_grid_scroll();
            }
            Message::SetGridSort(s) => {
                self.grid_sort = s;
                return self.reset_grid_scroll();
            }
            Message::OpenLibraryScope(scope) => {
                self.grid_context_menu = None;
                return self.open_library_scope(scope);
            }
            Message::ToggleLibraryTags => {
                self.library_tags_expanded = !self.library_tags_expanded;
            }
            Message::ToggleLibraryTimeline => {
                self.library_timeline_expanded = !self.library_timeline_expanded;
            }
            Message::SetCameraFilter(cam) => {
                self.camera_filter = cam;
                return self.reset_grid_scroll();
            }
            Message::SetTagFilter(tag) => {
                self.tag_filter = tag;
                return self.reset_grid_scroll();
            }
            Message::StartSearch => {
                self.editing_search = true;
                self.view_mode = ViewMode::Grid;
                return operation::focus(self.search_input_id.clone());
            }
            Message::StopSearch => {
                self.editing_search = false;
            }
            Message::SearchQueryChanged(q) => {
                self.search_query = q;
                return self.reset_grid_scroll();
            }
            Message::ResetGridFilters => {
                self.grid_filter = GridFilter::All;
                self.camera_filter = None;
                self.tag_filter = None;
                self.search_query.clear();
                self.editing_search = false;
                return self.reset_grid_scroll();
            }
            Message::ExportPicksDialog => {
                return self.update(Message::OpenExportModal(true));
            }
            Message::OpenExportModal(picks_mode) => {
                self.grid_context_menu = None;
                self.export_picks_mode = picks_mode;
                self.export_modal_open = true;
                self.show_settings = false;
                self.import.open = false;
                if let Some(folder) = &self.folder {
                    if self.export_dest == PathBuf::from(".") {
                        self.export_dest = folder.join("Export");
                    }
                }
            }
            Message::CloseExportModal => {
                if !self.exporting_now {
                    self.export_modal_open = false;
                }
            }
            Message::SetExportPreset(preset) => {
                self.export_preset = preset;
            }
            Message::ExportChooseDest => {
                let start_dir = if self.export_dest.is_dir() {
                    self.export_dest.clone()
                } else {
                    self.folder
                        .clone()
                        .or_else(default_pictures_dir)
                        .unwrap_or_else(|| self.tree_root.clone())
                };
                return Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new()
                            .set_title("Choose Export Destination Folder");
                        if start_dir.is_dir() {
                            dlg = dlg.set_directory(&start_dir);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Message::ExportPicksDestChosen,
                );
            }
            Message::ExportPicksDestChosen(Some(dest)) => {
                self.export_dest = dest;
            }
            Message::ExportPicksDestChosen(None) => {}
            Message::RunSmartExport => {
                if self.exporting_now {
                    return Task::none();
                }
                let sources: Vec<(PathBuf, PhotoEdits)> = if self.export_picks_mode {
                    self.files
                        .iter()
                        .filter_map(|p| {
                            let m = self.library.get(p);
                            if m.flag == CullFlag::Pick {
                                Some((p.clone(), m.edits))
                            } else {
                                None
                            }
                        })
                        .collect()
                } else if let Some(p) = self.files.get(self.current_index) {
                    let m = self.library.get(p);
                    vec![(p.clone(), m.edits)]
                } else {
                    Vec::new()
                };
                if sources.is_empty() {
                    return Task::none();
                }
                self.exporting_now = true;
                let count = sources.len();
                self.action_notice = Some(format!(
                    "Exporting {} photo{} ({})…",
                    count,
                    if count == 1 { "" } else { "s" },
                    self.export_preset.label()
                ));
                let dest = self.export_dest.clone();
                let preset = self.export_preset;
                let include_raw = self.app_settings.pair_raw_files;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            export_photos(sources, dest, preset, include_raw)
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::ExportFinished,
                );
            }
            Message::ExportFinished(res) => {
                self.exporting_now = false;
                self.export_modal_open = false;
                match res {
                    Ok(summary) => {
                        let folder_name = summary
                            .dest_dir
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("destination");
                        self.action_notice = Some(if summary.failed == 0 {
                            format!(
                                "Exported {} photo{} to \"{}\"",
                                summary.exported,
                                if summary.exported == 1 { "" } else { "s" },
                                folder_name
                            )
                        } else {
                            format!(
                                "Exported {} photo{} ({} failed) to \"{}\"",
                                summary.exported,
                                if summary.exported == 1 { "" } else { "s" },
                                summary.failed,
                                folder_name
                            )
                        });
                    }
                    Err(e) => {
                        self.action_notice = Some(format!("Export failed: {}", e));
                    }
                }
            }
            Message::RotateActive(delta) => {
                self.apply_active_edit("rotate", |e| {
                    e.rotate_steps = ((e.rotate_steps as i8 + delta).rem_euclid(4)) as u8;
                });
            }
            Message::SetStraighten(v) => {
                self.apply_active_edit("straighten", |e| e.straighten_deg = v.clamp(-15.0, 15.0));
            }
            Message::SetCropAspect(asp) => {
                self.apply_active_edit("crop_aspect", |e| e.crop_aspect = asp);
            }
            Message::SetCropScale(v) => {
                self.apply_active_edit("crop_scale", |e| e.crop_scale = v.clamp(0.35, 1.0));
            }
            Message::SetCropOffsetX(v) => {
                self.apply_active_edit("crop_x", |e| e.crop_offset_x = v.clamp(-0.5, 0.5));
            }
            Message::SetCropOffsetY(v) => {
                self.apply_active_edit("crop_y", |e| e.crop_offset_y = v.clamp(-0.5, 0.5));
            }
            Message::SetExposure(v) => {
                self.apply_active_edit("exposure", |e| e.exposure = v.clamp(-2.0, 2.0));
            }
            Message::SetContrast(v) => {
                self.apply_active_edit("contrast", |e| e.contrast = v.clamp(-1.0, 1.0));
            }
            Message::SetHighlights(v) => {
                self.apply_active_edit("highlights", |e| e.highlights = v.clamp(-1.0, 1.0));
            }
            Message::SetShadows(v) => {
                self.apply_active_edit("shadows", |e| e.shadows = v.clamp(-1.0, 1.0));
            }
            Message::SetTemperature(v) => {
                self.apply_active_edit("temp", |e| e.temperature = v.clamp(-1.0, 1.0));
            }
            Message::SetTint(v) => {
                self.apply_active_edit("tint", |e| e.tint = v.clamp(-1.0, 1.0));
            }
            Message::SetSaturation(v) => {
                self.apply_active_edit("sat", |e| e.saturation = v.clamp(-1.0, 1.0));
            }
            Message::SetCurveShadows(v) => {
                self.apply_active_edit("curve_s", |e| e.curve_shadows = v.clamp(-0.5, 0.5));
            }
            Message::SetCurveMidtones(v) => {
                self.apply_active_edit("curve_m", |e| e.curve_midtones = v.clamp(-0.5, 0.5));
            }
            Message::SetCurveHighlights(v) => {
                self.apply_active_edit("curve_h", |e| e.curve_highlights = v.clamp(-0.5, 0.5));
            }
            Message::ToneCurve(ev) => {
                let op = match ev {
                    ToneCurveEvent::SetPoint(0, _) => "curve_s",
                    ToneCurveEvent::SetPoint(1, _) => "curve_m",
                    ToneCurveEvent::SetPoint(2, _) => "curve_h",
                    _ => "curve_reset",
                };
                self.apply_active_edit(op, |edits| match ev {
                    ToneCurveEvent::SetPoint(0, v) => {
                        edits.curve_shadows = v.clamp(-0.5, 0.5);
                    }
                    ToneCurveEvent::SetPoint(1, v) => {
                        edits.curve_midtones = v.clamp(-0.5, 0.5);
                    }
                    ToneCurveEvent::SetPoint(2, v) => {
                        edits.curve_highlights = v.clamp(-0.5, 0.5);
                    }
                    ToneCurveEvent::SetPoint(_, _) => {}
                    ToneCurveEvent::Reset => {
                        edits.curve_shadows = 0.0;
                        edits.curve_midtones = 0.0;
                        edits.curve_highlights = 0.0;
                    }
                });
            }
            Message::SetVignette(v) => {
                self.apply_active_edit("vignette", |e| e.vignette = v.clamp(-1.0, 1.0));
            }
            Message::ResetPhotoEdits => {
                self.apply_active_edit("reset_all", |e| *e = PhotoEdits::default());
            }
            Message::CopyPhotoEdits => {
                if let Some(path) = self.files.get(self.current_index) {
                    let edits = self.library.get(path).edits;
                    self.copied_edits = Some(edits);
                    self.action_notice = Some("Copied tone, color, curve & vignette edits".to_string());
                }
            }
            Message::PastePhotoEdits => {
                let Some(src) = self.copied_edits else {
                    return Task::none();
                };
                let paste_look = |dst: &mut PhotoEdits| {
                    dst.exposure = src.exposure;
                    dst.contrast = src.contrast;
                    dst.highlights = src.highlights;
                    dst.shadows = src.shadows;
                    dst.temperature = src.temperature;
                    dst.tint = src.tint;
                    dst.saturation = src.saturation;
                    dst.curve_shadows = src.curve_shadows;
                    dst.curve_midtones = src.curve_midtones;
                    dst.curve_highlights = src.curve_highlights;
                    dst.vignette = src.vignette;
                };

                if self.view_mode == ViewMode::Grid && !self.grid_selected.is_empty() {
                    let targets: Vec<PathBuf> = self
                        .grid_selected
                        .iter()
                        .filter_map(|&i| self.files.get(i).cloned())
                        .collect();
                    let n = targets.len();
                    for p in targets {
                        let old = self.library.get(&p).edits;
                        let mut next = old;
                        paste_look(&mut next);
                        if next != old {
                            self.edit_undo.entry(p.clone()).or_default().push(old);
                            self.edit_redo.remove(&p);
                            self.library.set_edits(&p, next);
                        }
                    }
                    self.batch_tag_status = Some(format!(
                        "Pasted edits to {} photo{}",
                        n,
                        if n == 1 { "" } else { "s" }
                    ));
                } else {
                    self.apply_active_edit("paste_edits", paste_look);
                }
            }
            Message::UndoEdit => {
                if let Some(path) = self.files.get(self.current_index).cloned() {
                    if let Some(prev) = self.edit_undo.get_mut(&path).and_then(|s| s.pop()) {
                        let cur = self.library.get(&path).edits;
                        self.edit_redo.entry(path.clone()).or_default().push(cur);
                        self.last_edit_op = None;
                        self.library.set_edits(&path, prev);
                    }
                }
            }
            Message::RedoEdit => {
                if let Some(path) = self.files.get(self.current_index).cloned() {
                    if let Some(next) = self.edit_redo.get_mut(&path).and_then(|s| s.pop()) {
                        let cur = self.library.get(&path).edits;
                        self.edit_undo.entry(path.clone()).or_default().push(cur);
                        self.last_edit_op = None;
                        self.library.set_edits(&path, next);
                    }
                }
            }
            Message::RequestTrashRejects => {
                self.confirm_trash_rejects = true;
            }
            Message::CancelTrashRejects => {
                self.confirm_trash_rejects = false;
            }
            Message::ConfirmTrashRejects => {
                self.confirm_trash_rejects = false;
                let rejects: Vec<PathBuf> = self
                    .files
                    .iter()
                    .filter(|p| self.library.get(p).flag == CullFlag::Reject)
                    .cloned()
                    .collect();
                if rejects.is_empty() {
                    return Task::none();
                }
                self.action_notice = Some(format!("Moving {} rejected photo(s) to Trash…", rejects.len()));
                let include_raw = self.app_settings.pair_raw_files;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || move_to_trash(rejects, include_raw))
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::TrashFinished,
                );
            }
            Message::TrashFinished(res) => match res {
                Ok(summary) => {
                    for p in &summary.trashed_paths {
                        self.library.remove_entry(p);
                        self.thumbnails.remove(p);
                        self.photo_cache.retain(|(cp, _), _| cp != p);
                    }
                    let trashed_set: HashSet<PathBuf> =
                        summary.trashed_paths.into_iter().collect();
                    self.files.retain(|p| !trashed_set.contains(p));
                    self.grid_selected.clear();
                    if self.current_index >= self.files.len() {
                        self.current_index = self.files.len().saturating_sub(1);
                    }
                    self.action_notice = Some(if summary.failed == 0 {
                        format!(
                            "Moved {} rejected photo{} to OS Trash",
                            summary.trashed,
                            if summary.trashed == 1 { "" } else { "s" }
                        )
                    } else {
                        format!(
                            "Moved {} photo{} to Trash ({} failed)",
                            summary.trashed,
                            if summary.trashed == 1 { "" } else { "s" },
                            summary.failed
                        )
                    });
                    return self.load_current_and_neighbors();
                }
                Err(e) => {
                    self.action_notice = Some(format!("Trash failed: {}", e));
                }
            },
            Message::ClearActionNotice => {
                self.action_notice = None;
            }
            Message::SetGridThumbSize(size) => {
                self.grid_thumb_size = size.clamp(110.0, 360.0);
            }
            Message::GridScrolled(y) => {
                if y.is_finite() {
                    self.grid_scroll_y = y.max(0.0);
                }
            }
            Message::ToggleGridViewOptionsBar => {
                self.show_grid_view_options = !self.show_grid_view_options;
            }
            Message::SetGridShowInfo(enabled) => {
                self.app_settings.grid_view.show_info = enabled;
                if enabled && !self.app_settings.grid_view.any_field_enabled() {
                    self.app_settings.grid_view.show_filename = true;
                }
                self.app_settings.save();
            }
            Message::ToggleGridInfoField(field) => {
                let gv = &mut self.app_settings.grid_view;
                let turned_on = match field {
                    GridInfoField::Filename => {
                        gv.show_filename = !gv.show_filename;
                        gv.show_filename
                    }
                    GridInfoField::Flag => {
                        gv.show_flag = !gv.show_flag;
                        gv.show_flag
                    }
                    GridInfoField::Rating => {
                        gv.show_rating = !gv.show_rating;
                        gv.show_rating
                    }
                    GridInfoField::Dimensions => {
                        gv.show_dimensions = !gv.show_dimensions;
                        gv.show_dimensions
                    }
                    GridInfoField::Camera => {
                        gv.show_camera = !gv.show_camera;
                        gv.show_camera
                    }
                    GridInfoField::Date => {
                        gv.show_date = !gv.show_date;
                        gv.show_date
                    }
                };
                if turned_on {
                    gv.show_info = true;
                } else if !gv.any_field_enabled() {
                    gv.show_info = false;
                }
                self.app_settings.save();
            }
            Message::GridRightClickPos(pos) => {
                self.last_right_click_pos = pos;
            }
            Message::GridTileRightClicked(idx) => {
                if idx < self.files.len() {
                    self.grid_context_menu = Some(GridContextMenu {
                        position: self.last_right_click_pos,
                        target: Some(idx),
                    });
                }
            }
            Message::GridBackgroundRightClicked(pos) => {
                self.last_right_click_pos = pos;
                self.grid_context_menu = Some(GridContextMenu {
                    position: pos,
                    target: None,
                });
            }
            Message::CloseGridContextMenu => {
                self.grid_context_menu = None;
            }
            Message::ContextMenuNoOp => {}
            Message::ContextMenuOpenPhoto(idx) => {
                self.grid_context_menu = None;
                return self.update(Message::OpenPhotoAt(idx));
            }
            Message::ContextMenuSetFlag(idx, flag) => {
                self.grid_context_menu = None;
                if self.grid_selected.len() > 1 && self.grid_selected.contains(&idx) {
                    let indices: Vec<usize> = self.grid_selected.iter().copied().collect();
                    for i in indices {
                        if let Some(path) = self.files.get(i).cloned() {
                            self.library.set_flag(&path, flag);
                            self.maybe_write_xmp(&path);
                        }
                    }
                } else if let Some(path) = self.files.get(idx).cloned() {
                    self.current_index = idx;
                    self.library.set_flag(&path, flag);
                    self.maybe_write_xmp(&path);
                }
            }
            Message::ContextMenuSetRating(idx, stars) => {
                self.grid_context_menu = None;
                if self.grid_selected.len() > 1 && self.grid_selected.contains(&idx) {
                    let indices: Vec<usize> = self.grid_selected.iter().copied().collect();
                    for i in indices {
                        if let Some(path) = self.files.get(i).cloned() {
                            self.library.set_rating(&path, stars);
                            self.maybe_write_xmp(&path);
                        }
                    }
                } else if let Some(path) = self.files.get(idx).cloned() {
                    self.current_index = idx;
                    let cur = self.library.get(&path).rating;
                    let next = if stars > 0 && cur == stars { 0 } else { stars };
                    self.library.set_rating(&path, next);
                    self.maybe_write_xmp(&path);
                }
            }
            Message::ContextMenuToggleOptionsBar => {
                self.grid_context_menu = None;
                self.show_grid_view_options = !self.show_grid_view_options;
            }
            Message::ContextMenuSelectAll => {
                self.grid_context_menu = None;
                return self.update(Message::GridSelectAllVisible);
            }
            Message::ContextMenuClearSelection => {
                self.grid_context_menu = None;
                return self.update(Message::GridClearSelection);
            }
            Message::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers;
            }
            Message::KeyPressed(key, modifiers) => {
                self.modifiers = modifiers;

                // Escape always dismisses active text inputs / Import dialog first.
                if matches!(key.as_ref(), Key::Named(Named::Escape)) {
                    if self.editing_tags {
                        self.editing_tags = false;
                        self.tag_input.clear();
                        return Task::none();
                    }
                    if self.editing_batch_tags {
                        self.editing_batch_tags = false;
                        self.batch_tag_input.clear();
                        return Task::none();
                    }
                    if self.editing_search {
                        self.editing_search = false;
                        return Task::none();
                    }
                    if self.import.open {
                        if !self.import.importing {
                            self.import.open = false;
                        }
                        return Task::none();
                    }
                    if self.export_modal_open {
                        if !self.exporting_now {
                            self.export_modal_open = false;
                        }
                        return Task::none();
                    }
                }

                // While the Import dialog is open, don't trigger background viewer shortcuts.
                if self.import.open {
                    return Task::none();
                }

                // Handle Ctrl+Z / Ctrl+Shift+Z (Undo/Redo) and Ctrl+Shift+C/V (Copy/Paste Edits)
                if modifiers.control() && !modifiers.alt() && !modifiers.logo() {
                    if let Key::Character(c) = key.as_ref() {
                        match c.to_ascii_lowercase().as_str() {
                            "z" if modifiers.shift() => return self.update(Message::RedoEdit),
                            "z" => return self.update(Message::UndoEdit),
                            "y" => return self.update(Message::RedoEdit),
                            "c" if modifiers.shift() => return self.update(Message::CopyPhotoEdits),
                            "v" if modifiers.shift() => {
                                return self.update(Message::PastePhotoEdits);
                            }
                            "j" if !modifiers.shift() && self.view_mode == ViewMode::Grid => {
                                return self.update(Message::ToggleGridViewOptionsBar);
                            }
                            _ => {}
                        }
                    }
                    return Task::none();
                }

                // Don't hijack other OS/WM combos (Alt/Super + key).
                if modifiers.alt() || modifiers.logo() {
                    return Task::none();
                }

                // Match characters case-insensitively so Caps Lock / Shift never breaks shortcuts.
                let lower_key: Option<String> = match key.as_ref() {
                    Key::Character(c) => Some(c.to_ascii_lowercase()),
                    _ => None,
                };
                if let Some(ch) = lower_key.as_deref() {
                    match ch {
                        "h" => return self.update(Message::ToggleImmersion),
                        "i" => return self.update(Message::ToggleImport),
                        "v" => return self.update(Message::ToggleTwoUpCompare),
                        "/" => {
                            if !self.files.is_empty() {
                                return self.update(Message::StartSearch);
                            }
                            return Task::none();
                        }
                        "a" => {
                            if self.view_mode == ViewMode::Photo && !self.files.is_empty() {
                                return self.update(Message::StartTagEditing);
                            } else if self.view_mode == ViewMode::Grid
                                && !self.grid_selected.is_empty()
                            {
                                return self.update(Message::StartBatchTagging);
                            }
                            return Task::none();
                        }
                        "m" => {
                            if self.view_mode == ViewMode::Grid && !self.show_settings {
                                let next = !self.app_settings.grid_view.show_info;
                                return self.update(Message::SetGridShowInfo(next));
                            }
                            return Task::none();
                        }
                        "," => return self.update(Message::ToggleSettings),
                        "b" => return self.update(Message::ToggleSidebar),
                        "j" => {
                            if !self.show_settings {
                                return self.update(Message::NextPhoto);
                            }
                            return Task::none();
                        }
                        "k" => {
                            if !self.show_settings {
                                return self.update(Message::PrevPhoto);
                            }
                            return Task::none();
                        }
                        "g" => {
                            let next = if self.view_mode == ViewMode::Grid {
                                ViewMode::Photo
                            } else {
                                ViewMode::Grid
                            };
                            return self.update(Message::SetViewMode(next));
                        }
                        "o" => return self.update(Message::OpenFolderDialog),
                        "r" => return self.update(Message::ToggleRenderLab),
                        "t" => return self.update(Message::ToggleFilmstrip),
                        "c" => return self.update(Message::ToggleCompare),
                        "w" => return self.update(Message::ToggleSplitWipe),
                        "z" => return self.update(Message::ToggleLoupe),
                        "e" => return self.update(Message::ToggleFocusPeaking),
                        "l" => return self.update(Message::ToggleClippingOverlay),
                        "[" => {
                            if self.view_mode == ViewMode::Photo {
                                return self.update(Message::RotateActive(-1));
                            }
                            return Task::none();
                        }
                        "]" => {
                            if self.view_mode == ViewMode::Photo {
                                return self.update(Message::RotateActive(1));
                            }
                            return Task::none();
                        }
                        "p" => return self.update(Message::SetCullFlag(CullFlag::Pick)),
                        "x" => return self.update(Message::SetCullFlag(CullFlag::Reject)),
                        "u" => return self.update(Message::SetCullFlag(CullFlag::Unflagged)),
                        "f" => {
                            if modifiers.shift() {
                                return self.update(Message::ToggleFullscreen);
                            }
                            self.transform = ViewTransform::default();
                            return Task::none();
                        }
                        "0" | ")" => {
                            if self.view_mode == ViewMode::Grid || modifiers.shift() {
                                return self.update(Message::SetRating(0));
                            } else {
                                self.transform = ViewTransform::default();
                            }
                            return Task::none();
                        }
                        "1" | "!" => {
                            if self.view_mode == ViewMode::Grid || modifiers.shift() {
                                return self.update(Message::SetRating(1));
                            } else {
                                self.transform.fit_mode = false;
                                self.transform.zoom = 1.0;
                                self.transform.pan = [0.0, 0.0];
                            }
                            return Task::none();
                        }
                        "2" | "@" => {
                            if self.view_mode == ViewMode::Grid || modifiers.shift() {
                                return self.update(Message::SetRating(2));
                            } else {
                                self.transform.fit_mode = false;
                                self.transform.zoom = 2.0;
                                self.transform.pan = [0.0, 0.0];
                            }
                            return Task::none();
                        }
                        "3" | "#" => {
                            if self.view_mode == ViewMode::Grid || modifiers.shift() {
                                return self.update(Message::SetRating(3));
                            }
                            return Task::none();
                        }
                        "4" | "$" => {
                            if self.view_mode == ViewMode::Grid || modifiers.shift() {
                                return self.update(Message::SetRating(4));
                            }
                            return Task::none();
                        }
                        "5" | "%" => {
                            if self.view_mode == ViewMode::Grid || modifiers.shift() {
                                return self.update(Message::SetRating(5));
                            }
                            return Task::none();
                        }
                        "=" | "+" => return self.update(Message::ZoomStep(1.25)),
                        "-" => return self.update(Message::ZoomStep(0.8)),
                        _ => return Task::none(),
                    }
                }

                match key.as_ref() {
                    Key::Named(Named::F11) => {
                        return self.update(Message::ToggleFullscreen);
                    }
                    Key::Named(Named::Tab) => {
                        return self.update(Message::ToggleImmersion);
                    }
                    Key::Named(Named::Escape) => {
                        if self.fullscreen_mode {
                            return self.set_fullscreen(false);
                        } else if self.grid_context_menu.is_some() {
                            self.grid_context_menu = None;
                        } else if self.show_grid_view_options && self.view_mode == ViewMode::Grid {
                            self.show_grid_view_options = false;
                        } else if !self.grid_selected.is_empty() && self.view_mode == ViewMode::Grid {
                            self.grid_selected.clear();
                            self.batch_tag_status = None;
                        } else if self.show_settings {
                            self.show_settings = false;
                        } else if self.immersion_mode {
                            self.immersion_mode = false;
                        } else if self.settings.loupe_enabled {
                            self.settings.loupe_enabled = false;
                        } else if self.settings.split_wipe {
                            self.settings.split_wipe = false;
                        } else if self.view_mode == ViewMode::Photo && !self.files.is_empty() {
                            self.view_mode = ViewMode::Grid;
                        }
                    }
                    Key::Named(Named::Enter) | Key::Named(Named::Space) => {
                        if !self.show_settings
                            && self.view_mode == ViewMode::Grid
                            && !self.files.is_empty()
                        {
                            return self.update(Message::OpenPhotoAt(self.current_index));
                        }
                    }
                    Key::Named(Named::ArrowRight) => {
                        if !self.show_settings {
                            return self.update(Message::NextPhoto);
                        }
                    }
                    Key::Named(Named::ArrowLeft) => {
                        if !self.show_settings {
                            return self.update(Message::PrevPhoto);
                        }
                    }
                    _ => {}
                }
            }
        }

        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let is_fullscreen_stage = self.fullscreen_mode
            && !self.show_settings
            && !self.import.open
            && !self.export_modal_open;

        let content: Element<'_, Message> = if is_fullscreen_stage {
            self.view_fullscreen_stage()
        } else if self.immersion_mode
            && self.view_mode == ViewMode::Photo
            && !self.show_settings
            && !self.import.open
        {
            self.view_photo_stage()
        } else {
            let top_bar = self.view_top_bar();
            let center_area: Element<'_, Message> = if self.import.open {
                self.view_import_panel()
            } else if self.export_modal_open {
                self.view_export_panel()
            } else if self.show_settings {
                self.view_settings_panel()
            } else {
                match self.view_mode {
                    ViewMode::Grid => self.view_grid(),
                    ViewMode::Compare => self.view_compare_stage(),
                    ViewMode::Photo => {
                        let stage = self.view_photo_stage();
                        if self.show_render_lab {
                            row![stage, self.view_render_lab()]
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .into()
                        } else {
                            stage
                        }
                    }
                }
            };

            let body: Element<'_, Message> = if self.app_settings.show_sidebar {
                row![self.view_sidebar(), center_area]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            } else {
                center_area
            };

            let mut root = column![top_bar, body]
                .width(Length::Fill)
                .height(Length::Fill);

            if !self.import.open
                && !self.show_settings
                && self.view_mode == ViewMode::Photo
                && self.show_filmstrip
                && !self.files.is_empty()
            {
                root = root.push(self.view_filmstrip());
            }

            root.into()
        };

        let bg = if is_fullscreen_stage {
            Color::BLACK
        } else {
            self.palette.canvas_bg
        };
        let root_container = container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                ..Default::default()
            });

        let show_ctx_menu = self.grid_context_menu.filter(|_| {
            !is_fullscreen_stage
                && !self.show_settings
                && !self.import.open
                && !self.export_modal_open
                && self.view_mode == ViewMode::Grid
        });

        let mut layers = stack![root_container]
            .width(Length::Fill)
            .height(Length::Fill);

        if let Some(menu) = show_ctx_menu {
            let backdrop = mouse_area(
                container(text(""))
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .on_press(Message::CloseGridContextMenu)
            .on_right_press(Message::CloseGridContextMenu)
            .on_scroll(|_| Message::CloseGridContextMenu)
            .interaction(mouse::Interaction::Idle);

            let menu_layer =
                responsive(move |viewport| self.view_grid_context_menu(menu, viewport));

            layers = layers.push(backdrop).push(menu_layer);
        }

        layers.into()
    }

    fn view_sidebar(&self) -> Element<'_, Message> {
        let p = &self.palette;
        let current_target = self
            .folder
            .clone()
            .unwrap_or_else(|| self.tree_root.clone());
        let is_fav = self.app_settings.is_favorite(&current_target);

        let fav_icon_color = if is_fav { p.accent } else { p.text_muted };
        let fav_label_color = if is_fav { p.text_secondary } else { p.text_muted };
        let hover_ghost = Color::from_rgba(1.0, 1.0, 1.0, 0.06);
        let pin_btn = button(
            row![
                text(if is_fav { "★" } else { "☆" })
                    .size(12)
                    .color(fav_icon_color),
                text(if is_fav { "Saved" } else { "Favorite" })
                    .size(11)
                    .color(fav_label_color),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([3, 7]))
        .style(move |_, status| button::Style {
            background: match status {
                button::Status::Hovered => Some(Background::Color(hover_ghost)),
                _ => None,
            },
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(Message::ToggleFavoriteCurrent);

        let mut fav_list = column![].spacing(3);
        if self.app_settings.favorites.is_empty() {
            fav_list = fav_list.push(
                text("No favorites yet — click ☆ Favorite on any folder.")
                    .size(11)
                    .color(p.text_muted),
            );
        } else {
            for fav in &self.app_settings.favorites {
                let name = fav
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| fav.to_string_lossy().to_string());
                let active = self.library_scope.is_none() && self.folder.as_ref() == Some(fav);

                let fav_btn = self.sidebar_icon_row_button(
                    "★",
                    p.accent,
                    &name,
                    active,
                    Message::NavigateFolder(fav.clone()),
                );

                let muted = p.text_muted;
                let remove_btn = button(text("×").size(13).color(muted))
                    .padding(Padding::from([4, 7]))
                    .style(|_, status| {
                        let bg = match status {
                            button::Status::Hovered => {
                                Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08)))
                            }
                            _ => None,
                        };
                        button::Style {
                            background: bg,
                            border: Border {
                                radius: 4.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    })
                    .on_press(Message::RemoveFavorite(fav.clone()));

                fav_list = fav_list.push(
                    row![fav_btn, remove_btn]
                        .spacing(2)
                        .align_y(Alignment::Center),
                );
            }
        }

        // Current tree root header + Up button
        let root_name = self
            .tree_root
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.tree_root.to_string_lossy().to_string());

        let in_folder_mode = self.library_scope.is_none();

        let can_go_up = self.tree_root.parent().is_some();
        let root_active = in_folder_mode && self.folder.as_ref() == Some(&self.tree_root);
        let up_row = row![
            self.sidebar_row_button(
                &root_name,
                root_active,
                Message::SelectTreeFolder(self.tree_root.clone()),
            ),
            if can_go_up {
                self.chrome_button("↑ Up", false, Message::NavigateUp)
            } else {
                text("").into()
            },
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        let mut tree_rows: Vec<Element<'_, Message>> = Vec::new();
        let top_children = self
            .dir_children_cache
            .get(&self.tree_root)
            .cloned()
            .unwrap_or_default();
        if top_children.is_empty() {
            tree_rows.push(text("No subfolders").size(11).color(p.text_muted).into());
        } else {
            for child in top_children {
                self.push_tree_nodes(&child, 0, &mut tree_rows);
            }
        }
        let folder_list = column(tree_rows).spacing(2);

        let mut drives_list = column![].spacing(3);
        if self.external_drives.is_empty() {
            drives_list = drives_list.push(
                text("No external drives mounted")
                    .size(11)
                    .color(p.text_muted),
            );
        } else {
            for drive in &self.external_drives {
                let active = in_folder_mode
                    && (self.folder.as_ref() == Some(&drive.path)
                        || self.tree_root.starts_with(&drive.path));
                let dot_icon = if active { "●" } else { "○" };
                let dot_color = if active { p.accent } else { p.text_muted };
                drives_list = drives_list.push(self.sidebar_icon_row_button(
                    dot_icon,
                    dot_color,
                    &drive.label,
                    active,
                    Message::NavigateFolder(drive.path.clone()),
                ));
            }
        }

        let muted = p.text_muted;
        let refresh_drives_btn = button(text("↻").size(12).color(muted))
            .padding(Padding::from([3, 6]))
            .style(move |_, status| button::Style {
                background: match status {
                    button::Status::Hovered => Some(Background::Color(hover_ghost)),
                    _ => None,
                },
                border: Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::RefreshDrives);

        let sub_on = self.app_settings.include_subfolders;
        let track_bg = if sub_on {
            Color { a: 0.24, ..p.accent }
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
        };
        let track_border = if sub_on {
            Color { a: 0.48, ..p.accent }
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.14)
        };
        let knob_color = if sub_on { p.accent } else { p.text_muted };
        let knob = container(text(""))
            .width(Length::Fixed(9.0))
            .height(Length::Fixed(9.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(knob_color)),
                border: Border {
                    radius: 5.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });
        let switch_track = container(knob)
            .width(Length::Fixed(26.0))
            .height(Length::Fixed(15.0))
            .padding(Padding::from([0, 3]))
            .align_x(if sub_on {
                Alignment::End
            } else {
                Alignment::Start
            })
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(track_bg)),
                border: Border {
                    color: track_border,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });
        let sub_label_color = if sub_on { p.text_primary } else { p.text_muted };
        let subfolders_toggle = button(
            row![
                text("Subfolders").size(11).color(sub_label_color),
                switch_track,
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([3, 5]))
        .style(move |_, status| button::Style {
            background: match status {
                button::Status::Hovered => Some(Background::Color(hover_ghost)),
                _ => None,
            },
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(Message::ToggleIncludeSubfolders);

        // Cross-folder LIBRARY section
        let total_lib = self.library.total_count();
        let picks_lib = self.library.picks_count();
        let rated_lib = self.library.rated_count();
        let lib_tags = self.library.all_tag_counts();
        let lib_months = self.library.timeline_months();

        let mut library_col = column![
            self.sidebar_count_row_button(
                "◈",
                11.0,
                p.text_secondary,
                "All Photos",
                total_lib,
                self.library_scope == Some(LibraryScope::AllIndexed),
                Message::OpenLibraryScope(LibraryScope::AllIndexed),
            ),
            row![
                space::horizontal().width(Length::Fixed(12.0)),
                self.sidebar_count_row_button(
                    "●",
                    11.0,
                    Color::from_rgb8(0x6A, 0xCF, 0x88),
                    "All Picks",
                    picks_lib,
                    self.library_scope == Some(LibraryScope::Picks),
                    Message::OpenLibraryScope(LibraryScope::Picks),
                ),
            ]
            .align_y(Alignment::Center),
            row![
                space::horizontal().width(Length::Fixed(12.0)),
                self.sidebar_count_row_button(
                    "★",
                    11.0,
                    p.accent,
                    "Rated",
                    rated_lib,
                    self.library_scope == Some(LibraryScope::Rated),
                    Message::OpenLibraryScope(LibraryScope::Rated),
                ),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(2);

        // Expandable Tags group
        if !lib_tags.is_empty() {
            let tags_chev = if self.library_tags_expanded { "▾" } else { "▸" };
            library_col = library_col.push(
                row![
                    space::horizontal().width(Length::Fixed(12.0)),
                    self.sidebar_count_row_button(
                        tags_chev,
                        15.0,
                        p.text_secondary,
                        "Tags",
                        lib_tags.len(),
                        false,
                        Message::ToggleLibraryTags,
                    ),
                ]
                .align_y(Alignment::Center),
            );
            if self.library_tags_expanded {
                for (tag, count) in lib_tags.iter().take(24) {
                    let active =
                        self.library_scope.as_ref() == Some(&LibraryScope::Tag(tag.clone()));
                    library_col = library_col.push(
                        row![
                            space::horizontal().width(Length::Fixed(26.0)),
                            self.sidebar_count_row_button(
                                "#",
                                11.0,
                                p.text_muted,
                                tag,
                                *count,
                                active,
                                Message::OpenLibraryScope(LibraryScope::Tag(tag.clone())),
                            ),
                        ]
                        .align_y(Alignment::Center),
                    );
                }
            }
        }

        // Expandable Timeline (Year / Month) group
        if !lib_months.is_empty() {
            let tl_chev = if self.library_timeline_expanded { "▾" } else { "▸" };
            library_col = library_col.push(
                row![
                    space::horizontal().width(Length::Fixed(12.0)),
                    self.sidebar_count_row_button(
                        tl_chev,
                        15.0,
                        p.text_secondary,
                        "Timeline",
                        lib_months.len(),
                        false,
                        Message::ToggleLibraryTimeline,
                    ),
                ]
                .align_y(Alignment::Center),
            );
            if self.library_timeline_expanded {
                for (ym, count) in lib_months.iter().take(24) {
                    let active =
                        self.library_scope.as_ref() == Some(&LibraryScope::Month(ym.clone()));
                    let label = format_month_label(ym);
                    library_col = library_col.push(
                        row![
                            space::horizontal().width(Length::Fixed(26.0)),
                            self.sidebar_count_row_button(
                                "·",
                                11.0,
                                p.text_muted,
                                &label,
                                *count,
                                active,
                                Message::OpenLibraryScope(LibraryScope::Month(ym.clone())),
                            ),
                        ]
                        .align_y(Alignment::Center),
                    );
                }
            }
        }

        let sidebar_content = column![
            text("LIBRARY").size(11).color(p.text_muted),
            library_col,
            self.divider(),
            row![
                text("FAVORITES").size(11).color(p.text_muted),
                space::horizontal(),
                pin_btn,
            ]
            .align_y(Alignment::Center),
            fav_list,
            self.divider(),
            row![
                text("DRIVES").size(11).color(p.text_muted),
                space::horizontal(),
                refresh_drives_btn,
            ]
            .align_y(Alignment::Center),
            drives_list,
            self.divider(),
            row![
                text("FOLDERS").size(11).color(p.text_muted),
                space::horizontal(),
                subfolders_toggle,
            ]
            .align_y(Alignment::Center),
            up_row,
            folder_list,
            self.divider(),
            self.inspector_choice_button("+ Open Folder…", false, Message::OpenFolderDialog),
        ]
        .spacing(10)
        .padding(Padding::from([14, 12]));

        let surface = p.surface;
        let border = p.border;
        container(scrollable(sidebar_content))
            .width(Length::Fixed(242.0))
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(surface)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn push_tree_nodes<'a>(
        &self,
        dir: &PathBuf,
        depth: usize,
        out: &mut Vec<Element<'a, Message>>,
    ) {
        if depth > 6 {
            return;
        }
        let p = &self.palette;
        let is_expanded = self.expanded_dirs.contains(dir);
        let is_active = self.library_scope.is_none() && self.folder.as_ref() == Some(dir);

        let name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Folder")
            .to_string();

        let chevron = if is_expanded { "▾" } else { "▸" };
        let chevron_color = p.text_secondary;
        let hover_bg = p.surface_elevated;

        let toggle_btn = button(text(chevron).size(15).color(chevron_color))
            .padding(Padding::from([3, 6]))
            .style(move |_, status| button::Style {
                background: match status {
                    button::Status::Hovered => Some(Background::Color(hover_bg)),
                    _ => None,
                },
                border: Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::ToggleTreeExpand(dir.clone()));

        let folder_btn =
            self.sidebar_row_button(&name, is_active, Message::SelectTreeFolder(dir.clone()));

        let indent = (depth as f32) * 14.0;
        let node_row = row![
            space::horizontal().width(Length::Fixed(indent)),
            toggle_btn,
            folder_btn,
        ]
        .spacing(2)
        .align_y(Alignment::Center);

        out.push(node_row.into());

        if is_expanded {
            if let Some(children) = self.dir_children_cache.get(dir) {
                for child in children {
                    self.push_tree_nodes(child, depth + 1, out);
                }
            }
        }
    }

    fn view_settings_panel(&self) -> Element<'_, Message> {
        let p = &self.palette;
        let xmp_enabled = self.app_settings.xmp_sidecars;

        let xmp_toggle = row![
            column![
                text("Standard .xmp Sidecar Files")
                    .size(14)
                    .color(p.text_primary),
                text("Write and read xmp:Rating and digiKam:PickLabel next to each JPEG (compatible with Lightroom, Darktable, and DigiKam). Original JPEGs are never modified.")
                    .size(12)
                    .color(p.text_secondary),
            ]
            .spacing(4)
            .width(Length::Fill),
            toggler(xmp_enabled).on_toggle(Message::SetXmpSidecars),
        ]
        .spacing(16)
        .align_y(Alignment::Center);

        let sync_row: Element<'_, Message> = if xmp_enabled && !self.files.is_empty() {
            row![
                text("Export existing picks & star ratings in the current folder to .xmp sidecars:")
                    .size(12)
                    .color(p.text_muted),
                space::horizontal(),
                self.chrome_button("Sync Current Folder to .xmp", true, Message::SyncFolderXmpNow),
            ]
            .align_y(Alignment::Center)
            .into()
        } else {
            text("").into()
        };

        let render_defaults_row = row![
            column![
                text("Default Rendering Pipeline")
                    .size(14)
                    .color(p.text_primary),
                text(format!(
                    "Current saved defaults: {}  ·  Linear-Light: {}  ·  ICC: {}  ·  CAS: {}%",
                    self.app_settings.default_filter.label(),
                    if self.app_settings.default_linear_light { "ON" } else { "OFF" },
                    if self.app_settings.default_icc { "ON" } else { "OFF" },
                    (self.app_settings.default_sharpen * 100.0).round() as i32
                ))
                .size(12)
                .color(p.text_secondary),
            ]
            .spacing(4)
            .width(Length::Fill),
            self.chrome_button(
                "Save Current Render Lab as Default",
                false,
                Message::SaveRenderDefaults
            ),
        ]
        .spacing(16)
        .align_y(Alignment::Center);

        let status_el: Element<'_, Message> = if let Some(msg) = &self.settings_status {
            text(msg).size(12).color(p.accent).into()
        } else {
            text("").into()
        };

        let cfg_path = settings_path().to_string_lossy().to_string();
        let version_str = format!("v{}", env!("CARGO_PKG_VERSION"));
        let surface_el = p.surface_elevated;
        let border = p.border;
        let accent = p.accent;

        let tab_bar = row![
            self.chrome_button(
                "General",
                self.settings_tab == SettingsTab::General,
                Message::SetSettingsTab(SettingsTab::General),
            ),
            self.chrome_button(
                "About",
                self.settings_tab == SettingsTab::About,
                Message::SetSettingsTab(SettingsTab::About),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let header_row = row![
            text(match self.settings_tab {
                SettingsTab::General => "Settings",
                SettingsTab::About => "About Omaphotos",
            })
            .size(20)
            .color(p.text_primary),
            space::horizontal().width(Length::Fixed(16.0)),
            tab_bar,
            space::horizontal(),
            self.primary_button("Done (Esc)", Message::ToggleSettings),
        ]
        .align_y(Alignment::Center);

        let body: Element<'_, Message> = match self.settings_tab {
            SettingsTab::General => {
                let raw_pair_toggle = row![
                    column![
                        text("RAW+JPEG Sidecar Pairing")
                            .size(14)
                            .color(p.text_primary),
                        text("Keep matching camera RAW files (.RAF, .NEF, .ARW, .CR3, .DNG) paired with their JPEGs during Import, Export Picks, and Trash Rejects.")
                            .size(12)
                            .color(p.text_secondary),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    toggler(self.app_settings.pair_raw_files).on_toggle(Message::SetPairRawFiles),
                ]
                .spacing(16)
                .align_y(Alignment::Center);

                let gv = self.app_settings.grid_view;
                let grid_info_toggle = row![
                    column![
                        text("Show File Info Under Grid Thumbnails")
                            .size(14)
                            .color(p.text_primary),
                        text("Display selected metadata in a fixed-height footer below each tile so rows stay aligned. Press M in Grid View to toggle or Ctrl+J for options.")
                            .size(12)
                            .color(p.text_secondary),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    toggler(gv.show_info).on_toggle(Message::SetGridShowInfo),
                ]
                .spacing(16)
                .align_y(Alignment::Center);

                let grid_field_chips = row![
                    self.chrome_button(
                        "Filename",
                        gv.show_info && gv.show_filename,
                        Message::ToggleGridInfoField(GridInfoField::Filename),
                    ),
                    self.chrome_button(
                        "Flag",
                        gv.show_info && gv.show_flag,
                        Message::ToggleGridInfoField(GridInfoField::Flag),
                    ),
                    self.chrome_button(
                        "Rating",
                        gv.show_info && gv.show_rating,
                        Message::ToggleGridInfoField(GridInfoField::Rating),
                    ),
                    self.chrome_button(
                        "Dimensions",
                        gv.show_info && gv.show_dimensions,
                        Message::ToggleGridInfoField(GridInfoField::Dimensions),
                    ),
                    self.chrome_button(
                        "Camera",
                        gv.show_info && gv.show_camera,
                        Message::ToggleGridInfoField(GridInfoField::Camera),
                    ),
                    self.chrome_button(
                        "Date",
                        gv.show_info && gv.show_date,
                        Message::ToggleGridInfoField(GridInfoField::Date),
                    ),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .wrap();

                column![
                    text("METADATA & SIDECARS").size(11).color(p.text_muted),
                    xmp_toggle,
                    sync_row,
                    raw_pair_toggle,
                    self.divider(),
                    text("GRID VIEW OPTIONS").size(11).color(p.text_muted),
                    grid_info_toggle,
                    grid_field_chips,
                    self.divider(),
                    text("RENDERING DEFAULTS").size(11).color(p.text_muted),
                    render_defaults_row,
                    self.divider(),
                    text("STORAGE").size(11).color(p.text_muted),
                    self.diag_row("Settings File", &cfg_path),
                    self.diag_row(
                        "Favorites Saved",
                        &format!("{} folder(s)", self.app_settings.favorites.len())
                    ),
                    status_el,
                ]
                .spacing(14)
                .into()
            }
            SettingsTab::About => {
                let version_pill = container(
                    text(version_str.clone())
                        .size(12)
                        .font(system_fonts().mono)
                        .color(accent),
                )
                .padding(Padding::from([3, 9]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color { a: 0.14, ..accent })),
                    border: Border {
                        color: Color { a: 0.35, ..accent },
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                });

                let hero_card = container(
                    column![
                        row![
                            text("Omaphotos").size(22).color(p.text_primary),
                            version_pill,
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                        text("A fast, photo-centric JPEG viewer, culler, tagger, and SD card importer built in Rust + wgpu with 2-pass linear-light GPU resampling.")
                            .size(12)
                            .color(p.text_secondary),
                    ]
                    .spacing(8),
                )
                .width(Length::Fill)
                .padding(Padding::from([16, 18]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(surface_el)),
                    border: Border {
                        color: border,
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                });

                let platform = format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH);
                let fonts = system_fonts();

                column![
                    hero_card,
                    self.divider(),
                    text("SYSTEM & ENGINE").size(11).color(p.text_muted),
                    self.diag_row("Version", &version_str),
                    self.diag_row("Rendering Engine", "Iced 0.14 + wgpu (2-Pass Rgba16Float)"),
                    self.diag_row("GPU Adapter", &self.gpu_info),
                    self.diag_row("Platform", &platform),
                    self.diag_row("Color Pipeline", "zune-jpeg SIMD + qcms ICC + Linear-Light"),
                    self.diag_row(
                        "Fonts",
                        &format!("{} / {}", fonts.ui_name, fonts.mono_name),
                    ),
                    self.divider(),
                    text("PROJECT").size(11).color(p.text_muted),
                    self.diag_row("Repository", "github.com/paulsamoluk/omaphotos"),
                    self.diag_row("Settings File", &cfg_path),
                ]
                .spacing(12)
                .into()
            }
        };

        let card = column![header_row, self.divider(), body]
            .spacing(14)
            .padding(Padding::from([24, 28]))
            .max_width(720.0);

        let surface = p.surface;
        let boxed = container(card).style(move |_| container::Style {
            background: Some(Background::Color(surface)),
            border: Border {
                color: border,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        });

        container(scrollable(
            container(boxed)
                .width(Length::Fill)
                .padding(Padding::from([28, 28]))
                .align_x(Alignment::Center),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_edit_tab<'a>(
        &self,
        tab_bar: iced::widget::Row<'a, Message>,
        edits: &PhotoEdits,
    ) -> Element<'a, Message> {
        let p = &self.palette;
        let has_edits = !edits.is_default();

        let slider_row = |label: &'static str,
                          val_str: String,
                          range: std::ops::RangeInclusive<f32>,
                          val: f32,
                          default_val: f32,
                          step: f32,
                          on_change: fn(f32) -> Message|
         -> Element<'a, Message> {
            mouse_area(
                column![
                    row![
                        text(label).size(11).color(p.text_secondary),
                        space::horizontal(),
                        text(val_str)
                            .size(11)
                            .font(system_fonts().mono)
                            .color(p.text_primary),
                    ]
                    .align_y(Alignment::Center),
                    slider(range, val, on_change).step(step),
                ]
                .spacing(3),
            )
            .on_double_click(on_change(default_val))
            .into()
        };

        // 1. Rotate + Undo/Redo + Copy/Paste/Reset quick actions
        let can_undo = self
            .files
            .get(self.current_index)
            .and_then(|p| self.edit_undo.get(p))
            .is_some_and(|s| !s.is_empty());
        let can_redo = self
            .files
            .get(self.current_index)
            .and_then(|p| self.edit_redo.get(p))
            .is_some_and(|s| !s.is_empty());

        let mut quick_row = row![
            self.chrome_button("↺", false, Message::RotateActive(-1)),
            self.chrome_button("↻", false, Message::RotateActive(1)),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        if can_undo {
            quick_row = quick_row.push(self.chrome_button("↶", false, Message::UndoEdit));
        }
        if can_redo {
            quick_row = quick_row.push(self.chrome_button("↷", false, Message::RedoEdit));
        }
        quick_row = quick_row.push(space::horizontal());
        if has_edits {
            quick_row = quick_row.push(self.chrome_button("Reset", false, Message::ResetPhotoEdits));
        } else {
            quick_row = quick_row.push(text("Unedited").size(11).color(p.text_muted));
        }

        let copy_paste_row = row![
            self.chrome_button("Copy Edits", false, Message::CopyPhotoEdits),
            if self.copied_edits.is_some() {
                self.chrome_button("Paste Edits", true, Message::PastePhotoEdits)
            } else {
                text("").into()
            },
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // 2. Crop & Straighten
        let mut aspect_row = row![].spacing(4);
        for asp in CropAspect::ALL {
            aspect_row = aspect_row.push(self.chrome_button(
                asp.label(),
                edits.crop_aspect == asp,
                Message::SetCropAspect(asp),
            ));
        }

        let straighten_el = slider_row(
            "Straighten",
            format!("{:+.1}°", edits.straighten_deg),
            -15.0..=15.0_f32,
            edits.straighten_deg,
            0.0,
            0.25,
            Message::SetStraighten,
        );
        let crop_zoom_el = slider_row(
            "Crop Zoom",
            format!("{}%", (edits.crop_scale * 100.0).round() as i32),
            0.35..=1.0_f32,
            edits.crop_scale,
            1.0,
            0.01,
            Message::SetCropScale,
        );
        let crop_pos_el: Element<'a, Message> = if edits.crop_aspect != CropAspect::Original
            || (edits.crop_scale - 1.0).abs() > 0.005
        {
            column![
                slider_row(
                    "Crop Pan X",
                    format!("{:+.0}%", edits.crop_offset_x * 200.0),
                    -0.5..=0.5_f32,
                    edits.crop_offset_x,
                    0.0,
                    0.02,
                    Message::SetCropOffsetX,
                ),
                slider_row(
                    "Crop Pan Y",
                    format!("{:+.0}%", edits.crop_offset_y * 200.0),
                    -0.5..=0.5_f32,
                    edits.crop_offset_y,
                    0.0,
                    0.02,
                    Message::SetCropOffsetY,
                ),
            ]
            .spacing(6)
            .into()
        } else {
            text("").size(1).into()
        };

        // 3. Tone
        let tone_col = column![
            slider_row(
                "Exposure",
                format!("{:+.2} EV", edits.exposure),
                -2.0..=2.0_f32,
                edits.exposure,
                0.0,
                0.05,
                Message::SetExposure,
            ),
            slider_row(
                "Contrast",
                format!("{:+.0}", edits.contrast * 100.0),
                -1.0..=1.0_f32,
                edits.contrast,
                0.0,
                0.02,
                Message::SetContrast,
            ),
            slider_row(
                "Highlights",
                format!("{:+.0}", edits.highlights * 100.0),
                -1.0..=1.0_f32,
                edits.highlights,
                0.0,
                0.02,
                Message::SetHighlights,
            ),
            slider_row(
                "Shadows",
                format!("{:+.0}", edits.shadows * 100.0),
                -1.0..=1.0_f32,
                edits.shadows,
                0.0,
                0.02,
                Message::SetShadows,
            ),
        ]
        .spacing(6);

        // 4. Color
        let color_col = column![
            slider_row(
                "Temperature",
                format!("{:+.0}", edits.temperature * 100.0),
                -1.0..=1.0_f32,
                edits.temperature,
                0.0,
                0.02,
                Message::SetTemperature,
            ),
            slider_row(
                "Tint",
                format!("{:+.0}", edits.tint * 100.0),
                -1.0..=1.0_f32,
                edits.tint,
                0.0,
                0.02,
                Message::SetTint,
            ),
            slider_row(
                "Saturation",
                format!("{:+.0}", edits.saturation * 100.0),
                -1.0..=1.0_f32,
                edits.saturation,
                0.0,
                0.02,
                Message::SetSaturation,
            ),
        ]
        .spacing(6);

        // 5. Tone Curve (directly draggable + double-click to reset)
        let curve_graph = tone_curve_widget(
            edits.curve_shadows,
            edits.curve_midtones,
            edits.curve_highlights,
            p.accent,
            p.border,
            p.surface_elevated,
            Message::ToneCurve,
        );
        let curve_col = column![
            curve_graph,
            text("Drag curve points directly · double-click to reset")
                .size(10)
                .color(p.text_muted),
            slider_row(
                "Curve Shadows",
                format!("{:+.0}", edits.curve_shadows * 100.0),
                -0.5..=0.5_f32,
                edits.curve_shadows,
                0.0,
                0.02,
                Message::SetCurveShadows,
            ),
            slider_row(
                "Curve Midtones",
                format!("{:+.0}", edits.curve_midtones * 100.0),
                -0.5..=0.5_f32,
                edits.curve_midtones,
                0.0,
                0.02,
                Message::SetCurveMidtones,
            ),
            slider_row(
                "Curve Highlights",
                format!("{:+.0}", edits.curve_highlights * 100.0),
                -0.5..=0.5_f32,
                edits.curve_highlights,
                0.0,
                0.02,
                Message::SetCurveHighlights,
            ),
        ]
        .spacing(6);

        // 6. Vignette
        let vig_el = slider_row(
            "Vignette",
            format!("{:+.0}", edits.vignette * 100.0),
            -1.0..=1.0_f32,
            edits.vignette,
            0.0,
            0.02,
            Message::SetVignette,
        );

        let export_btn = row![
            space::horizontal(),
            self.primary_button("Export Photo…", Message::OpenExportModal(false)),
        ];

        column![
            tab_bar,
            quick_row,
            copy_paste_row,
            text("Non-destructive · C/W compare · Ctrl+Z undo")
                .size(10)
                .color(p.text_muted),
            self.divider(),
            text("CROP & STRAIGHTEN").size(11).color(p.text_muted),
            aspect_row,
            straighten_el,
            crop_zoom_el,
            crop_pos_el,
            self.divider(),
            text("TONE").size(11).color(p.text_muted),
            tone_col,
            self.divider(),
            text("COLOR").size(11).color(p.text_muted),
            color_col,
            self.divider(),
            text("TONE CURVE").size(11).color(p.text_muted),
            curve_col,
            self.divider(),
            text("VIGNETTE").size(11).color(p.text_muted),
            vig_el,
            self.divider(),
            export_btn,
        ]
        .spacing(9)
        .padding(Padding::from([14, 16]))
        .into()
    }

    fn view_export_panel(&self) -> Element<'_, Message> {
        let p = &self.palette;
        let surface = p.surface;
        let surface_el = p.surface_elevated;
        let border = p.border;

        let picks_count = self
            .files
            .iter()
            .filter(|path| self.library.get(path).flag == CullFlag::Pick)
            .count();

        let (scope_title, count_to_export) = if self.export_picks_mode {
            (
                format!(
                    "Exporting {} Picked Photo{}",
                    picks_count,
                    if picks_count == 1 { "" } else { "s" }
                ),
                picks_count,
            )
        } else {
            let name = self
                .files
                .get(self.current_index)
                .and_then(|path| path.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("Current Photo");
            (format!("Exporting \"{}\"", name), usize::from(!self.files.is_empty()))
        };

        let mut presets_col = column![].spacing(8);
        for preset in ExportPreset::ALL {
            let selected = self.export_preset == preset;
            let bg = if selected {
                Color::from_rgba(1.0, 1.0, 1.0, 0.10)
            } else {
                surface_el
            };
            let bdr = if selected {
                Color { a: 0.55, ..p.accent }
            } else {
                border
            };
            let dot = if selected { "●" } else { "○" };
            let dot_col = if selected { p.accent } else { p.text_muted };

            let card_btn = button(
                row![
                    text(dot).size(12).color(dot_col),
                    column![
                        text(preset.label()).size(13).color(p.text_primary),
                        text(preset.description()).size(11).color(p.text_secondary),
                    ]
                    .spacing(2),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([10, 14]))
            .style(move |_, status| button::Style {
                background: Some(Background::Color(match status {
                    button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.13),
                    _ => bg,
                })),
                border: Border {
                    color: bdr,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            })
            .on_press(Message::SetExportPreset(preset));

            presets_col = presets_col.push(card_btn);
        }

        let dest_str = self.export_dest.to_string_lossy().to_string();
        let dest_row = row![
            container(text(dest_str).size(12).color(p.text_primary))
                .width(Length::Fill)
                .padding(Padding::from([7, 10]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(surface_el)),
                    border: Border {
                        color: border,
                        width: 1.0,
                        radius: 5.0.into(),
                    },
                    ..Default::default()
                }),
            self.chrome_button("Choose…", false, Message::ExportChooseDest),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let action_btn: Element<'_, Message> = if self.exporting_now {
            self.chrome_button("Exporting…", false, Message::CloseExportModal)
        } else if count_to_export > 0 {
            self.primary_button(
                &format!(
                    "Export {} Photo{}",
                    count_to_export,
                    if count_to_export == 1 { "" } else { "s" }
                ),
                Message::RunSmartExport,
            )
        } else {
            self.chrome_button("No Photos to Export", false, Message::CloseExportModal)
        };

        let card = column![
            row![
                column![
                    text("Smart Export").size(20).color(p.text_primary),
                    text(scope_title).size(12).color(p.text_secondary),
                ]
                .spacing(2),
                space::horizontal(),
                self.chrome_button("Cancel (Esc)", false, Message::CloseExportModal),
            ]
            .align_y(Alignment::Center),
            self.divider(),
            text("EXPORT PRESET").size(11).color(p.text_muted),
            presets_col,
            self.divider(),
            text("DESTINATION FOLDER").size(11).color(p.text_muted),
            dest_row,
            self.divider(),
            row![
                text("Originals are never modified — all non-destructive edits are baked cleanly into exported copies.")
                    .size(11)
                    .color(p.text_muted)
                    .width(Length::Fill),
                action_btn,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ]
        .spacing(14)
        .padding(Padding::from([24, 28]))
        .max_width(680.0);

        let boxed = container(card).style(move |_| container::Style {
            background: Some(Background::Color(surface)),
            border: Border {
                color: border,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        });

        container(scrollable(
            container(boxed)
                .width(Length::Fill)
                .padding(Padding::from([28, 28]))
                .align_x(Alignment::Center),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_import_panel(&self) -> Element<'_, Message> {
        let p = &self.palette;
        let surface = p.surface;
        let border = p.border;

        // 1. Header + Source Drive / Folder Picker Bar
        let mut source_pills = row![
            text("SOURCE").size(11).color(p.text_muted),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        for drive in &self.external_drives {
            let active = self.import.source_dir.as_ref() == Some(&drive.path);
            source_pills = source_pills.push(self.chrome_button(
                &format!("◉ {}", drive.label),
                active,
                Message::ImportSelectSource(drive.path.clone()),
            ));
        }

        source_pills = source_pills
            .push(self.chrome_button("↻", false, Message::RefreshDrives))
            .push(self.chrome_button(
                "Choose Folder…",
                false,
                Message::ImportPickSourceDialog,
            ))
            .push(space::horizontal())
            .push(self.chrome_button("Close (Esc)", false, Message::ToggleImport));

        let source_bar = container(source_pills)
            .width(Length::Fill)
            .padding(Padding::from([10, 16]))
            .style(move |_| container::Style {
                background: Some(Background::Color(surface)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            });

        // 2. Selection Summary & Batch Toolbar
        let total = self.import.candidates.len();
        let selected_count = self.import.candidates.iter().filter(|c| c.selected).count();
        let selected_bytes: u64 = self
            .import
            .candidates
            .iter()
            .filter(|c| c.selected)
            .map(|c| c.file_size)
            .sum();
        let selected_mb = selected_bytes as f64 / (1024.0 * 1024.0);

        let src_label = self
            .import
            .source_dir
            .as_ref()
            .map(|d| d.to_string_lossy().to_string())
            .unwrap_or_else(|| "Select a connected drive, SD card, or folder above".to_string());

        let selection_bar = container(
            row![
                text(src_label).size(12).color(p.text_secondary),
                text("·  Shift+Click range  ·  Ctrl+Click multi-select")
                    .size(11)
                    .color(p.text_muted),
                space::horizontal(),
                text(format!(
                    "{} of {} selected  ·  {:.1} MB",
                    selected_count, total, selected_mb
                ))
                .size(12)
                .color(p.text_primary),
                self.chrome_button("Select All", false, Message::ImportSelectAll),
                self.chrome_button("New Only", false, Message::ImportSelectNewOnly),
                self.chrome_button("None", false, Message::ImportSelectNone),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([8, 16]))
        .style(move |_| container::Style {
            background: Some(Background::Color(surface)),
            border: Border {
                color: border,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        });

        // 3. Review Grid (or empty / scanning state)
        let center_body: Element<'_, Message> = if self.import.scanning {
            container(
                text("Scanning drive / folder for photos…")
                    .size(14)
                    .color(p.text_secondary),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
        } else if self.import.source_dir.is_none() {
            container(
                column![
                    text("Import Photos from Camera or SD Card")
                        .size(20)
                        .color(p.text_primary),
                    text("Pick a connected drive above or choose any source folder. Originals on your SD card are never modified or deleted.")
                        .size(13)
                        .color(p.text_secondary),
                    self.primary_button("Choose Source Folder…", Message::ImportPickSourceDialog),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
        } else if self.import.candidates.is_empty() {
            container(
                text("No supported photos found on this source.")
                    .size(14)
                    .color(p.text_secondary),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
        } else {
            responsive(move |size| self.build_import_grid(size.width)).into()
        };

        // 4. Destination Folder + Create Subfolder + Import CTA Bar
        let effective_dest = self.import.effective_dest();
        let dest_base_short = compact_path_display(&self.import.dest_base);
        let dest_target_short = compact_path_display(&effective_dest);

        let accent = p.accent;
        let accent_text = p.accent_text;
        let can_import = selected_count > 0 && !self.import.importing;
        let import_btn_label = if self.import.importing {
            "Importing…".to_string()
        } else {
            format!(
                "Import {} Photo{}",
                selected_count,
                if selected_count == 1 { "" } else { "s" }
            )
        };

        let mut import_cta = button(
            text(import_btn_label)
                .size(12)
                .wrapping(text::Wrapping::None)
                .color(if can_import { accent_text } else { p.text_muted }),
        )
        .padding(Padding::from([8, 16]))
        .style(move |_, status| {
            let bg = if !can_import {
                Color::from_rgba(1.0, 1.0, 1.0, 0.06)
            } else {
                match status {
                    button::Status::Hovered => Color { a: 0.9, ..accent },
                    _ => accent,
                }
            };
            button::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });
        if can_import {
            import_cta = import_cta.on_press(Message::ImportExecute);
        }

        let controls_row = row![
            text("DESTINATION").size(11).color(p.text_muted),
            text(dest_base_short).size(12).color(p.text_primary),
            self.chrome_button("Choose…", false, Message::ImportPickDestDialog),
            text("Subfolder:").size(12).color(p.text_muted),
            text_input("Optional new folder…", &self.import.new_subfolder)
                .on_input(Message::ImportSubfolderChanged)
                .size(12)
                .padding(Padding::from([6, 10]))
                .width(Length::Fixed(210.0)),
            space::horizontal(),
            import_cta,
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let bottom_row: Element<'_, Message> = if let Some(status) = &self.import.status {
            let surface_el = p.surface_elevated;
            let green = Color::from_rgb8(0x6A, 0xCF, 0x88);
            let mut banner_row = row![
                text("✓").size(13).color(green),
                text(status).size(12).color(p.text_primary),
                space::horizontal(),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if let Some(dir) = &self.import.last_imported_dir {
                let open_btn = button(
                    text("Open Folder →")
                        .size(12)
                        .wrapping(text::Wrapping::None)
                        .color(accent_text),
                )
                .padding(Padding::from([6, 14]))
                .style(move |_, status| {
                    let bg = match status {
                        button::Status::Hovered => Color { a: 0.9, ..accent },
                        _ => accent,
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            radius: 5.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .on_press(Message::ImportOpenDestination(dir.clone()));

                banner_row = banner_row.push(open_btn);
            }

            container(banner_row)
                .width(Length::Fill)
                .padding(Padding::from([8, 12]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(surface_el)),
                    border: Border {
                        color: border,
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                })
                .into()
        } else {
            text(format!("Target:  {}", dest_target_short))
                .size(11)
                .color(p.text_muted)
                .into()
        };

        let dest_col = column![controls_row, bottom_row].spacing(10);

        let dest_bar = container(dest_col)
            .width(Length::Fill)
            .padding(Padding::from([12, 16]))
            .style(move |_| container::Style {
                background: Some(Background::Color(surface)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            });

        column![source_bar, selection_bar, center_body, dest_bar]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn build_import_grid(&self, available_width: f32) -> Element<'_, Message> {
        let p = &self.palette;
        let pad_x = 16.0_f32;
        let gap = 10.0_f32;
        let usable_w = (available_width - pad_x * 2.0 - 12.0).max(200.0);
        let cols = ((usable_w / 190.0).floor() as usize).clamp(2, 8);
        let tile_w = ((usable_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(120.0);
        let thumb_h = (tile_w * 0.72).round().clamp(96.0, 180.0);

        let mut rows_col = column![]
            .spacing(gap)
            .padding(Padding::from([14, pad_x as u16]))
            .width(Length::Fill);

        for chunk_start in (0..self.import.candidates.len()).step_by(cols) {
            let chunk_end = (chunk_start + cols).min(self.import.candidates.len());
            let mut r = row![].spacing(gap).align_y(Alignment::Start);

            for idx in chunk_start..chunk_end {
                let c = &self.import.candidates[idx];
                let border_color = if c.selected {
                    p.accent
                } else if c.already_in_dest {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.06)
                } else {
                    p.border
                };
                let border_w = if c.selected { 2.0 } else { 1.0 };
                let surface_el = p.surface_elevated;

                let img_el: Element<'_, Message> =
                    if let Some(handle) = self.import.thumbnails.get(&c.path) {
                        iced_image(handle.clone())
                            .width(Length::Fixed(tile_w))
                            .height(Length::Fixed(thumb_h))
                            .content_fit(iced::ContentFit::Cover)
                            .into()
                    } else {
                        container(text("…").size(12).color(p.text_muted))
                            .width(Length::Fixed(tile_w))
                            .height(Length::Fixed(thumb_h))
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .into()
                    };

                let status_badge: Element<'_, Message> = if c.selected {
                    text("✓").size(11).color(p.accent).into()
                } else if c.already_in_dest {
                    text("EXISTS").size(9).color(p.text_muted).into()
                } else {
                    text("○").size(11).color(p.text_muted).into()
                };

                let mb = c.file_size as f64 / (1024.0 * 1024.0);
                let footer = container(
                    row![
                        status_badge,
                        text(c.filename.clone()).size(11).color(if c.selected {
                            p.text_primary
                        } else {
                            p.text_muted
                        }),
                        space::horizontal(),
                        text(format!("{:.1}M", mb)).size(10).color(p.text_muted),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fixed(tile_w))
                .padding(Padding::from([5, 7]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(surface_el)),
                    ..Default::default()
                });

                let tile = button(column![img_el, footer])
                    .padding(0)
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(surface_el)),
                        border: Border {
                            color: border_color,
                            width: border_w,
                            radius: 5.0.into(),
                        },
                        ..Default::default()
                    })
                    .on_press(Message::ImportToggleCandidate(idx));

                r = r.push(tile);
            }
            rows_col = rows_col.push(r);
        }

        scrollable(rows_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_top_bar(&self) -> Element<'_, Message> {
        let p = &self.palette;

        let sidebar_btn = self.icon_tool_button(
            IconKind::Sidebar,
            "Folders Sidebar (B)",
            self.app_settings.show_sidebar,
            false,
            Message::ToggleSidebar,
        );
        let grid_btn = self.icon_tool_button(
            IconKind::Grid,
            "Grid View (G)",
            !self.show_settings && !self.import.open && self.view_mode == ViewMode::Grid,
            false,
            Message::SetViewMode(if self.view_mode == ViewMode::Grid {
                ViewMode::Photo
            } else {
                ViewMode::Grid
            }),
        );
        let import_btn = self.icon_tool_button(
            IconKind::Import,
            "Import from Camera / SD Card (I)",
            self.import.open,
            false,
            Message::ToggleImport,
        );

        let center_info: Element<'_, Message> = if let Some(path) = self.files.get(self.current_index)
        {
            let counter = format!("{} / {}", self.current_index + 1, self.files.len());
            let meta = self.library.get(path);

            let surface_el = p.surface_elevated;
            let border = p.border;
            let counter_pill = container(
                text(counter)
                    .size(11)
                    .font(system_fonts().mono)
                    .color(p.text_secondary),
            )
            .padding(Padding::from([3, 9]))
            .style(move |_| container::Style {
                background: Some(Background::Color(surface_el)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            });

            let mut status_row = row![counter_pill].spacing(8).align_y(Alignment::Center);

            match meta.flag {
                CullFlag::Pick => {
                    status_row = status_row.push(toolbar_icon(
                        IconKind::FlagPick,
                        Color::from_rgb8(0x6A, 0xCF, 0x88),
                        14.0,
                    ));
                }
                CullFlag::Reject => {
                    status_row = status_row.push(toolbar_icon(
                        IconKind::FlagReject,
                        Color::from_rgb8(0xE0, 0x6C, 0x75),
                        14.0,
                    ));
                }
                CullFlag::Unflagged => {}
            }

            if meta.rating > 0 {
                let stars = "★".repeat(meta.rating as usize);
                status_row = status_row.push(text(stars).size(11).color(p.accent));
            }

            status_row.into()
        } else {
            text("Omaphotos").size(13).color(p.text_secondary).into()
        };

        let settings_btn = self.icon_tool_button(
            IconKind::Settings,
            "Settings & About (,)",
            self.show_settings,
            false,
            Message::ToggleSettings,
        );

        let right_controls: Element<'_, Message> = if !self.show_settings
            && !self.import.open
            && (self.view_mode == ViewMode::Photo || self.view_mode == ViewMode::Compare)
        {
            let zoom_label = if self.transform.fit_mode {
                "Fit".to_string()
            } else {
                format!("{}%", (self.transform.zoom * 100.0).round() as i32)
            };
            let zoom_msg = if self.transform.fit_mode {
                Message::ZoomActual
            } else {
                Message::ZoomFit
            };

            row![
                self.chrome_button(&zoom_label, !self.transform.fit_mode, zoom_msg),
                self.icon_tool_button(
                    IconKind::CompareTwoUp,
                    "2-Up Side-by-Side Compare (V)",
                    self.view_mode == ViewMode::Compare,
                    false,
                    Message::ToggleTwoUpCompare,
                ),
                self.icon_tool_button(
                    IconKind::Loupe,
                    "1:1 Physical-Pixel Loupe (Z)",
                    self.settings.loupe_enabled,
                    true,
                    Message::ToggleLoupe,
                ),
                self.toolbar_separator(),
                self.icon_tool_button(
                    IconKind::FocusPeaking,
                    "Focus Peaking Overlay (E)",
                    self.settings.focus_peaking,
                    true,
                    Message::ToggleFocusPeaking,
                ),
                self.icon_tool_button(
                    IconKind::Clipping,
                    "Highlight / Shadow Clipping (L)",
                    self.settings.clipping_overlay,
                    true,
                    Message::ToggleClippingOverlay,
                ),
                self.icon_tool_button(
                    IconKind::SplitWipe,
                    "Split-Screen A/B Wipe (W)",
                    self.settings.split_wipe,
                    true,
                    Message::ToggleSplitWipe,
                ),
                self.icon_tool_button(
                    IconKind::BaselineCompare,
                    if self.settings.compare_baseline {
                        "Showing Baseline (C to exit)"
                    } else {
                        "Baseline Compare (C)"
                    },
                    self.settings.compare_baseline,
                    true,
                    Message::ToggleCompare,
                ),
                self.toolbar_separator(),
                self.icon_tool_button(
                    IconKind::Immersion,
                    "Focus Mode — Hide Panels (Tab)",
                    false,
                    false,
                    Message::ToggleImmersion,
                ),
                self.icon_tool_button(
                    IconKind::Fullscreen,
                    "Fullscreen Immersive View (F11 / Shift+F)",
                    self.fullscreen_mode,
                    false,
                    Message::ToggleFullscreen,
                ),
                self.icon_tool_button(
                    IconKind::Filmstrip,
                    "Filmstrip (T)",
                    self.show_filmstrip,
                    false,
                    Message::ToggleFilmstrip,
                ),
                self.icon_tool_button(
                    IconKind::Inspector,
                    "Inspector Panel (R)",
                    self.show_render_lab,
                    false,
                    Message::ToggleRenderLab,
                ),
                settings_btn,
            ]
            .spacing(3)
            .align_y(Alignment::Center)
            .into()
        } else {
            let visible_count = self.filtered_indices().len();
            let count_label = if let Some(scope) = &self.library_scope {
                format!("{}  ·  {} photos", scope.title(), visible_count)
            } else if self.app_settings.include_subfolders {
                format!("{} photos (incl. subfolders)", visible_count)
            } else {
                format!("{} photos", visible_count)
            };
            let mut right_row = row![text(count_label).size(12).color(p.text_secondary)]
                .spacing(6)
                .align_y(Alignment::Center);
            if !self.files.is_empty() && !self.show_settings && !self.import.open {
                right_row = right_row.push(self.icon_tool_button(
                    IconKind::Fullscreen,
                    "Fullscreen Immersive View (F11 / Shift+F)",
                    self.fullscreen_mode,
                    false,
                    Message::ToggleFullscreen,
                ));
            }
            right_row.push(settings_btn).into()
        };

        let bar = row![
            row![sidebar_btn, grid_btn, import_btn]
                .spacing(6)
                .align_y(Alignment::Center),
            space::horizontal(),
            center_info,
            space::horizontal(),
            right_controls,
        ]
        .align_y(Alignment::Center)
        .padding(Padding::from([8, 14]));

        let surface = p.surface;
        let border = p.border;
        container(bar)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(surface)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn view_grid(&self) -> Element<'_, Message> {
        if self.files.is_empty() {
            return self.view_photo_stage();
        }
        let p = &self.palette;
        let surface_el = p.surface_elevated;
        let surface = p.surface;
        let border = p.border;
        let text_primary = p.text_primary;
        let text_muted = p.text_muted;
        let accent = p.accent;
        let accent_text = p.accent_text;

        // Compact Filter dropdown (All / Picks / Rated / Unflagged / Rejected)
        let filter_options: Vec<String> = GridFilter::ALL
            .iter()
            .map(|&f| {
                let count = self
                    .files
                    .iter()
                    .filter(|path| {
                        self.library.get(path).matches_filter(
                            f,
                            self.camera_filter.as_deref(),
                            self.tag_filter.as_deref(),
                            &self.search_query,
                            path,
                        )
                    })
                    .count();
                format!("{} ({})", f.label(), count)
            })
            .collect();

        let selected_filter_idx = GridFilter::ALL
            .iter()
            .position(|&f| f == self.grid_filter)
            .unwrap_or(0);
        let selected_filter_label = filter_options
            .get(selected_filter_idx)
            .cloned()
            .unwrap_or_else(|| "All".to_string());

        let filter_picker = pick_list(
            filter_options.clone(),
            Some(selected_filter_label),
            move |chosen| {
                let idx = filter_options
                    .iter()
                    .position(|s| s == &chosen)
                    .unwrap_or(0);
                Message::SetGridFilter(GridFilter::ALL[idx])
            },
        )
        .text_size(12)
        .padding(Padding::from([5, 10]))
        .style(move |_, status| pick_list::Style {
            text_color: text_primary,
            placeholder_color: text_muted,
            handle_color: text_muted,
            background: Background::Color(match status {
                pick_list::Status::Hovered | pick_list::Status::Opened { .. } => {
                    Color { a: 0.9, ..surface_el }
                }
                _ => surface_el,
            }),
            border: Border {
                color: border,
                width: 1.0,
                radius: 5.0.into(),
            },
        })
        .menu_style(move |_| iced::overlay::menu::Style {
            background: Background::Color(surface_el),
            border: Border {
                color: border,
                width: 1.0,
                radius: 6.0.into(),
            },
            text_color: text_primary,
            selected_text_color: accent_text,
            selected_background: Background::Color(accent),
            shadow: iced::Shadow::default(),
        });

        let sort_options: Vec<String> = GridSort::ALL
            .iter()
            .map(|s| s.label().to_string())
            .collect();
        let selected_sort_label = self.grid_sort.label().to_string();
        let sort_picker = pick_list(sort_options.clone(), Some(selected_sort_label), move |chosen| {
            let idx = sort_options
                .iter()
                .position(|s| s == &chosen)
                .unwrap_or(0);
            Message::SetGridSort(GridSort::ALL[idx])
        })
        .text_size(12)
        .padding(Padding::from([5, 10]))
        .style(move |_, status| pick_list::Style {
            text_color: text_primary,
            placeholder_color: text_muted,
            handle_color: text_muted,
            background: Background::Color(match status {
                pick_list::Status::Hovered | pick_list::Status::Opened { .. } => {
                    Color { a: 0.9, ..surface_el }
                }
                _ => surface_el,
            }),
            border: Border {
                color: border,
                width: 1.0,
                radius: 5.0.into(),
            },
        })
        .menu_style(move |_| iced::overlay::menu::Style {
            background: Background::Color(surface_el),
            border: Border {
                color: border,
                width: 1.0,
                radius: 6.0.into(),
            },
            text_color: text_primary,
            selected_text_color: accent_text,
            selected_background: Background::Color(accent),
            shadow: iced::Shadow::default(),
        });

        let mut left_controls = row![
            text("Filter").size(11).color(p.text_muted),
            filter_picker,
            sort_picker,
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        // Compact Camera dropdown (only shown when > 1 camera exists in the folder)
        let cameras = self.available_cameras();
        if cameras.len() > 1 {
            let mut cam_options = vec!["All Cameras".to_string()];
            cam_options.extend(cameras);
            let selected_cam = self
                .camera_filter
                .clone()
                .unwrap_or_else(|| "All Cameras".to_string());

            let cam_picker = pick_list(cam_options, Some(selected_cam), |chosen| {
                if chosen == "All Cameras" {
                    Message::SetCameraFilter(None)
                } else {
                    Message::SetCameraFilter(Some(chosen))
                }
            })
            .text_size(12)
            .padding(Padding::from([5, 10]))
            .style(move |_, status| pick_list::Style {
                text_color: text_primary,
                placeholder_color: text_muted,
                handle_color: text_muted,
                background: Background::Color(match status {
                    pick_list::Status::Hovered | pick_list::Status::Opened { .. } => {
                        Color { a: 0.9, ..surface_el }
                    }
                    _ => surface_el,
                }),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 5.0.into(),
                },
            })
            .menu_style(move |_| iced::overlay::menu::Style {
                background: Background::Color(surface_el),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                text_color: text_primary,
                selected_text_color: accent_text,
                selected_background: Background::Color(accent),
                shadow: iced::Shadow::default(),
            });

            left_controls = left_controls.push(cam_picker);
        }

        // Compact Tag dropdown (shown whenever photos in this folder have tags)
        let folder_tags = self.available_folder_tags();
        if !folder_tags.is_empty() {
            let mut tag_options = vec!["All Tags".to_string()];
            tag_options.extend(folder_tags);
            let selected_tag = self
                .tag_filter
                .clone()
                .unwrap_or_else(|| "All Tags".to_string());

            let tag_picker = pick_list(tag_options, Some(selected_tag), |chosen| {
                if chosen == "All Tags" {
                    Message::SetTagFilter(None)
                } else {
                    Message::SetTagFilter(Some(chosen))
                }
            })
            .text_size(12)
            .padding(Padding::from([5, 10]))
            .style(move |_, status| pick_list::Style {
                text_color: text_primary,
                placeholder_color: text_muted,
                handle_color: text_muted,
                background: Background::Color(match status {
                    pick_list::Status::Hovered | pick_list::Status::Opened { .. } => {
                        Color { a: 0.9, ..surface_el }
                    }
                    _ => surface_el,
                }),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 5.0.into(),
                },
            })
            .menu_style(move |_| iced::overlay::menu::Style {
                background: Background::Color(surface_el),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                text_color: text_primary,
                selected_text_color: accent_text,
                selected_background: Background::Color(accent),
                shadow: iced::Shadow::default(),
            });

            left_controls = left_controls.push(tag_picker);
        }

        // Compact Search toggle / input (/)
        if self.editing_search || !self.search_query.is_empty() {
            left_controls = left_controls.push(
                text_input("Search filename, tag, camera…", &self.search_query)
                    .id(self.search_input_id.clone())
                    .on_input(Message::SearchQueryChanged)
                    .on_submit(Message::StopSearch)
                    .size(12)
                    .padding(Padding::from([5, 8]))
                    .width(Length::Fixed(185.0)),
            );
        } else {
            left_controls =
                left_controls.push(self.chrome_button("Search (/)", false, Message::StartSearch));
        }

        if self.grid_filter != GridFilter::All
            || self.camera_filter.is_some()
            || self.tag_filter.is_some()
            || !self.search_query.is_empty()
        {
            left_controls =
                left_controls.push(self.chrome_button("Reset", false, Message::ResetGridFilters));
        }

        // Picks / Rejects workflow actions (only appear when Picks or Rejects exist)
        let picks_count = self
            .files
            .iter()
            .filter(|path| self.library.get(path).flag == CullFlag::Pick)
            .count();
        let rejects_count = self
            .files
            .iter()
            .filter(|path| self.library.get(path).flag == CullFlag::Reject)
            .count();

        let mut right_grid_controls = row![].spacing(10).align_y(Alignment::Center);
        if picks_count > 0 || rejects_count > 0 {
            let mut action_options: Vec<String> = Vec::new();
            if picks_count > 0 {
                action_options.push(format!("Export Picks ({})…", picks_count));
            }
            if rejects_count > 0 {
                action_options.push(format!("Trash Rejects ({})…", rejects_count));
            }

            let actions_menu = pick_list(action_options, None::<String>, |chosen| {
                if chosen.starts_with("Export Picks") {
                    Message::ExportPicksDialog
                } else {
                    Message::RequestTrashRejects
                }
            })
            .placeholder("Actions")
            .text_size(12)
            .padding(Padding::from([5, 10]))
            .style(move |_, status| pick_list::Style {
                text_color: text_primary,
                placeholder_color: text_primary,
                handle_color: text_muted,
                background: Background::Color(match status {
                    pick_list::Status::Hovered | pick_list::Status::Opened { .. } => {
                        Color { a: 0.9, ..surface_el }
                    }
                    _ => surface_el,
                }),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 5.0.into(),
                },
            })
            .menu_style(move |_| iced::overlay::menu::Style {
                background: Background::Color(surface_el),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                text_color: text_primary,
                selected_text_color: accent_text,
                selected_background: Background::Color(accent),
                shadow: iced::Shadow::default(),
            });

            right_grid_controls = right_grid_controls.push(actions_menu);
        }

        let view_opts_active =
            self.show_grid_view_options || self.app_settings.grid_view.footer_height() > 0.0;
        right_grid_controls = right_grid_controls.push(self.chrome_button(
            "View Options",
            view_opts_active,
            Message::ToggleGridViewOptionsBar,
        ));

        // Dedicated, uncrowded Thumbnail Size slider on the right
        let size_control = row![
            text("Size").size(11).color(p.text_muted),
            slider(
                110.0..=360.0_f32,
                self.grid_thumb_size,
                Message::SetGridThumbSize
            )
            .step(5.0_f32)
            .width(Length::Fixed(120.0)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        right_grid_controls = right_grid_controls.push(size_control);

        let filter_row = row![left_controls, space::horizontal(), right_grid_controls]
            .spacing(12)
            .align_y(Alignment::Center);

        let filter_bar = container(filter_row)
            .width(Length::Fill)
            .padding(Padding::from([8, 16]))
            .style(move |_| container::Style {
                background: Some(Background::Color(surface)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            });

        let visible = self.filtered_indices();
        if visible.is_empty() {
            let empty = container(
                column![
                    text("No photos match this filter.")
                        .size(15)
                        .color(p.text_secondary),
                    self.chrome_button(
                        "Show All Photos",
                        false,
                        Message::SetGridFilter(GridFilter::All)
                    ),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);

            let mut empty_col = column![filter_bar]
                .width(Length::Fill)
                .height(Length::Fill);
            if self.show_grid_view_options {
                empty_col = empty_col.push(self.view_grid_options_bar());
            }
            let empty_area = right_click_layer(
                empty.into(),
                Message::GridRightClickPos,
                Message::GridBackgroundRightClicked,
            );
            return empty_col.push(empty_area).into();
        }

        let grid_body = responsive(move |size| self.build_justified_grid(size.width));
        let grid_area = right_click_layer(
            grid_body.into(),
            Message::GridRightClickPos,
            Message::GridBackgroundRightClicked,
        );

        let mut header_bars = column![filter_bar].width(Length::Fill);

        if self.show_grid_view_options {
            header_bars = header_bars.push(self.view_grid_options_bar());
        }

        if self.confirm_trash_rejects {
            let warn_bg = Color::from_rgba(0.88, 0.42, 0.46, 0.16);
            let warn_border = Color::from_rgba(0.88, 0.42, 0.46, 0.55);
            let confirm_bar = container(
                row![
                    text(format!(
                        "Move {} rejected photo{} (and any .xmp sidecars) to OS Trash?",
                        rejects_count,
                        if rejects_count == 1 { "" } else { "s" }
                    ))
                    .size(12)
                    .color(p.text_primary),
                    space::horizontal(),
                    self.chrome_button("Cancel", false, Message::CancelTrashRejects),
                    self.chrome_button("Move to Trash", true, Message::ConfirmTrashRejects),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 16]))
            .style(move |_| container::Style {
                background: Some(Background::Color(warn_bg)),
                border: Border {
                    color: warn_border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            });
            header_bars = header_bars.push(confirm_bar);
        }

        if let Some(notice) = &self.action_notice {
            let green = Color::from_rgb8(0x6A, 0xCF, 0x88);
            let notice_bar = container(
                row![
                    text("✓").size(12).color(green),
                    text(notice).size(12).color(p.text_primary),
                    space::horizontal(),
                    self.chrome_button("Dismiss", false, Message::ClearActionNotice),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([7, 16]))
            .style(move |_| container::Style {
                background: Some(Background::Color(surface_el)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            });
            header_bars = header_bars.push(notice_bar);
        }

        if !self.grid_selected.is_empty() {
            header_bars = header_bars.push(self.view_grid_batch_bar());
        }

        column![header_bars, grid_area]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_grid_context_menu(
        &self,
        menu: GridContextMenu,
        viewport: Size,
    ) -> Element<'_, Message> {
        const MENU_W: f32 = 224.0;
        let p = &self.palette;
        let gv = self.app_settings.grid_view;
        let text_primary = p.text_primary;
        let text_muted = p.text_muted;
        let accent = p.accent;
        let border = p.border;
        let hover_bg = Color::from_rgba(1.0, 1.0, 1.0, 0.08);
        let green = Color::from_rgb8(0x6A, 0xCF, 0x88);
        let red = Color::from_rgb8(0xE0, 0x6C, 0x75);

        let menu_row_style = move |_theme: &Theme, status: button::Status| {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => Some(Background::Color(hover_bg)),
                _ => None,
            };
            button::Style {
                background: bg,
                text_color: text_primary,
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 5.0.into(),
                },
                ..Default::default()
            }
        };

        let menu_action = |label: &'static str, shortcut: Option<&'static str>, msg: Message| {
            let mut r = row![
                container(text("")).width(Length::Fixed(14.0)),
                text(label)
                    .size(12)
                    .color(text_primary)
                    .wrapping(text::Wrapping::None),
                space::horizontal(),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            if let Some(sc) = shortcut {
                r = r.push(
                    text(sc)
                        .size(10)
                        .font(system_fonts().mono)
                        .color(text_muted)
                        .wrapping(text::Wrapping::None),
                );
            }
            button(r)
                .width(Length::Fill)
                .padding(Padding::from([5, 8]))
                .style(menu_row_style)
                .on_press(msg)
        };

        let menu_toggle =
            |label: &'static str, checked: bool, shortcut: Option<&'static str>, msg: Message| {
                let mark = if checked { "✓" } else { "" };
                let mut r = row![
                    container(text(mark).size(11).color(accent))
                        .width(Length::Fixed(14.0))
                        .align_x(Alignment::Center),
                    text(label)
                        .size(12)
                        .color(text_primary)
                        .wrapping(text::Wrapping::None),
                    space::horizontal(),
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                if let Some(sc) = shortcut {
                    r = r.push(
                        text(sc)
                            .size(10)
                            .font(system_fonts().mono)
                            .color(text_muted)
                            .wrapping(text::Wrapping::None),
                    );
                }
                button(r)
                    .width(Length::Fill)
                    .padding(Padding::from([5, 8]))
                    .style(menu_row_style)
                    .on_press(msg)
            };

        let menu_divider = || {
            container(
                container(text(""))
                    .width(Length::Fill)
                    .height(Length::Fixed(1.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(border)),
                        ..Default::default()
                    }),
            )
            .width(Length::Fill)
            .padding(Padding::from([4, 4]))
        };

        let mut items_col = column![].spacing(2);
        let mut est_h = 12.0_f32;

        if let Some(idx) = menu.target.filter(|&i| i < self.files.len()) {
            let path = &self.files[idx];
            let meta = self.library.get(path);
            let batch_mode = self.grid_selected.len() > 1 && self.grid_selected.contains(&idx);

            let header_label = if batch_mode {
                format!("{} selected photos", self.grid_selected.len())
            } else {
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Photo");
                truncate_middle(fname, 28)
            };
            items_col = items_col.push(
                container(
                    text(header_label)
                        .size(11)
                        .color(text_muted)
                        .wrapping(text::Wrapping::None),
                )
                .width(Length::Fill)
                .padding(Padding::from([2, 8])),
            );
            est_h += 22.0;

            if !batch_mode {
                items_col = items_col.push(menu_action(
                    "Open Photo",
                    Some("Enter"),
                    Message::ContextMenuOpenPhoto(idx),
                ));
                est_h += 28.0;
            }

            let pick_active = !batch_mode && meta.flag == CullFlag::Pick;
            let reject_active = !batch_mode && meta.flag == CullFlag::Reject;
            let cull_btn_style = move |active_tint: Option<Color>| {
                move |_theme: &Theme, status: button::Status| {
                    let bg = match (active_tint, status) {
                        (Some(tint), button::Status::Hovered | button::Status::Pressed) => {
                            Color { a: 0.28, ..tint }
                        }
                        (Some(tint), _) => Color { a: 0.18, ..tint },
                        (None, button::Status::Hovered | button::Status::Pressed) => hover_bg,
                        (None, _) => Color::from_rgba(1.0, 1.0, 1.0, 0.03),
                    };
                    let b_col = active_tint
                        .map(|t| Color { a: 0.50, ..t })
                        .unwrap_or(border);
                    button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: text_primary,
                        border: Border {
                            color: b_col,
                            width: 1.0,
                            radius: 5.0.into(),
                        },
                        ..Default::default()
                    }
                }
            };

            let cull_row = container(
                row![
                    button(
                        row![
                            toolbar_icon(IconKind::FlagPick, green, 11.0),
                            text("Pick").size(11).color(text_primary),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center)
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([4, 6]))
                    .style(cull_btn_style(pick_active.then_some(green)))
                    .on_press(Message::ContextMenuSetFlag(idx, CullFlag::Pick)),
                    button(
                        row![
                            toolbar_icon(IconKind::FlagReject, red, 11.0),
                            text("Reject").size(11).color(text_primary),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center)
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([4, 6]))
                    .style(cull_btn_style(reject_active.then_some(red)))
                    .on_press(Message::ContextMenuSetFlag(idx, CullFlag::Reject)),
                    button(
                        container(text("Clear").size(11).color(p.text_secondary))
                            .width(Length::Fill)
                            .align_x(Alignment::Center)
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([4, 6]))
                    .style(cull_btn_style(None))
                    .on_press(Message::ContextMenuSetFlag(idx, CullFlag::Unflagged)),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([3, 4]));
            items_col = items_col.push(cull_row);
            est_h += 32.0;

            let dim_star = Color { a: 0.28, ..text_muted };
            let mut rating_row = row![
                text("Rating").size(11).color(p.text_secondary),
                space::horizontal(),
                button(text("×").size(12).color(text_muted))
                    .padding(Padding::from([1, 4]))
                    .style(menu_row_style)
                    .on_press(Message::ContextMenuSetRating(idx, 0)),
            ]
            .spacing(2)
            .align_y(Alignment::Center);
            for s in 1..=5_u8 {
                let star_color = if !batch_mode && s <= meta.rating {
                    accent
                } else {
                    dim_star
                };
                rating_row = rating_row.push(
                    button(text("★").size(12).color(star_color))
                        .padding(Padding::from([1, 3]))
                        .style(menu_row_style)
                        .on_press(Message::ContextMenuSetRating(idx, s)),
                );
            }
            items_col = items_col.push(
                container(rating_row)
                    .width(Length::Fill)
                    .padding(Padding::from([3, 8])),
            );
            est_h += 28.0;

            items_col = items_col.push(menu_divider());
            est_h += 11.0;
        }

        items_col = items_col.push(
            container(text("GRID VIEW INFO").size(10).color(text_muted))
                .width(Length::Fill)
                .padding(Padding::from([3, 8])),
        );
        est_h += 21.0;

        items_col = items_col
            .push(menu_toggle(
                "Show File Info",
                gv.show_info,
                Some("M"),
                Message::SetGridShowInfo(!gv.show_info),
            ))
            .push(menu_toggle(
                "Filename",
                gv.show_info && gv.show_filename,
                None,
                Message::ToggleGridInfoField(GridInfoField::Filename),
            ))
            .push(menu_toggle(
                "Flag",
                gv.show_info && gv.show_flag,
                None,
                Message::ToggleGridInfoField(GridInfoField::Flag),
            ))
            .push(menu_toggle(
                "Rating",
                gv.show_info && gv.show_rating,
                None,
                Message::ToggleGridInfoField(GridInfoField::Rating),
            ))
            .push(menu_toggle(
                "Dimensions",
                gv.show_info && gv.show_dimensions,
                None,
                Message::ToggleGridInfoField(GridInfoField::Dimensions),
            ))
            .push(menu_toggle(
                "Camera",
                gv.show_info && gv.show_camera,
                None,
                Message::ToggleGridInfoField(GridInfoField::Camera),
            ))
            .push(menu_toggle(
                "Date Taken",
                gv.show_info && gv.show_date,
                None,
                Message::ToggleGridInfoField(GridInfoField::Date),
            ))
            .push(menu_divider())
            .push(menu_action(
                if self.show_grid_view_options {
                    "Hide View Options Bar"
                } else {
                    "View Options Bar…"
                },
                Some("Ctrl+J"),
                Message::ContextMenuToggleOptionsBar,
            ));
        est_h += 7.0 * 28.0 + 11.0 + 28.0;

        if !self.grid_selected.is_empty() {
            items_col = items_col.push(menu_action(
                "Clear Selection",
                Some("Esc"),
                Message::ContextMenuClearSelection,
            ));
            est_h += 28.0;
        } else if !self.files.is_empty() {
            items_col = items_col.push(menu_action(
                "Select All Visible",
                None,
                Message::ContextMenuSelectAll,
            ));
            est_h += 28.0;
        }

        let surface_el = p.surface_elevated;
        let menu_card = container(items_col)
            .width(Length::Fixed(MENU_W))
            .padding(Padding::from([6, 6]))
            .style(move |_| container::Style {
                background: Some(Background::Color(surface_el)),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 18.0,
                },
                ..Default::default()
            });

        let menu_interactive = mouse_area(menu_card)
            .on_press(Message::ContextMenuNoOp)
            .on_right_press(Message::ContextMenuNoOp)
            .on_scroll(|_| Message::ContextMenuNoOp)
            .interaction(mouse::Interaction::Idle);

        let clamped = clamp_context_menu_pos(menu.position, MENU_W, est_h, viewport);

        container(menu_interactive)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: clamped.y,
                left: clamped.x,
                right: 0.0,
                bottom: 0.0,
            })
            .into()
    }

    fn view_grid_options_bar(&self) -> Element<'_, Message> {
        let p = &self.palette;
        let gv = self.app_settings.grid_view;

        let chips = row![
            self.chrome_button(
                "Filename",
                gv.show_info && gv.show_filename,
                Message::ToggleGridInfoField(GridInfoField::Filename),
            ),
            self.chrome_button(
                "Flag",
                gv.show_info && gv.show_flag,
                Message::ToggleGridInfoField(GridInfoField::Flag),
            ),
            self.chrome_button(
                "Rating",
                gv.show_info && gv.show_rating,
                Message::ToggleGridInfoField(GridInfoField::Rating),
            ),
            self.chrome_button(
                "Dimensions",
                gv.show_info && gv.show_dimensions,
                Message::ToggleGridInfoField(GridInfoField::Dimensions),
            ),
            self.chrome_button(
                "Camera",
                gv.show_info && gv.show_camera,
                Message::ToggleGridInfoField(GridInfoField::Camera),
            ),
            self.chrome_button(
                "Date",
                gv.show_info && gv.show_date,
                Message::ToggleGridInfoField(GridInfoField::Date),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .wrap();

        let bar_row = row![
            text("Grid Info").size(12).color(p.text_secondary),
            toggler(gv.show_info).on_toggle(Message::SetGridShowInfo),
            chips,
            space::horizontal(),
            text("M toggle · Ctrl+J options")
                .size(11)
                .color(p.text_muted),
            self.chrome_button("Done", false, Message::ToggleGridViewOptionsBar),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let bg = p.surface_elevated;
        let border = p.border;
        container(bar_row)
            .width(Length::Fill)
            .padding(Padding::from([7, 16]))
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn view_grid_batch_bar(&self) -> Element<'_, Message> {
        let p = &self.palette;
        let count = self.grid_selected.len();

        let top_row = row![
            text(format!(
                "{} photo{} selected",
                count,
                if count == 1 { "" } else { "s" }
            ))
            .size(12)
            .color(p.accent),
            self.chrome_button("Select All", false, Message::GridSelectAllVisible),
            self.chrome_button("Pick", false, Message::BatchSetCullFlag(CullFlag::Pick)),
            self.chrome_button("Reject", false, Message::BatchSetCullFlag(CullFlag::Reject)),
            if count >= 2 {
                self.chrome_button("Compare 2-Up (V)", false, Message::ToggleTwoUpCompare)
            } else {
                text("").into()
            },
            if self.editing_batch_tags {
                self.chrome_button("Done Tagging (Esc)", true, Message::StopBatchTagging)
            } else {
                self.chrome_button("+ Tag Selected (A)", true, Message::StartBatchTagging)
            },
            if self.copied_edits.is_some() {
                self.chrome_button("Paste Edits", false, Message::PastePhotoEdits)
            } else {
                text("").into()
            },
            space::horizontal(),
            if let Some(status) = &self.batch_tag_status {
                text(status).size(12).color(Color::from_rgb8(0x6A, 0xCF, 0x88))
            } else {
                text("Shift+Click range · Ctrl+Click toggle")
                    .size(11)
                    .color(p.text_muted)
            },
            self.chrome_button("Clear (Esc)", false, Message::GridClearSelection),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let mut col = column![top_row].spacing(8);

        if self.editing_batch_tags {
            let input_row = row![
                text_input(
                    "Comma-separated tags for selected photos (e.g. clouds, sunset, street)…",
                    &self.batch_tag_input
                )
                .id(self.batch_tag_input_id.clone())
                .on_input(Message::BatchTagInputChanged)
                .on_submit(Message::ApplyBatchTags)
                .size(12)
                .padding(Padding::from([6, 10]))
                .width(Length::Fill),
                self.primary_button("Apply Tags", Message::ApplyBatchTags),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            col = col.push(input_row);

            let active_token = self
                .batch_tag_input
                .rsplit(',')
                .next()
                .unwrap_or("")
                .trim();

            if !active_token.is_empty() {
                if let Some(canon) = self.library.canonicalize_tag(active_token) {
                    if canon != active_token {
                        col = col.push(
                            text(format!("Matches existing tag \"{}\"", canon))
                                .size(11)
                                .color(p.accent),
                        );
                    }
                }
            }

            let suggestions = self.library.suggest_tags(active_token, &[]);
            if !suggestions.is_empty() {
                let mut sug_row = row![
                    text(if active_token.is_empty() {
                        "Previously used:"
                    } else {
                        "Suggestions:"
                    })
                    .size(11)
                    .color(p.text_muted)
                ]
                .spacing(6)
                .align_y(Alignment::Center);

                let accent = p.accent;
                let surface_el = p.surface_elevated;
                let fg = p.text_secondary;
                for (sug_tag, uses) in suggestions {
                    let btn = button(
                        text(format!("+ {} ({})", sug_tag, uses))
                            .size(11)
                            .color(fg),
                    )
                    .padding(Padding::from([3, 8]))
                    .style(move |_, status| {
                        let bg = match status {
                            button::Status::Hovered => Color { a: 0.22, ..accent },
                            _ => surface_el,
                        };
                        button::Style {
                            background: Some(Background::Color(bg)),
                            border: Border {
                                color: Color { a: 0.35, ..accent },
                                width: 1.0,
                                radius: 10.0.into(),
                            },
                            ..Default::default()
                        }
                    })
                    .on_press(Message::ApplyBatchTagSuggestion(sug_tag));
                    sug_row = sug_row.push(btn);
                }
                col = col.push(sug_row.wrap());
            }
        }

        let bg = p.surface_elevated;
        let border = p.border;
        container(col)
            .width(Length::Fill)
            .padding(Padding::from([8, 16]))
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn build_justified_grid(&self, available_width: f32) -> Element<'_, Message> {
        let visible = self.filtered_indices();
        let pad_x = 16.0_f32;
        let scrollbar_reserve = 10.0_f32;
        let target_row_width = (available_width - pad_x * 2.0 - scrollbar_reserve).max(260.0);
        let target_row_h = self.grid_thumb_size;
        let gap = 10.0_f32;

        let mut rows_col = column![]
            .spacing(gap)
            .padding(Padding::from([16, pad_x as u16]))
            .width(Length::Fill);
        let mut current_row: Vec<(usize, f32)> = Vec::new();
        let mut aspect_sum = 0.0_f32;

        let flush_row = |items: &[(usize, f32)], is_last: bool| -> Element<'_, Message> {
            let total_gaps = gap * (items.len().saturating_sub(1) as f32);
            let avail_w = (target_row_width - total_gaps).max(160.0);
            let sum_ar: f32 = items.iter().map(|(_, ar)| *ar).sum();
            let row_h = if is_last && (sum_ar * target_row_h) < avail_w * 0.85 {
                target_row_h
            } else {
                (avail_w / sum_ar.max(0.5)).clamp(target_row_h * 0.65, target_row_h * 1.45)
            };

            let mut r = row![].spacing(gap).align_y(Alignment::Center);
            let mut used_w = 0.0_f32;
            for (i, &(idx, ar)) in items.iter().enumerate() {
                let tile_w = if !is_last && i + 1 == items.len() {
                    (avail_w - used_w).max(60.0)
                } else {
                    (row_h * ar).round().max(60.0)
                };
                used_w += tile_w;
                r = r.push(self.view_grid_tile(idx, tile_w, row_h));
            }
            r.into()
        };

        let use_date_headers = if self.grid_sort.is_date_sort() {
            let mut distinct_days: HashSet<Option<String>> = HashSet::new();
            for &idx in &visible {
                let d = date_day_key(self.library.get(&self.files[idx]).date_taken.as_deref());
                distinct_days.insert(d);
                if distinct_days.len() >= 2 {
                    break;
                }
            }
            distinct_days.len() >= 2
        } else {
            false
        };

        if use_date_headers {
            // Group contiguous runs sharing the same calendar day
            let mut groups: Vec<(Option<String>, Vec<usize>)> = Vec::new();
            for idx in visible {
                let day = date_day_key(self.library.get(&self.files[idx]).date_taken.as_deref());
                if let Some((last_day, list)) = groups.last_mut() {
                    if *last_day == day {
                        list.push(idx);
                        continue;
                    }
                }
                groups.push((day, vec![idx]));
            }

            let p = &self.palette;
            let border = p.border;
            for (g_idx, (day_opt, indices)) in groups.into_iter().enumerate() {
                let heading = day_opt
                    .as_deref()
                    .map(format_day_label)
                    .unwrap_or_else(|| "Unknown Date".to_string());
                let count_txt = if indices.len() == 1 {
                    "1 photo".to_string()
                } else {
                    format!("{} photos", indices.len())
                };

                let hairline = container(text(""))
                    .width(Length::Fill)
                    .height(Length::Fixed(1.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(border)),
                        ..Default::default()
                    });

                let header = container(
                    row![
                        text(heading).size(13).color(p.text_primary),
                        text("·").size(12).color(p.text_muted),
                        text(count_txt).size(11).color(p.text_muted),
                        space::horizontal().width(Length::Fixed(8.0)),
                        hairline,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding(Padding {
                    top: if g_idx == 0 { 0.0 } else { 12.0 },
                    right: 0.0,
                    bottom: 2.0,
                    left: 0.0,
                });

                rows_col = rows_col.push(header);

                for idx in indices {
                    let path = &self.files[idx];
                    let ar = self.library.get(path).aspect_ratio();
                    current_row.push((idx, ar));
                    aspect_sum += ar;

                    let projected_w = aspect_sum * target_row_h
                        + gap * (current_row.len().saturating_sub(1) as f32);
                    if projected_w >= target_row_width {
                        rows_col = rows_col.push(flush_row(&current_row, false));
                        current_row.clear();
                        aspect_sum = 0.0;
                    }
                }
                if !current_row.is_empty() {
                    rows_col = rows_col.push(flush_row(&current_row, true));
                    current_row.clear();
                    aspect_sum = 0.0;
                }
            }
        } else {
            for idx in visible {
                let path = &self.files[idx];
                let ar = self.library.get(path).aspect_ratio();
                current_row.push((idx, ar));
                aspect_sum += ar;

                let projected_w =
                    aspect_sum * target_row_h + gap * (current_row.len().saturating_sub(1) as f32);
                if projected_w >= target_row_width {
                    rows_col = rows_col.push(flush_row(&current_row, false));
                    current_row.clear();
                    aspect_sum = 0.0;
                }
            }
            if !current_row.is_empty() {
                rows_col = rows_col.push(flush_row(&current_row, true));
            }
        }

        scrollable(rows_col)
            .id(self.grid_scroll_id.clone())
            .on_scroll(|vp| Message::GridScrolled(vp.absolute_offset().y))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_grid_tile(&self, idx: usize, width: f32, height: f32) -> Element<'_, Message> {
        let p = &self.palette;
        let path = &self.files[idx];
        let meta = self.library.get(path);
        let is_multi_selected = self.grid_selected.contains(&idx);
        let is_selected = is_multi_selected || (self.grid_selected.is_empty() && idx == self.current_index);

        let border_color = if is_multi_selected {
            p.accent
        } else if is_selected {
            Color { a: 0.65, ..p.accent }
        } else if meta.flag == CullFlag::Pick {
            Color::from_rgba(0.42, 0.81, 0.53, 0.75)
        } else if meta.flag == CullFlag::Reject {
            Color::from_rgba(0.88, 0.42, 0.46, 0.55)
        } else {
            p.border
        };
        let border_w = if is_multi_selected {
            3.0
        } else if is_selected || meta.flag != CullFlag::Unflagged {
            2.0
        } else {
            1.0
        };

        let img_el: Element<'_, Message> = if let Some(handle) = self.thumbnails.get(path) {
            iced_image(handle.clone())
                .width(Length::Fixed(width))
                .height(Length::Fixed(height))
                .content_fit(iced::ContentFit::Cover)
                .into()
        } else {
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("…")
                .to_string();
            container(text(fname).size(11).color(p.text_muted))
                .width(Length::Fixed(width))
                .height(Length::Fixed(height))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .into()
        };

        let gv = self.app_settings.grid_view;
        let show_primary = gv.show_primary_row();
        let show_secondary = gv.show_secondary_row();
        let footer_h = gv.footer_height();
        let total_h = height + footer_h;

        let pill_flag = if show_primary && gv.show_flag {
            CullFlag::Unflagged
        } else {
            meta.flag
        };
        let pill_rating = if show_primary && gv.show_rating {
            0
        } else {
            meta.rating
        };

        let is_edited = !meta.edits.is_default();
        let img_layer: Element<'_, Message> = if is_multi_selected
            || pill_flag != CullFlag::Unflagged
            || pill_rating > 0
            || !meta.tags.is_empty()
            || is_edited
        {
            let mut badge_row = row![].spacing(6).align_y(Alignment::Center);
            if is_multi_selected {
                badge_row = badge_row.push(text("✓").size(10).color(p.accent));
            }
            match pill_flag {
                CullFlag::Pick => {
                    badge_row = badge_row.push(toolbar_icon(
                        IconKind::FlagPick,
                        Color::from_rgb8(0x6A, 0xCF, 0x88),
                        13.0,
                    ));
                }
                CullFlag::Reject => {
                    badge_row = badge_row.push(toolbar_icon(
                        IconKind::FlagReject,
                        Color::from_rgb8(0xE0, 0x6C, 0x75),
                        13.0,
                    ));
                }
                CullFlag::Unflagged => {}
            }
            if is_edited {
                badge_row = badge_row.push(toolbar_icon(IconKind::EditedBadge, p.accent, 13.0));
            }
            if pill_rating > 0 {
                badge_row = badge_row.push(
                    text("★".repeat(pill_rating as usize))
                        .size(10)
                        .color(p.accent),
                );
            }
            if !meta.tags.is_empty() {
                badge_row = badge_row.push(
                    text(format!("#{}", meta.tags.len()))
                        .size(10)
                        .color(p.text_secondary),
                );
            }
            let badge_bg = Color::from_rgba(0.06, 0.06, 0.08, 0.80);
            let badge_border = Color::from_rgba(1.0, 1.0, 1.0, 0.14);
            let badge_pill = container(badge_row)
                .padding(Padding::from([3, 7]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(badge_bg)),
                    border: Border {
                        color: badge_border,
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                });
            let badge_overlay = container(badge_pill)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding::from([6, 6]))
                .align_x(iced::alignment::Horizontal::Left)
                .align_y(iced::alignment::Vertical::Bottom);
            stack![img_el, badge_overlay]
                .width(Length::Fixed(width))
                .height(Length::Fixed(height))
                .clip(true)
                .into()
        } else {
            img_el
        };

        let tile_content: Element<'_, Message> = if footer_h > 0.0 {
            let mut footer_col = column![].spacing(2);

            if show_primary {
                let show_dim_stars = !gv.show_filename || width >= 170.0;
                let mut right_reserved_px = 0.0_f32;
                if gv.show_flag && meta.flag != CullFlag::Unflagged {
                    right_reserved_px += 16.0;
                }
                if gv.show_rating {
                    if show_dim_stars {
                        right_reserved_px += 44.0;
                    } else if meta.rating > 0 {
                        right_reserved_px += meta.rating as f32 * 9.0 + 4.0;
                    }
                }

                let mut primary_row = row![].spacing(4).align_y(Alignment::Center);
                if gv.show_filename {
                    let fname = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("…");
                    let max_chars = (((width - 14.0 - right_reserved_px).max(30.0) / 6.6).floor()
                        as usize)
                        .max(6);
                    primary_row = primary_row.push(
                        text(truncate_middle(fname, max_chars))
                            .size(11)
                            .color(p.text_primary)
                            .wrapping(text::Wrapping::None),
                    );
                }
                primary_row = primary_row.push(space::horizontal());
                if gv.show_flag {
                    match meta.flag {
                        CullFlag::Pick => {
                            primary_row = primary_row.push(toolbar_icon(
                                IconKind::FlagPick,
                                Color::from_rgb8(0x6A, 0xCF, 0x88),
                                12.0,
                            ));
                        }
                        CullFlag::Reject => {
                            primary_row = primary_row.push(toolbar_icon(
                                IconKind::FlagReject,
                                Color::from_rgb8(0xE0, 0x6C, 0x75),
                                12.0,
                            ));
                        }
                        CullFlag::Unflagged => {}
                    }
                }
                if gv.show_rating {
                    let dim_star = Color { a: 0.18, ..p.text_muted };
                    if show_dim_stars {
                        let mut stars_row = row![].spacing(0).align_y(Alignment::Center);
                        if meta.rating > 0 {
                            stars_row = stars_row.push(
                                text("★".repeat(meta.rating as usize))
                                    .size(10)
                                    .color(p.accent)
                                    .wrapping(text::Wrapping::None),
                            );
                        }
                        if meta.rating < 5 {
                            stars_row = stars_row.push(
                                text("★".repeat((5 - meta.rating) as usize))
                                    .size(10)
                                    .color(dim_star)
                                    .wrapping(text::Wrapping::None),
                            );
                        }
                        primary_row = primary_row.push(stars_row);
                    } else if meta.rating > 0 {
                        primary_row = primary_row.push(
                            text("★".repeat(meta.rating as usize))
                                .size(10)
                                .color(p.accent)
                                .wrapping(text::Wrapping::None),
                        );
                    }
                }
                footer_col = footer_col.push(
                    container(primary_row)
                        .width(Length::Fill)
                        .height(Length::Fixed(16.0))
                        .align_y(Alignment::Center),
                );
            }

            if show_secondary {
                let mut parts: Vec<String> = Vec::new();
                if gv.show_dimensions && meta.width > 0 && meta.height > 0 {
                    parts.push(format!("{}×{}", meta.width, meta.height));
                }
                if gv.show_camera
                    && let Some(cam) = meta.camera.as_deref()
                {
                    let trimmed = cam.trim();
                    if !trimmed.is_empty() {
                        parts.push(trimmed.to_string());
                    }
                }
                if gv.show_date
                    && let Some(date) = meta.date_taken.as_deref().and_then(format_compact_grid_date)
                {
                    parts.push(date);
                }
                let sec_inner: Element<'_, Message> = if parts.is_empty() {
                    space::horizontal().into()
                } else {
                    let joined = parts.join(" · ");
                    let max_chars = (((width - 14.0).max(30.0) / 5.8).floor() as usize).max(6);
                    text(truncate_end(&joined, max_chars))
                        .size(10)
                        .color(p.text_muted)
                        .wrapping(text::Wrapping::None)
                        .into()
                };
                footer_col = footer_col.push(
                    container(sec_inner)
                        .width(Length::Fill)
                        .height(Length::Fixed(14.0))
                        .align_y(Alignment::Center),
                );
            }

            let footer_bg = p.surface;
            let footer_el = container(footer_col)
                .width(Length::Fixed(width))
                .height(Length::Fixed(footer_h))
                .padding(Padding::from([4, 7]))
                .clip(true)
                .style(move |_| container::Style {
                    background: Some(Background::Color(footer_bg)),
                    ..Default::default()
                });

            column![img_layer, footer_el]
                .width(Length::Fixed(width))
                .height(Length::Fixed(total_h))
                .into()
        } else {
            img_layer
        };

        let surface_el = p.surface_elevated;
        let tile_btn = button(tile_content)
            .width(Length::Fixed(width))
            .height(Length::Fixed(total_h))
            .padding(0)
            .clip(true)
            .style(move |_, status| {
                let b_col = match status {
                    button::Status::Hovered => Color { a: 1.0, ..border_color },
                    _ => border_color,
                };
                button::Style {
                    background: Some(Background::Color(surface_el)),
                    border: Border {
                        color: b_col,
                        width: border_w,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                }
            })
            .on_press(Message::GridTileClicked(idx));

        mouse_area(tile_btn)
            .on_right_press(Message::GridTileRightClicked(idx))
            .into()
    }

    fn view_fullscreen_stage(&self) -> Element<'_, Message> {
        let stage: Element<'_, Message> = if self.view_mode == ViewMode::Compare {
            self.view_compare_stage()
        } else {
            self.view_photo_stage()
        };

        if self.fullscreen_hud_until.is_none() {
            return stage;
        }

        let p = &self.palette;
        let glass_bg = Color::from_rgba(0.06, 0.06, 0.08, 0.78);
        let glass_hover = Color::from_rgba(0.14, 0.15, 0.19, 0.88);
        let glass_border = Color::from_rgba(1.0, 1.0, 1.0, 0.12);
        let text_primary = p.text_primary;
        let text_secondary = p.text_secondary;
        let text_muted = p.text_muted;

        let exit_btn = button(
            row![
                text("Exit Fullscreen").size(12).color(text_primary),
                text("Esc")
                    .size(11)
                    .font(system_fonts().mono)
                    .color(text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([6, 12]))
        .style(move |_, status| {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => glass_hover,
                _ => glass_bg,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: text_primary,
                border: Border {
                    color: glass_border,
                    width: 1.0,
                    radius: 14.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(Message::ExitFullscreen);

        let top_overlay = container(exit_btn)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([16, 20]))
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Top);

        if self.files.is_empty() || self.view_mode != ViewMode::Photo {
            return stack![stage, top_overlay]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let path = &self.files[self.current_index];
        let raw_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Photo");
        let display_name = if raw_name.chars().count() > 38 {
            let truncated: String = raw_name.chars().take(35).collect();
            format!("{truncated}…")
        } else {
            raw_name.to_string()
        };
        let meta = self.library.get(path);

        let nav_btn = |label: &'static str, msg: Message| {
            button(text(label).size(14).color(text_primary))
                .padding(Padding::from([2, 8]))
                .style(move |_, status| {
                    let bg = match status {
                        button::Status::Hovered | button::Status::Pressed => {
                            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14)))
                        }
                        _ => None,
                    };
                    button::Style {
                        background: bg,
                        text_color: text_primary,
                        border: Border {
                            radius: 10.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .on_press(msg)
        };

        let zoom_label = if self.transform.fit_mode {
            "Fit".to_string()
        } else {
            format!("{}%", (self.transform.zoom * 100.0).round() as i32)
        };
        let zoom_msg = if self.transform.fit_mode {
            Message::ZoomActual
        } else {
            Message::ZoomFit
        };
        let zoom_btn = button(
            text(zoom_label)
                .size(11)
                .font(system_fonts().mono)
                .color(text_secondary),
        )
        .padding(Padding::from([2, 7]))
        .style(move |_, status| {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14)))
                }
                _ => Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06))),
            };
            button::Style {
                background: bg,
                text_color: text_secondary,
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .on_press(zoom_msg);

        let mut hud_row = row![
            nav_btn("‹", Message::PrevPhoto),
            text(format!("{} / {}", self.current_index + 1, self.files.len()))
                .size(11)
                .font(system_fonts().mono)
                .color(text_secondary),
            text(display_name).size(12).color(text_primary),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        match meta.flag {
            CullFlag::Pick => {
                hud_row = hud_row.push(toolbar_icon(
                    IconKind::FlagPick,
                    Color::from_rgb8(0x6A, 0xCF, 0x88),
                    14.0,
                ));
            }
            CullFlag::Reject => {
                hud_row = hud_row.push(toolbar_icon(
                    IconKind::FlagReject,
                    Color::from_rgb8(0xE0, 0x6C, 0x75),
                    14.0,
                ));
            }
            CullFlag::Unflagged => {}
        }

        if meta.rating > 0 {
            hud_row = hud_row.push(
                text("★".repeat(meta.rating as usize))
                    .size(11)
                    .color(p.accent),
            );
        }

        hud_row = hud_row.push(zoom_btn).push(nav_btn("›", Message::NextPhoto));

        let bottom_pill = container(hud_row)
            .padding(Padding::from([6, 12]))
            .style(move |_| container::Style {
                background: Some(Background::Color(glass_bg)),
                border: Border {
                    color: glass_border,
                    width: 1.0,
                    radius: 16.0.into(),
                },
                ..Default::default()
            });

        let bottom_overlay = container(bottom_pill)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([20, 20]))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Bottom);

        stack![stage, top_overlay, bottom_overlay]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_photo_stage(&self) -> Element<'_, Message> {
        let p = &self.palette;

        if self.files.is_empty() {
            let empty_msg = if let Some(err) = &self.error_message {
                err.clone()
            } else if self.folder.is_some() {
                "No supported photos found in this folder.".to_string()
            } else {
                "Pick a folder from the left sidebar or open one to start viewing.".to_string()
            };

            let accent = p.accent;
            let accent_text = p.accent_text;
            let cta = button(text("Open Folder (O)").size(14).color(accent_text))
                .padding(Padding::from([10, 20]))
                .style(move |_, status| {
                    let bg = match status {
                        button::Status::Hovered => Color { a: 0.9, ..accent },
                        _ => accent,
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: accent_text,
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .on_press(Message::OpenFolderDialog);

            let empty = column![
                space::vertical(),
                text("Omaphotos").size(26).color(p.text_primary),
                text(empty_msg).size(14).color(p.text_secondary),
                cta,
                text("Shortcuts:  B Folders  ·  G Grid  ·  Z Loupe  ·  W Split Wipe  ·  P/X Pick/Reject  ·  , Settings")
                    .size(12)
                    .color(p.text_muted),
                space::vertical(),
            ]
            .spacing(14)
            .align_x(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fill);

            return container(empty)
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let active_edits = self
            .files
            .get(self.current_index)
            .map(|path| self.library.get(path).edits)
            .unwrap_or_default();
        let show_crop_guides = !self.fullscreen_mode
            && !self.immersion_mode
            && self.show_render_lab
            && self.inspector_tab == InspectorTab::Edit;
        let canvas_bg = if self.fullscreen_mode {
            Color::BLACK
        } else {
            p.canvas_bg
        };

        let canvas_widget = shader(PhotoCanvasProgram {
            slot: 0,
            photo: self.active_photo.clone(),
            settings: self.settings,
            edits: active_edits,
            show_crop_guides,
            transform: self.transform,
            bg_color: canvas_bg,
            accent_color: p.accent,
            scale_factor_bits: Arc::clone(&self.scale_factor_bits),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let canvas_el: Element<'_, Message> = Element::from(canvas_widget).map(Message::Canvas);

        if self.settings.compare_baseline {
            let accent = p.accent;
            let banner = container(
                text("BASELINE PREVIEW — Bilinear · sRGB non-linear · No sharpening  (Press C to return)")
                    .size(12)
                    .color(p.accent_text),
            )
            .padding(Padding::from([5, 12]))
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(accent)),
                ..Default::default()
            });

            return column![banner, canvas_el]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        if self.settings.split_wipe {
            let surface_el = p.surface_elevated;
            let banner = container(
                row![
                    text(format!(
                        "LEFT: {} + {}",
                        self.settings.filter_mode.label(),
                        if self.settings.linear_light {
                            "Linear-Light"
                        } else {
                            "sRGB"
                        }
                    ))
                    .size(11)
                    .color(p.accent),
                    space::horizontal(),
                    text("Drag vertical divider to wipe  ·  Press W to exit")
                        .size(11)
                        .color(p.text_muted),
                    space::horizontal(),
                    text("RIGHT: Bilinear + sRGB Baseline")
                        .size(11)
                        .color(p.text_secondary),
                ]
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 14]))
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(surface_el)),
                ..Default::default()
            });

            return column![banner, canvas_el]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        if let Some(err) = &self.error_message {
            let err_bar =
                container(text(err).size(12).color(Color::from_rgb8(0xF0, 0x80, 0x80)))
                    .padding(Padding::from([6, 12]))
                    .width(Length::Fill);
            return column![err_bar, canvas_el]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        canvas_el
    }

    fn view_compare_stage(&self) -> Element<'_, Message> {
        let p = &self.palette;
        let left_pane = self.view_compare_pane(0, self.current_index, &self.active_photo, false);
        let right_pane =
            self.view_compare_pane(1, self.compare_right_index, &self.compare_right_photo, true);

        let border = p.border;
        let divider = container(text(""))
            .width(Length::Fixed(2.0))
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(border)),
                ..Default::default()
            });

        row![left_pane, divider, right_pane]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_compare_pane(
        &self,
        slot: usize,
        idx: usize,
        photo: &Option<Arc<DecodedPhoto>>,
        show_step_controls: bool,
    ) -> Element<'_, Message> {
        let p = &self.palette;
        let path = self.files.get(idx);
        let fname = path
            .and_then(|fp| fp.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Photo")
            .to_string();
        let meta = path.map(|fp| self.library.get(fp)).unwrap_or_default();

        let side_label = if slot == 0 { "LEFT" } else { "RIGHT" };
        let mut header_row = row![
            text(side_label).size(10).color(p.text_muted),
            text(fname).size(12).color(p.text_primary),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if let Some(ph) = photo {
            let mut specs = Vec::new();
            if let Some(fl) = &ph.exif.focal_length {
                specs.push(fl.clone());
            }
            if let Some(ap) = &ph.exif.aperture {
                specs.push(ap.clone());
            }
            if let Some(sh) = &ph.exif.shutter {
                specs.push(sh.clone());
            }
            if let Some(iso) = &ph.exif.iso {
                specs.push(iso.clone());
            }
            if !specs.is_empty() {
                header_row = header_row.push(
                    text(specs.join(" · "))
                        .size(11)
                        .font(system_fonts().mono)
                        .color(p.text_secondary),
                );
            }
        }

        header_row = header_row.push(space::horizontal());

        if show_step_controls {
            header_row = header_row
                .push(self.chrome_button("←", false, Message::CompareStepRight(-1)))
                .push(self.chrome_button("→", false, Message::CompareStepRight(1)));
        }

        header_row = header_row
            .push(self.chrome_button(
                "Pick",
                meta.flag == CullFlag::Pick,
                Message::SetCullFlagAt(
                    idx,
                    if meta.flag == CullFlag::Pick {
                        CullFlag::Unflagged
                    } else {
                        CullFlag::Pick
                    },
                ),
            ))
            .push(self.chrome_button(
                "Reject",
                meta.flag == CullFlag::Reject,
                Message::SetCullFlagAt(
                    idx,
                    if meta.flag == CullFlag::Reject {
                        CullFlag::Unflagged
                    } else {
                        CullFlag::Reject
                    },
                ),
            ));

        let surface = p.surface;
        let border = p.border;
        let header = container(header_row)
            .width(Length::Fill)
            .padding(Padding::from([6, 12]))
            .style(move |_| container::Style {
                background: Some(Background::Color(surface)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            });

        // Both panes share `self.transform` so zoom & pan stay synchronized in lockstep!
        let mut compare_settings = self.settings;
        compare_settings.split_wipe = false;

        let pane_edits = self
            .files
            .get(idx)
            .map(|path| self.library.get(path).edits)
            .unwrap_or_default();

        let canvas_bg = if self.fullscreen_mode {
            Color::BLACK
        } else {
            p.canvas_bg
        };

        let canvas_widget = shader(PhotoCanvasProgram {
            slot,
            photo: photo.clone(),
            settings: compare_settings,
            edits: pane_edits,
            show_crop_guides: false,
            transform: self.transform,
            bg_color: canvas_bg,
            accent_color: p.accent,
            scale_factor_bits: Arc::clone(&self.scale_factor_bits),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let canvas_el: Element<'_, Message> = Element::from(canvas_widget).map(Message::Canvas);

        column![header, canvas_el]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_render_lab(&self) -> Element<'_, Message> {
        let p = &self.palette;

        let hist_section: Element<'_, Message> = if let Some(photo) = &self.active_photo {
            let border = p.border;
            container(
                canvas(HistogramWidget {
                    data: Arc::clone(&photo.histogram),
                    bg: p.canvas_bg,
                })
                .width(Length::Fill)
                .height(Length::Fixed(84.0)),
            )
            .style(move |_| container::Style {
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 5.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            text("").into()
        };

        let cur_meta = self
            .files
            .get(self.current_index)
            .map(|path| self.library.get(path))
            .unwrap_or_default();

        let xmp_badge = if self.app_settings.xmp_sidecars {
            "CULL & RATE  ·  .XMP ON"
        } else {
            "CULL & RATE"
        };

        let cull_row = row![
            self.chrome_button(
                "Pick (P)",
                cur_meta.flag == CullFlag::Pick,
                Message::SetCullFlag(if cur_meta.flag == CullFlag::Pick {
                    CullFlag::Unflagged
                } else {
                    CullFlag::Pick
                })
            ),
            self.chrome_button(
                "Reject (X)",
                cur_meta.flag == CullFlag::Reject,
                Message::SetCullFlag(if cur_meta.flag == CullFlag::Reject {
                    CullFlag::Unflagged
                } else {
                    CullFlag::Reject
                })
            ),
        ]
        .spacing(6);

        let mut stars_row = row![].spacing(4);
        for s in 1..=5u8 {
            let active = cur_meta.rating >= s;
            let star_fg = if active { p.accent } else { p.text_muted };
            let star_bg = if active {
                Color::from_rgba(1.0, 1.0, 1.0, 0.08)
            } else {
                p.surface_elevated
            };
            let star_hover = Color::from_rgba(1.0, 1.0, 1.0, 0.13);
            let border = p.border;
            stars_row = stars_row.push(
                button(text("★").size(13).color(star_fg))
                    .padding(Padding::from([4, 9]))
                    .style(move |_, status| button::Style {
                        background: Some(Background::Color(match status {
                            button::Status::Hovered => star_hover,
                            _ => star_bg,
                        })),
                        text_color: star_fg,
                        border: Border {
                            color: border,
                            width: 1.0,
                            radius: 5.0.into(),
                        },
                        ..Default::default()
                    })
                    .on_press(Message::SetRating(s)),
            );
        }

        let mut filter_buttons = column![].spacing(6);
        for mode in FilterMode::ALL {
            let active = self.settings.filter_mode == mode && !self.settings.compare_baseline;
            filter_buttons = filter_buttons.push(
                self.inspector_choice_button(mode.label(), active, Message::SetFilter(mode)),
            );
        }

        let filter_desc = text(self.settings.filter_mode.description())
            .size(11)
            .color(p.text_muted);

        let linear_row = row![
            column![
                text("Linear-Light Resampling")
                    .size(13)
                    .color(p.text_primary),
                text("16-bit float 2-pass separable")
                    .size(11)
                    .color(p.text_muted),
            ]
            .spacing(2),
            space::horizontal(),
            toggler(self.settings.linear_light).on_toggle(Message::ToggleLinearLight),
        ]
        .align_y(Alignment::Center);

        let icc_sub = self
            .active_photo
            .as_ref()
            .map(|ph| ph.icc_profile_name.as_str())
            .unwrap_or("Reads embedded JPEG ICC");

        let icc_row = row![
            column![
                text("ICC Color Management").size(13).color(p.text_primary),
                text(icc_sub).size(11).color(p.text_muted),
            ]
            .spacing(2),
            space::horizontal(),
            toggler(self.settings.apply_icc).on_toggle(Message::ToggleIcc),
        ]
        .align_y(Alignment::Center);

        let sharpen_pct = (self.settings.sharpen * 100.0).round() as i32;
        let sharpen_block = column![
            row![
                text("CAS Micro-Sharpening").size(13).color(p.text_primary),
                space::horizontal(),
                text(format!("{}%", sharpen_pct))
                    .size(12)
                    .color(p.text_secondary),
            ]
            .align_y(Alignment::Center),
            slider(0.0..=1.0, self.settings.sharpen, Message::SetSharpen).step(0.01_f32),
            text("Contrast-adaptive output clarity without edge halos")
                .size(11)
                .color(p.text_muted),
        ]
        .spacing(6);

        let mut diag = column![text("PHOTO & EXIF").size(11).color(p.text_muted)].spacing(5);

        if let Some(photo) = &self.active_photo {
            let mp = (photo.width as f64 * photo.height as f64) / 1_000_000.0;
            let mb = photo.file_size_bytes as f64 / (1024.0 * 1024.0);
            let effective_scale = if self.transform.fit_mode {
                self.current_fit_zoom()
            } else {
                self.transform.zoom
            };

            diag = diag
                .push(self.diag_row(
                    "Resolution",
                    &format!("{} × {} ({:.1} MP)", photo.width, photo.height, mp),
                ))
                .push(self.diag_row("File Size", &format!("{:.2} MB", mb)))
                .push(self.diag_row("Decode Time", &format!("{:.1} ms", photo.decode_ms)))
                .push(self.diag_row("Scale Ratio", &format!("{:.2}×", effective_scale)))
                .push(self.diag_row(
                    "Color Profile",
                    if photo.icc_applied {
                        &photo.icc_profile_name
                    } else if photo.has_embedded_icc {
                        "Embedded (Bypassed)"
                    } else {
                        "sRGB (Untagged)"
                    },
                ));

            if let Some(lens) = &photo.exif.lens {
                diag = diag.push(self.diag_row("Lens", lens));
            }
            if let Some(fl35) = &photo.exif.focal_length_35mm {
                diag = diag.push(self.diag_row("35mm Equiv", fl35));
            }
            if let Some(ev) = &photo.exif.exposure_bias {
                diag = diag.push(self.diag_row("Exp. Bias", ev));
            }
            if let Some(wb) = &photo.exif.white_balance {
                diag = diag.push(self.diag_row("White Bal.", wb));
            }
            if let Some(m) = &photo.exif.metering_mode {
                diag = diag.push(self.diag_row("Metering", m));
            }
            if let Some(date) = &photo.exif.date_taken {
                diag = diag.push(self.diag_row("Captured", date));
            }
        } else if self.loading_active {
            diag = diag.push(
                text("Decoding high-precision JPEG…")
                    .size(12)
                    .color(p.text_secondary),
            );
        } else {
            diag = diag.push(text("No photo loaded").size(12).color(p.text_muted));
        }

        let tab_bar = row![
            self.inspector_choice_button(
                "Info",
                self.inspector_tab == InspectorTab::Info,
                Message::SetInspectorTab(InspectorTab::Info),
            ),
            self.inspector_choice_button(
                "Edit",
                self.inspector_tab == InspectorTab::Edit,
                Message::SetInspectorTab(InspectorTab::Edit),
            ),
            self.inspector_choice_button(
                "Render",
                self.inspector_tab == InspectorTab::RenderLab,
                Message::SetInspectorTab(InspectorTab::RenderLab),
            ),
        ]
        .spacing(5)
        .width(Length::Fill);

        let active_filename = self
            .files
            .get(self.current_index)
            .and_then(|path| path.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Photo");

        let exposure_card: Element<'_, Message> = if let Some(photo) = &self.active_photo {
            self.view_exposure_card(active_filename, photo)
        } else {
            text("").into()
        };

        let tags_section = self.view_tags_section(&cur_meta.tags);

        let content: Element<'_, Message> = match self.inspector_tab {
            InspectorTab::Info => column![
                tab_bar,
                hist_section,
                exposure_card,
                text(xmp_badge).size(11).color(p.text_muted),
                cull_row,
                stars_row,
                self.divider(),
                diag,
                self.divider(),
                tags_section,
            ]
            .spacing(10)
            .padding(Padding::from([14, 16]))
            .into(),
            InspectorTab::Edit => self.view_edit_tab(tab_bar, &cur_meta.edits),
            InspectorTab::RenderLab => column![
                tab_bar,
                text("RESAMPLING FILTER").size(11).color(p.text_muted),
                filter_buttons,
                filter_desc,
                self.divider(),
                linear_row,
                icc_row,
                self.divider(),
                sharpen_block,
                self.divider(),
                self.inspector_choice_button(
                    "Save as Default",
                    false,
                    Message::SaveRenderDefaults
                ),
                self.divider(),
                text("GPU ACCELERATION").size(11).color(p.text_muted),
                text(&self.gpu_info).size(11).color(p.text_secondary),
                text("2-pass Rgba16Float shaders · Zero-copy GPU EXIF rotation · Parallel ICC")
                    .size(10)
                    .color(p.text_muted),
            ]
            .spacing(10)
            .padding(Padding::from([14, 16]))
            .into(),
        };

        let surface = p.surface;
        let border = p.border;
        container(scrollable(content))
            .width(Length::Fixed(304.0))
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(surface)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn view_tags_section(&self, current_tags: &[String]) -> Element<'_, Message> {
        let p = &self.palette;

        let header = row![
            text("TAGS").size(11).color(p.text_muted),
            space::horizontal(),
            if self.editing_tags {
                self.chrome_button("Done (Esc)", true, Message::StopTagEditing)
            } else {
                self.chrome_button("+ Add (A)", false, Message::StartTagEditing)
            },
        ]
        .align_y(Alignment::Center);

        let mut col = column![header].spacing(8);

        // Existing tag pills on this photo
        if current_tags.is_empty() && !self.editing_tags {
            col = col.push(
                text("No tags yet — press A or click + Add")
                    .size(11)
                    .color(p.text_muted),
            );
        } else if !current_tags.is_empty() {
            let mut pills = row![].spacing(6).align_y(Alignment::Center);
            for tag in current_tags {
                let surface_el = p.surface_elevated;
                let border = p.border;
                let fg = p.text_primary;
                let muted = p.text_muted;
                let pill = button(
                    row![
                        text(tag.clone()).size(11).color(fg),
                        text("×").size(11).color(muted),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([3, 8]))
                .style(move |_, status| {
                    let bg = match status {
                        button::Status::Hovered => Color::from_rgba(0.88, 0.42, 0.46, 0.25),
                        _ => surface_el,
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            color: border,
                            width: 1.0,
                            radius: 12.0.into(),
                        },
                        ..Default::default()
                    }
                })
                .on_press(Message::RemoveTag(tag.clone()));
                pills = pills.push(pill);
            }
            col = col.push(pills.wrap());
        }

        // Comma-separated tag input + live duplicate-preventing suggestions
        if self.editing_tags {
            let input_row = row![
                text_input("clouds, sunset, street…", &self.tag_input)
                    .id(self.tag_input_id.clone())
                    .on_input(Message::TagInputChanged)
                    .on_submit(Message::CommitTagInput)
                    .size(12)
                    .padding(Padding::from([6, 8]))
                    .width(Length::Fill),
                self.primary_button("Add", Message::CommitTagInput),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            col = col.push(input_row);

            // Extract the active token after the last comma
            let active_token = self
                .tag_input
                .rsplit(',')
                .next()
                .unwrap_or("")
                .trim();

            // Show canonical snap hint if typing a near-duplicate (e.g. "Cloud" when "clouds" exists)
            if !active_token.is_empty() {
                if let Some(canon) = self.library.canonicalize_tag(active_token) {
                    if canon != active_token {
                        col = col.push(
                            text(format!("Matches existing tag \"{}\"", canon))
                                .size(11)
                                .color(p.accent),
                        );
                    }
                }
            }

            let suggestions = self.library.suggest_tags(active_token, current_tags);
            if !suggestions.is_empty() {
                let label = if active_token.is_empty() {
                    "Previously used:"
                } else {
                    "Suggestions:"
                };
                col = col.push(text(label).size(10).color(p.text_muted));

                let mut sug_row = row![].spacing(5).align_y(Alignment::Center);
                for (sug_tag, count) in suggestions {
                    let accent = p.accent;
                    let surface_el = p.surface_elevated;
                    let fg = p.text_secondary;
                    let sug_btn = button(
                        text(format!("+ {} ({})", sug_tag, count))
                            .size(11)
                            .color(fg),
                    )
                    .padding(Padding::from([3, 7]))
                    .style(move |_, status| {
                        let bg = match status {
                            button::Status::Hovered => Color { a: 0.22, ..accent },
                            _ => surface_el,
                        };
                        button::Style {
                            background: Some(Background::Color(bg)),
                            border: Border {
                                color: Color { a: 0.35, ..accent },
                                width: 1.0,
                                radius: 10.0.into(),
                            },
                            ..Default::default()
                        }
                    })
                    .on_press(Message::ApplyTagSuggestion(sug_tag));
                    sug_row = sug_row.push(sug_btn);
                }
                col = col.push(sug_row.wrap());
            }
        }

        col.into()
    }

    fn view_filmstrip(&self) -> Element<'_, Message> {
        let p = &self.palette;
        let mut strip = row![].spacing(8).align_y(Alignment::Center);

        for idx in self.filtered_indices() {
            let path = &self.files[idx];
            let meta = self.library.get(path);
            let is_active = idx == self.current_index;
            let border_color = if is_active {
                p.accent
            } else if meta.flag == CullFlag::Pick {
                Color::from_rgba(0.42, 0.81, 0.53, 0.7)
            } else if meta.flag == CullFlag::Reject {
                Color::from_rgba(0.88, 0.42, 0.46, 0.5)
            } else {
                p.border
            };
            let border_w = if is_active { 2.0 } else { 1.0 };
            let surface_el = p.surface_elevated;

            let thumb_content: Element<'_, Message> = if let Some(handle) = self.thumbnails.get(path)
            {
                iced_image(handle.clone())
                    .height(Length::Fixed(62.0))
                    .content_fit(iced::ContentFit::Contain)
                    .into()
            } else {
                let label = format!("{}", idx + 1);
                container(text(label).size(11).color(p.text_muted))
                    .width(Length::Fixed(82.0))
                    .height(Length::Fixed(62.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .into()
            };

            let item = button(thumb_content)
                .padding(2)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(surface_el)),
                    border: Border {
                        color: border_color,
                        width: border_w,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                })
                .on_press(Message::SelectIndex(idx));

            strip = strip.push(item);
        }

        let scroll = scrollable(container(strip).padding(Padding::from([8, 12])))
            .id(self.filmstrip_id.clone())
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ));

        let surface = p.surface;
        let border = p.border;
        let box_el = container(scroll)
            .width(Length::Fill)
            .height(Length::Fixed(86.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(surface)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            });

        mouse_area(box_el)
            .on_enter(Message::FilmstripHover(true))
            .on_exit(Message::FilmstripHover(false))
            .into()
    }

    fn sidebar_row_button<'a>(
        &self,
        label: &str,
        active: bool,
        on_press: Message,
    ) -> Element<'a, Message> {
        let bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.09)
        } else {
            Color::TRANSPARENT
        };
        let fg = if active {
            self.palette.text_primary
        } else {
            self.palette.text_secondary
        };
        let hover_bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.12)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.05)
        };
        let hover_fg = self.palette.text_primary;

        button(text(label.to_string()).size(12).color(fg))
            .width(Length::Fill)
            .padding(Padding::from([6, 9]))
            .style(move |_, status| {
                let (cur_bg, cur_fg) = match status {
                    button::Status::Hovered => (hover_bg, hover_fg),
                    _ => (bg, fg),
                };
                button::Style {
                    background: Some(Background::Color(cur_bg)),
                    text_color: cur_fg,
                    border: Border {
                        radius: 5.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .on_press(on_press)
            .into()
    }

    fn sidebar_icon_row_button<'a>(
        &self,
        icon: &str,
        icon_color: Color,
        label: &str,
        active: bool,
        on_press: Message,
    ) -> Element<'a, Message> {
        let bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.09)
        } else {
            Color::TRANSPARENT
        };
        let fg = if active {
            self.palette.text_primary
        } else {
            self.palette.text_secondary
        };
        let hover_bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.12)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.05)
        };
        let hover_fg = self.palette.text_primary;

        let content = row![
            text(icon.to_string()).size(11).color(icon_color),
            text(label.to_string()).size(12).color(fg),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        button(content)
            .width(Length::Fill)
            .padding(Padding::from([6, 9]))
            .style(move |_, status| {
                let (cur_bg, cur_fg) = match status {
                    button::Status::Hovered => (hover_bg, hover_fg),
                    _ => (bg, fg),
                };
                button::Style {
                    background: Some(Background::Color(cur_bg)),
                    text_color: cur_fg,
                    border: Border {
                        radius: 5.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .on_press(on_press)
            .into()
    }

    fn sidebar_count_row_button<'a>(
        &self,
        icon: &str,
        icon_size: f32,
        icon_color: Color,
        label: &str,
        count: usize,
        active: bool,
        on_press: Message,
    ) -> Element<'a, Message> {
        let bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.09)
        } else {
            Color::TRANSPARENT
        };
        let fg = if active {
            self.palette.text_primary
        } else {
            self.palette.text_secondary
        };
        let hover_bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.12)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.05)
        };
        let hover_fg = self.palette.text_primary;
        let muted = self.palette.text_muted;

        let content = row![
            text(icon.to_string()).size(icon_size).color(icon_color),
            text(label.to_string()).size(12).color(fg),
            space::horizontal(),
            text(count.to_string())
                .size(11)
                .font(system_fonts().mono)
                .color(muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        button(content)
            .width(Length::Fill)
            .padding(Padding::from([5, 9]))
            .style(move |_, status| {
                let (cur_bg, cur_fg) = match status {
                    button::Status::Hovered => (hover_bg, hover_fg),
                    _ => (bg, fg),
                };
                button::Style {
                    background: Some(Background::Color(cur_bg)),
                    text_color: cur_fg,
                    border: Border {
                        radius: 5.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .on_press(on_press)
            .into()
    }

    fn icon_tool_button<'a>(
        &self,
        icon: IconKind,
        tip: &str,
        active: bool,
        accent_when_active: bool,
        on_press: Message,
    ) -> Element<'a, Message> {
        let icon_color = if active {
            if accent_when_active {
                self.palette.accent
            } else {
                self.palette.text_primary
            }
        } else {
            self.palette.text_secondary
        };
        let bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.11)
        } else {
            Color::TRANSPARENT
        };
        let hover_bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.15)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.07)
        };
        let border = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.16)
        } else {
            Color::TRANSPARENT
        };

        let btn = button(toolbar_icon(icon, icon_color, 18.0))
            .padding(Padding::from([5, 6]))
            .style(move |_, status| {
                let cur_bg = match status {
                    button::Status::Hovered => hover_bg,
                    _ => bg,
                };
                button::Style {
                    background: Some(Background::Color(cur_bg)),
                    border: Border {
                        color: border,
                        width: 1.0,
                        radius: 5.0.into(),
                    },
                    ..Default::default()
                }
            })
            .on_press(on_press);

        let tip_bg = self.palette.surface_elevated;
        let tip_border = self.palette.border;
        let tip_fg = self.palette.text_primary;
        tooltip(
            btn,
            container(text(tip.to_string()).size(11).color(tip_fg))
                .padding(Padding::from([4, 8]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(tip_bg)),
                    border: Border {
                        color: tip_border,
                        width: 1.0,
                        radius: 5.0.into(),
                    },
                    ..Default::default()
                }),
            tooltip::Position::Bottom,
        )
        .gap(6)
        .into()
    }

    fn toolbar_separator<'a>(&self) -> Element<'a, Message> {
        let color = self.palette.border;
        container(
            container(text(""))
                .width(Length::Fixed(1.0))
                .height(Length::Fixed(16.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(color)),
                    ..Default::default()
                }),
        )
        .padding(Padding::from([0, 4]))
        .into()
    }

    fn chrome_button<'a>(
        &self,
        label: &str,
        active: bool,
        on_press: Message,
    ) -> Element<'a, Message> {
        let bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.11)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.025)
        };
        let hover_bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.15)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.07)
        };
        let fg = if active {
            self.palette.text_primary
        } else {
            self.palette.text_secondary
        };
        let hover_fg = self.palette.text_primary;
        let border = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.18)
        } else {
            self.palette.border
        };

        button(text(label.to_string()).size(12).color(fg))
            .padding(Padding::from([5, 10]))
            .style(move |_, status| {
                let (cur_bg, cur_fg) = match status {
                    button::Status::Hovered => (hover_bg, hover_fg),
                    _ => (bg, fg),
                };
                button::Style {
                    background: Some(Background::Color(cur_bg)),
                    text_color: cur_fg,
                    border: Border {
                        color: border,
                        width: 1.0,
                        radius: 5.0.into(),
                    },
                    ..Default::default()
                }
            })
            .on_press(on_press)
            .into()
    }

    fn primary_button<'a>(&self, label: &str, on_press: Message) -> Element<'a, Message> {
        let bg = self.palette.accent;
        let fg = self.palette.accent_text;
        let border = Color { a: 0.35, ..bg };

        button(text(label.to_string()).size(12).color(fg))
            .padding(Padding::from([5, 11]))
            .style(move |_, status| {
                let cur_bg = match status {
                    button::Status::Hovered => Color { a: 0.90, ..bg },
                    _ => bg,
                };
                button::Style {
                    background: Some(Background::Color(cur_bg)),
                    text_color: fg,
                    border: Border {
                        color: border,
                        width: 1.0,
                        radius: 5.0.into(),
                    },
                    ..Default::default()
                }
            })
            .on_press(on_press)
            .into()
    }

    fn inspector_choice_button<'a>(
        &self,
        label: &str,
        active: bool,
        on_press: Message,
    ) -> Element<'a, Message> {
        let bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.11)
        } else {
            self.palette.surface_elevated
        };
        let hover_bg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.15)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.07)
        };
        let fg = if active {
            self.palette.text_primary
        } else {
            self.palette.text_secondary
        };
        let hover_fg = self.palette.text_primary;
        let border = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.18)
        } else {
            self.palette.border
        };

        button(text(label.to_string()).size(12).color(fg))
            .width(Length::Fill)
            .padding(Padding::from([7, 12]))
            .style(move |_, status| {
                let (cur_bg, cur_fg) = match status {
                    button::Status::Hovered => (hover_bg, hover_fg),
                    _ => (bg, fg),
                };
                button::Style {
                    background: Some(Background::Color(cur_bg)),
                    text_color: cur_fg,
                    border: Border {
                        color: border,
                        width: 1.0,
                        radius: 5.0.into(),
                    },
                    ..Default::default()
                }
            })
            .on_press(on_press)
            .into()
    }

    fn view_exposure_card<'a>(
        &self,
        filename: &str,
        photo: &DecodedPhoto,
    ) -> Element<'a, Message> {
        let p = &self.palette;
        let ex = &photo.exif;
        let has_exposure = ex.focal_length.is_some()
            || ex.aperture.is_some()
            || ex.shutter.is_some()
            || ex.iso.is_some();

        let mut title_row = row![
            text(filename.to_string()).size(13).color(p.text_primary),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        if let Some(raw_ext) = self
            .files
            .get(self.current_index)
            .and_then(|path| paired_raw_ext(path))
        {
            let accent = p.accent;
            let raw_badge = container(
                text(format!("+{}", raw_ext))
                    .size(10)
                    .font(system_fonts().mono)
                    .color(accent),
            )
            .padding(Padding::from([1, 5]))
            .style(move |_| container::Style {
                background: Some(Background::Color(Color { a: 0.14, ..accent })),
                border: Border {
                    color: Color { a: 0.35, ..accent },
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });
            title_row = title_row.push(raw_badge);
        }

        let mut header_block = column![title_row].spacing(2);

        if let Some(cam) = &ex.camera {
            header_block = header_block.push(text(cam.clone()).size(11).color(p.text_secondary));
        }
        if let Some(lens) = &ex.lens {
            header_block = header_block.push(text(lens.clone()).size(10).color(p.text_muted));
        }

        let mut card_col = column![header_block].spacing(8);

        if has_exposure {
            let cell = |value: &str, caption: &str| -> Element<'a, Message> {
                column![
                    text(value.to_string())
                        .size(12)
                        .font(system_fonts().mono)
                        .color(p.text_primary),
                    text(caption.to_string()).size(9).color(p.text_muted),
                ]
                .spacing(2)
                .align_x(Alignment::Center)
                .width(Length::Fill)
                .into()
            };

            let fl_val = ex.focal_length.as_deref().unwrap_or("—");
            let fl_cap = ex.focal_length_35mm.as_deref().unwrap_or("Focal");
            let ap_val = ex.aperture.as_deref().unwrap_or("—");
            let sh_val = ex.shutter.as_deref().unwrap_or("—");
            let iso_val = ex
                .iso
                .as_deref()
                .and_then(|s| s.strip_prefix("ISO "))
                .or(ex.iso.as_deref())
                .unwrap_or("—");

            let vdiv = || {
                let b = p.border;
                container(text(""))
                    .width(Length::Fixed(1.0))
                    .height(Length::Fixed(24.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(b)),
                        ..Default::default()
                    })
            };

            let metrics = row![
                cell(fl_val, fl_cap),
                vdiv(),
                cell(ap_val, "Aperture"),
                vdiv(),
                cell(sh_val, "Shutter"),
                vdiv(),
                cell(iso_val, "ISO"),
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill);

            card_col = card_col.push(self.divider()).push(metrics);
        }

        let bg = p.surface_elevated;
        let border = p.border;
        container(card_col)
            .width(Length::Fill)
            .padding(Padding::from([10, 12]))
            .style(move |_| container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn diag_row<'a>(&self, key: &str, val: &str) -> Element<'a, Message> {
        row![
            text(key.to_string())
                .size(12)
                .color(self.palette.text_muted),
            space::horizontal(),
            text(val.to_string())
                .size(12)
                .color(self.palette.text_secondary),
        ]
        .align_y(Alignment::Center)
        .into()
    }

    fn divider<'a>(&self) -> Element<'a, Message> {
        let border = self.palette.border;
        container(text(""))
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(border)),
                ..Default::default()
            })
            .into()
    }
}

/// Shorten long filesystem paths for clean single-line UI display
/// (e.g. `/run/media/user/PHOTOS_BACK/Photography/Exports` -> `…/PHOTOS_BACK/Photography/Exports`).
fn compact_path_display(path: &std::path::Path) -> String {
    if let Ok(home) = std::env::var("HOME") {
        if let Ok(stripped) = path.strip_prefix(&home) {
            return format!("~/{}", stripped.to_string_lossy());
        }
    }
    let comps: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    if comps.len() > 3 {
        format!("…/{}", comps[comps.len() - 3..].join("/"))
    } else {
        path.to_string_lossy().to_string()
    }
}

fn truncate_middle(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    if max_chars <= 3 {
        return chars.into_iter().take(max_chars).collect();
    }
    let tail_len = 8.min(max_chars / 2);
    let head_len = max_chars.saturating_sub(tail_len + 1);
    let mut out = String::with_capacity(max_chars);
    for ch in &chars[..head_len] {
        out.push(*ch);
    }
    out.push('…');
    for ch in &chars[chars.len() - tail_len..] {
        out.push(*ch);
    }
    out
}

fn truncate_end(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    if max_chars <= 1 {
        return chars.into_iter().take(max_chars).collect();
    }
    let mut out = String::with_capacity(max_chars);
    for ch in &chars[..max_chars - 1] {
        out.push(*ch);
    }
    out.push('…');
    out
}

fn format_compact_grid_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let day = date_day_key(Some(trimmed))?;
    if trimmed.len() >= 16 {
        let bytes = trimmed.as_bytes();
        if bytes[11].is_ascii_digit()
            && bytes[12].is_ascii_digit()
            && bytes[13] == b':'
            && bytes[14].is_ascii_digit()
            && bytes[15].is_ascii_digit()
        {
            return Some(format!("{} {}", day, &trimmed[11..16]));
        }
    }
    Some(day)
}

fn clamp_context_menu_pos(pos: Point, menu_w: f32, menu_h: f32, viewport: Size) -> Point {
    let margin = 8.0_f32;
    let max_x = (viewport.width - menu_w - margin).max(margin);
    let max_y = (viewport.height - menu_h - margin).max(margin);
    Point::new(pos.x.clamp(margin, max_x), pos.y.clamp(margin, max_y))
}

struct RightClickLayer<'a, Message> {
    content: Element<'a, Message>,
    on_right_click_pos: Box<dyn Fn(Point) -> Message + 'a>,
    on_background_right_click: Box<dyn Fn(Point) -> Message + 'a>,
}

fn right_click_layer<'a, Message: 'a>(
    content: Element<'a, Message>,
    on_right_click_pos: impl Fn(Point) -> Message + 'a,
    on_background_right_click: impl Fn(Point) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(RightClickLayer {
        content,
        on_right_click_pos: Box::new(on_right_click_pos),
        on_background_right_click: Box::new(on_background_right_click),
    })
}

impl<Message> iced::advanced::Widget<Message, Theme, iced::Renderer> for RightClickLayer<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        vec![iced::advanced::widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: &Event,
        layout: iced::advanced::Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let right_click_pos = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                cursor.position_over(layout.bounds())
            }
            _ => None,
        };

        if let Some(pos) = right_click_pos {
            shell.publish((self.on_right_click_pos)(pos));
        }

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        if let Some(pos) = right_click_pos
            && !shell.is_event_captured()
        {
            shell.publish((self.on_background_right_click)(pos));
            shell.capture_event();
        }
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Point, Size, clamp_context_menu_pos, format_compact_grid_date, truncate_end,
        truncate_middle,
    };

    #[test]
    fn clamp_context_menu_pos_keeps_menu_inside_viewport() {
        let vp = Size::new(1000.0, 700.0);
        assert_eq!(
            clamp_context_menu_pos(Point::new(120.0, 150.0), 224.0, 300.0, vp),
            Point::new(120.0, 150.0)
        );
        assert_eq!(
            clamp_context_menu_pos(Point::new(950.0, 150.0), 224.0, 300.0, vp),
            Point::new(768.0, 150.0)
        );
        assert_eq!(
            clamp_context_menu_pos(Point::new(120.0, 650.0), 224.0, 300.0, vp),
            Point::new(120.0, 392.0)
        );
        assert_eq!(
            clamp_context_menu_pos(Point::new(-20.0, -10.0), 224.0, 300.0, Size::new(180.0, 200.0)),
            Point::new(8.0, 8.0)
        );
    }

    #[test]
    fn truncate_middle_preserves_extension_and_handles_utf8() {
        assert_eq!(truncate_middle("DSC_0001.JPG", 12), "DSC_0001.JPG");
        assert_eq!(truncate_middle("very_long_photo_name_1234.JPG", 14), "very_l…234.JPG");
        assert_eq!(truncate_middle("café_été_0042.jpg", 11), "café_…2.jpg");
        assert_eq!(truncate_middle("abcdef", 3), "abc");
    }

    #[test]
    fn truncate_end_handles_ascii_and_utf8() {
        assert_eq!(truncate_end("FUJIFILM X-T5", 20), "FUJIFILM X-T5");
        assert_eq!(truncate_end("FUJIFILM X-T5", 9), "FUJIFILM…");
        assert_eq!(truncate_end("ééééé", 3), "éé…");
        assert_eq!(truncate_end("abc", 1), "a");
    }

    #[test]
    fn format_compact_grid_date_formats_exif_strings() {
        assert_eq!(
            format_compact_grid_date("2026:12:27 14:35:09"),
            Some("2026-12-27 14:35".to_string())
        );
        assert_eq!(
            format_compact_grid_date("2026-12-27"),
            Some("2026-12-27".to_string())
        );
        assert_eq!(format_compact_grid_date("invalid"), None);
    }
}
