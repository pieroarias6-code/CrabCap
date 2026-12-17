use super::*;
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, pos2, vec2};

use egui::{RichText, StrokeKind};
const CORAL: Color32 = Color32::from_rgb(249, 100, 77);
#[derive(Clone, Copy)]
struct Theme {
    surface: Color32,
    panel: Color32,
    ink: Color32,
    muted: Color32,
    line: Color32,
    hover: Color32,
    accent: Color32,
    good: Color32,
}
impl Theme {
    fn new(light: bool) -> Self {
        let rgb = Color32::from_rgb;
        if light {
            Self {
                surface: Color32::from_rgba_unmultiplied(222, 226, 224, 250),
                panel: rgb(232, 235, 231),
                ink: rgb(38, 49, 55),
                muted: rgb(74, 88, 94),
                line: Color32::from_rgb(185, 194, 190),
                hover: Color32::from_rgb(207, 215, 210),
                accent: rgb(139, 68, 51),
                good: rgb(43, 107, 83),
            }
        } else {
            Self {
                surface: Color32::from_rgba_unmultiplied(20, 27, 41, 235),
                panel: rgb(30, 39, 55),
                ink: rgb(241, 245, 253),
                muted: rgb(174, 190, 212),
                line: Color32::from_white_alpha(36),
                hover: Color32::from_white_alpha(15),
                accent: rgb(255, 154, 129),
                good: rgb(110, 222, 187),
            }
        }
    }
}
fn text(p: &egui::Painter, at: egui::Pos2, align: Align2, label: &str, size: f32, color: Color32) {
    p.text(at, align, label, FontId::proportional(size), color);
}
fn hit(ui: &egui::Ui, id: &str, rect: Rect) -> egui::Response {
    ui.interact(rect, ui.id().with(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
fn icon_button(ui: &egui::Ui, at: egui::Pos2, kind: &str, t: Theme) -> egui::Response {
    let rect = Rect::from_center_size(at, vec2(34., 32.));
    let response = hit(ui, kind, rect);
    let p = ui.painter();
    if response.hovered() {
        p.rect_filled(rect, 9., t.hover);
    }
    let s = Stroke::new(1.5_f32, t.ink);
    match kind {
        "sun" => {
            p.circle_stroke(at, 4., s);
            for n in 0..8 {
                let v = egui::Vec2::angled(n as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([at + v * 6.5, at + v * 9.], s);
            }
        }
        "moon" => {
            let mut pts = Vec::new();
            for n in 0..=24 {
                let a = (-0.05 + n as f32 * 0.065) * std::f32::consts::PI;
                pts.push(at + egui::Vec2::angled(a) * 8.);
            }
            let start = pts[0];
            let end = *pts.last().unwrap();
            for n in 1..=16 {
                let u = n as f32 / 16.;
                pts.push(
                    end.lerp(at + vec2(-3., 4.), u)
                        .lerp((at + vec2(-3., 4.)).lerp(start, u), u),
                );
            }
            p.add(egui::Shape::line(pts, s));
        }
        "min" => {
            p.line_segment([at - vec2(6., 0.), at + vec2(6., 0.)], s);
        }
        _ => {
            for y in [-5., 5.] {
                p.line_segment([at - vec2(5., y), at + vec2(5., y)], s);
            }
        }
    }
    response
}

// Vector controls keep the floating interface independent of image assets.
fn control(
    ui: &mut egui::Ui,
    center: egui::Pos2,
    kind: &str,
    label: &str,
    detail: &str,
    active: bool,
    t: Theme,
) -> egui::Response {
    let rect = Rect::from_center_size(center + vec2(0., 12.), vec2(162., 112.));
    let response = hit(ui, kind, rect);
    let p = ui.painter();
    let c = if active { t.ink } else { t.muted };
    if response.hovered() || response.has_focus() {
        p.rect_filled(rect, 16., t.hover);
    }
    let s = Stroke::new(1.9_f32, c);
    let at = |x, y| center + vec2(x, y) * 0.82;
    match kind {
        "folder" => {
            p.add(egui::Shape::closed_line(
                vec![
                    at(-27., -17.),
                    at(-9., -17.),
                    at(-2., -9.),
                    at(28., -9.),
                    at(28., 22.),
                    at(-27., 22.),
                ],
                s,
            ));
            for x in [-8., 0., 8.] {
                p.circle_filled(at(x, 9.), 2., c);
            }
        }
        "fps" => {
            let pts = (0..=32)
                .map(|i| {
                    let a = std::f32::consts::PI * (1. + i as f32 / 32.);
                    at(a.cos() * 32., a.sin() * 32. + 4.)
                })
                .collect();
            p.add(egui::Shape::line(pts, s));
            p.text(
                at(0., 4.),
                Align2::CENTER_CENTER,
                "FPS",
                FontId::proportional(17.),
                c,
            );
        }
        "audio" => {
            let pts = (0..=32)
                .map(|i| {
                    let a = std::f32::consts::PI * (1. + i as f32 / 32.);
                    at(a.cos() * 23., a.sin() * 23.)
                })
                .collect();
            p.add(egui::Shape::line(pts, s));
            for x in [-22., 22.] {
                p.rect_filled(Rect::from_center_size(at(x, 9.), vec2(11., 24.)), 5., c);
            }
        }
        "mic" => {
            p.rect_filled(Rect::from_center_size(at(0., -7.), vec2(17., 30.)), 8., c);
            let pts = (0..=24)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 24.;
                    at(a.cos() * 16., a.sin() * 16. + 1.)
                })
                .collect();
            p.add(egui::Shape::line(pts, s));
            p.line_segment([at(0., 17.), at(0., 27.)], s);
            p.line_segment([at(-11., 27.), at(11., 27.)], s);
        }
        _ => {}
    }
    if !active {
        p.line_segment(
            [center + vec2(-22., 21.), center + vec2(22., -21.)],
            Stroke::new(2.5_f32, t.accent),
        );
    }
    text(
        p,
        center + vec2(0., 35.),
        Align2::CENTER_CENTER,
        label,
        14.,
        c,
    );
    text(
        p,
        center + vec2(0., 55.),
        Align2::CENTER_CENTER,
        detail,
        12.,
        if active { t.muted } else { t.accent },
    );
    response
}

impl App {
    pub(super) fn draw_frontend(&mut self, ctx: &egui::Context) {
        let light = self.settings.light_theme;
        let t = Theme::new(light);
        if ctx.style().visuals.dark_mode == light {
            let mut visuals = if light {
                egui::Visuals::light()
            } else {
                egui::Visuals::dark()
            };
            if light {
                visuals.panel_fill = t.surface;
                visuals.window_fill = t.panel;
                visuals.faint_bg_color = t.hover;
                visuals.extreme_bg_color = Color32::from_rgb(214, 221, 216);
                visuals.hyperlink_color = Color32::from_rgb(48, 96, 108);
                visuals.warn_fg_color = t.accent;
                visuals.error_fg_color = Color32::from_rgb(151, 58, 45);
                visuals.selection.bg_fill = Color32::from_rgb(185, 205, 194);
                visuals.selection.stroke = Stroke::new(1.0_f32, t.ink);
                for widget in [
                    &mut visuals.widgets.noninteractive,
                    &mut visuals.widgets.inactive,
                    &mut visuals.widgets.hovered,
                    &mut visuals.widgets.active,
                    &mut visuals.widgets.open,
                ] {
                    widget.bg_fill = t.hover;
                    widget.weak_bg_fill = t.hover;
                    widget.bg_stroke = Stroke::new(1.0_f32, t.line);
                    widget.fg_stroke = Stroke::new(1.0_f32, t.ink);
                }
                visuals.widgets.hovered.bg_fill = Color32::from_rgb(195, 207, 199);
                visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
                visuals.widgets.active.bg_fill = Color32::from_rgb(181, 197, 187);
                visuals.widgets.active.weak_bg_fill = visuals.widgets.active.bg_fill;
            }
            ctx.set_visuals(visuals);
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(t.surface)
                    .stroke(Stroke::new(1.0_f32, t.line))
                    .corner_radius(22.),
            )
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let x = r.center().x;
                let y = r.top();
                let p = ui.painter().clone();
                let drag = ui.interact(
                    Rect::from_min_max(r.min, pos2(r.right() - 150., y + 52.)),
                    ui.id().with("drag"),
                    Sense::drag(),
                );
                if drag.dragged() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                let logo = r.min + vec2(30., 27.);
                let mark = self.logo.get_or_insert_with(|| {
                    let icon =
                        eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-96.png"))
                            .expect("Logo de CrabCap");
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [icon.width as usize, icon.height as usize],
                        &icon.rgba,
                    );
                    ctx.load_texture("crabcap", image, egui::TextureOptions::LINEAR)
                });
                p.image(
                    mark.id(),
                    Rect::from_center_size(logo, vec2(34., 34.)),
                    Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                    Color32::WHITE,
                );
                text(
                    &p,
                    logo + vec2(22., 0.),
                    Align2::LEFT_CENTER,
                    "CrabCap",
                    17.,
                    t.ink,
                );
                let top = pos2(r.right() - 32., y + 27.);
                if icon_button(
                    ui,
                    top - vec2(83., 0.),
                    if light { "moon" } else { "sun" },
                    t,
                )
                .on_hover_text(if light { "Tema oscuro" } else { "Tema claro" })
                .clicked()
                {
                    self.settings.light_theme = !light;
                    self.persist();
                    ctx.request_repaint();
                }
                if icon_button(ui, top - vec2(37., 0.), "min", t)
                    .on_hover_text("Minimizar")
                    .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if icon_button(ui, top, "close", t)
                    .on_hover_text("Cerrar")
                    .clicked()
                {
                    if self.is_recording() {
                        self.close_pending = true;
                        self.stop();
                    } else {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                let running = self.is_recording();
                let saving = self.finishing;
                let center = pos2(x, y + 143.);
                let rec = hit(
                    ui,
                    "record",
                    Rect::from_center_size(center, vec2(146., 146.)),
                );
                for (radius, alpha) in [(87., 11), (77., 27), (67., 44)] {
                    p.circle_filled(
                        center,
                        radius,
                        Color32::from_rgba_unmultiplied(248, 93, 64, alpha),
                    );
                }
                p.circle_stroke(
                    center,
                    77.,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(250, 123, 95, 120)),
                );
                p.circle_filled(
                    center,
                    59.,
                    if rec.hovered() {
                        if light {
                            Color32::from_rgb(175, 96, 76)
                        } else {
                            CORAL
                        }
                    } else {
                        if light {
                            Color32::from_rgb(160, 83, 65)
                        } else {
                            Color32::from_rgb(227, 74, 52)
                        }
                    },
                );
                p.circle_stroke(
                    center,
                    57.,
                    Stroke::new(1.0_f32, Color32::from_white_alpha(85)),
                );
                if saving {
                    for dx in [-12., 0., 12.] {
                        p.circle_filled(center + vec2(dx, 0.), 3., Color32::WHITE);
                    }
                } else if running {
                    p.rect_filled(
                        Rect::from_center_size(center, vec2(30., 30.)),
                        6.,
                        Color32::WHITE,
                    );
                } else {
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            center + vec2(-10., -19.),
                            center + vec2(-10., 19.),
                            center + vec2(22., 0.),
                        ],
                        Color32::WHITE,
                        Stroke::NONE,
                    ));
                }
                if rec
                    .on_hover_text(if saving {
                        "Guardando…"
                    } else if running {
                        "Detener y guardar"
                    } else {
                        "Comenzar grabación"
                    })
                    .clicked()
                    && !saving
                {
                    if running {
                        self.stop();
                    } else {
                        self.start();
                    }
                }
                let caption = if saving {
                    "Guardando…".into()
                } else if let Some(time) = self.started {
                    let secs = time.elapsed().as_secs();
                    format!("Grabando   {:02}:{:02}", secs / 60, secs % 60)
                } else if running {
                    "Preparando…".into()
                } else {
                    "Grabar".into()
                };
                text(
                    &p,
                    pos2(x, y + 241.),
                    Align2::CENTER_CENTER,
                    &caption,
                    17.,
                    if running { t.accent } else { t.ink },
                );
                let key = shortcut::name(self.settings.hotkey);
                let w = (key.chars().count() as f32 * 8. + 18.).max(36.);
                let badge = Rect::from_center_size(pos2(x + 24., y + 272.), vec2(w, 24.));
                let btn = hit(
                    ui,
                    "shortcut",
                    Rect::from_center_size(pos2(x, y + 272.), vec2(w + 68., 34.)),
                );
                p.rect_filled(badge, 6., if btn.hovered() { t.line } else { t.hover });
                p.rect_stroke(badge, 6., Stroke::new(1.0_f32, t.line), StrokeKind::Inside);
                text(&p, badge.center(), Align2::CENTER_CENTER, &key, 13., t.ink);
                text(
                    &p,
                    badge.left_center() - vec2(9., 0.),
                    Align2::RIGHT_CENTER,
                    "Atajo",
                    13.,
                    t.muted,
                );
                if btn
                    .on_hover_text("Cambiar la tecla de grabar y detener")
                    .clicked()
                    && !running
                {
                    self.open_panel("shortcut");
                }
                let mode = if self.settings.capture_mode == CaptureMode::Window {
                    "Ventana / juego"
                } else {
                    "Pantalla completa"
                };
                let rect = Rect::from_center_size(pos2(x, y + 324.), vec2(180., 36.));
                let settings = hit(ui, "settings", rect);
                p.rect_filled(rect, 18., if settings.hovered() { t.line } else { t.hover });
                p.rect_stroke(rect, 18., Stroke::new(1.0_f32, t.line), StrokeKind::Inside);
                text(
                    &p,
                    rect.center() - vec2(9., 0.),
                    Align2::CENTER_CENTER,
                    mode,
                    13.,
                    t.ink,
                );
                let arrow = rect.right_center() - vec2(22., 0.);
                p.add(egui::Shape::line(
                    vec![
                        arrow + vec2(-4., -2.),
                        arrow + vec2(0., 2.),
                        arrow + vec2(4., -2.),
                    ],
                    Stroke::new(1.5_f32, t.muted),
                ));
                if settings.on_hover_text("Ajustes de captura").clicked() {
                    self.open_panel("settings");
                }
                let folder = self
                    .settings
                    .folder
                    .file_name()
                    .and_then(|v| v.to_str())
                    .unwrap_or("Elegir carpeta");
                let short = if folder.chars().count() > 20 {
                    format!("{}…", folder.chars().take(19).collect::<String>())
                } else {
                    folder.to_owned()
                };
                if control(
                    ui,
                    pos2(x - 210., y + 116.),
                    "folder",
                    "Guardar en…",
                    &short,
                    true,
                    t,
                )
                .on_hover_text(self.settings.folder.display().to_string())
                .clicked()
                    && !running
                {
                    self.controller.pause();
                    self.choose_destination();
                    ctx.request_repaint();
                }
                if control(
                    ui,
                    pos2(x + 210., y + 116.),
                    "fps",
                    &format!("{} FPS", self.settings.fps),
                    "Fotogramas por segundo",
                    true,
                    t,
                )
                .clicked()
                {
                    self.open_panel("fps");
                }
                for (kind, dx, label, on, level) in [
                    (
                        "audio",
                        -210.,
                        "Audio del PC",
                        self.settings.record_system,
                        self.settings.pc_volume,
                    ),
                    (
                        "mic",
                        210.,
                        "Micrófono",
                        self.settings.record_mic,
                        self.settings.mic_volume,
                    ),
                ] {
                    let detail = if on {
                        format!("{level} %")
                    } else {
                        "Desactivado".into()
                    };
                    if control(
                        ui,
                        pos2(x + dx, y + 265.),
                        kind,
                        label,
                        &detail,
                        on && level > 0,
                        t,
                    )
                    .clicked()
                    {
                        self.open_panel(kind);
                    }
                }
                let left = r.left() + 24.;
                let right = r.right() - 24.;
                p.line_segment(
                    [pos2(left, y + 365.), pos2(right, y + 365.)],
                    Stroke::new(1.0_f32, t.line),
                );
                let quality = if self.settings.quality == Quality::Ultra {
                    "Ultra"
                } else {
                    "Rendimiento"
                };
                let output = if self.settings.protected {
                    "Partes de 5 min"
                } else {
                    "MP4"
                };
                text(
                    &p,
                    pos2(right, y + 386.),
                    Align2::RIGHT_CENTER,
                    &format!("{quality}  ·  {output}"),
                    12.,
                    t.muted,
                );
                let dest_rect =
                    Rect::from_min_max(pos2(left, y + 372.), pos2(right - 182., y + 400.));
                text(
                    &p.with_clip_rect(dest_rect),
                    dest_rect.left_center(),
                    Align2::LEFT_CENTER,
                    &compact_path(&self.settings.folder),
                    12.,
                    t.muted,
                );
                ui.interact(dest_rect, ui.id().with("dest"), Sense::hover())
                    .on_hover_text(self.settings.folder.display().to_string());
                let status =
                    Rect::from_min_max(pos2(left + 16., y + 404.), pos2(right, r.bottom() - 8.));
                let dot = if running {
                    CORAL
                } else if self.status.starts_with("Listo") || self.status.contains("guardad") {
                    t.good
                } else {
                    t.muted
                };
                p.circle_filled(pos2(left + 4., y + 412.), 3.5, dot);
                ui.scope_builder(egui::UiBuilder::new().max_rect(status), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(status.height())
                        .show(ui, |ui| {
                            ui.label(RichText::new(&self.status).size(12.).color(t.ink));
                        });
                });
            });
        if let Some(panel) = self.ui_panel {
            self.dialog(ctx, panel, t);
        }
    }
    fn persist(&mut self) {
        if let Err(e) = persist_settings_to(&self.settings, &config_file()) {
            self.status = e;
        }
    }
    fn open_panel(&mut self, panel: &'static str) {
        if !self.recording {
            self.controller.pause();
        }
        self.ui_panel = Some(panel);
        if panel == "settings"
            && self.settings.capture_mode == CaptureMode::Window
            && !self.is_recording()
        {
            self.windows = list_windows();
            self.last_window_refresh = Instant::now();
        }
        if panel == "shortcut" {
            self.shortcut.listen();
        }
        if matches!(panel, "audio" | "mic") && !self.is_recording() {
            self.refresh_devices();
        }
    }
    fn dialog(&mut self, ctx: &egui::Context, panel: &'static str, t: Theme) {
        let title = match panel {
            "shortcut" => "Atajo de grabación",
            "fps" => "Fotogramas por segundo",
            "audio" => "Audio del PC",
            "mic" => "Micrófono",
            _ => "Ajustes de captura",
        };
        let mut close = false;
        let mut changed = false;
        let mut next = false;
        let was_selecting = self.shortcut.selecting();
        if panel == "shortcut"
            && let Some(key) = self.shortcut.read_choice(ctx)
        {
            self.settings.hotkey = key;
            changed = true;
        }
        let modal=egui::Modal::new(egui::Id::new(("controls",panel)))
            .frame(egui::Frame::new().fill(t.panel).inner_margin(22.).corner_radius(18.).stroke(Stroke::new(1.0_f32,t.line)))
            .backdrop_color(Color32::from_black_alpha(if self.settings.light_theme { 52 } else { 112 }))
            .show(ctx,|ui|{
                ui.set_width(if panel=="settings"{552.}else{392.});
                ui.spacing_mut().item_spacing=vec2(9.,9.);
                ui.spacing_mut().button_padding=vec2(9.,5.);
                ui.visuals_mut().selection.bg_fill=if self.settings.light_theme{Color32::from_rgb(185,205,194)}else{Color32::from_rgb(115,57,51)};
                ui.visuals_mut().selection.stroke=Stroke::new(1.0_f32,t.ink);
                ui.horizontal(|ui|{
                    ui.label(RichText::new(title).color(t.ink).size(19.));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        if ui.button(" × ").on_hover_text("Cerrar").clicked(){close=true;}
                    });
                });
                ui.separator();
                if self.is_recording(){ui.label("Detén la grabación para cambiar estos ajustes.");}
                ui.add_enabled_ui(!self.is_recording(),|ui|{
                    egui::ScrollArea::vertical().max_height(298.).show(ui,|ui|{
                        match panel{
                            "shortcut"=>{
                                let selecting=self.shortcut.selecting();
                                let key=shortcut::name(self.settings.hotkey);
                                ui.vertical_centered(|ui|{
                                    ui.add_space(6.);
                                    let label=if selecting{"Pulsa una tecla…"}else{&key};
                                    let pick=ui.add_sized([220.,54.],egui::Button::new(RichText::new(label).size(20.).color(t.accent)).corner_radius(12.));
                                    if pick.clicked() && !was_selecting{self.shortcut.listen();}
                                    if selecting{ui.label(format!("Actual   {key}     ·     Esc para cancelar"));}
                                    else {ui.label("Haz clic en la tecla para cambiarla.");}
                                });
                                ui.add_space(5.);
                                ui.label("Usa una sola tecla, como A, 1 o F1, para iniciar y detener la grabación.");
                                ui.label(RichText::new("También funciona en otras aplicaciones. Elige una tecla que no uses al jugar o escribir.").color(t.accent));
                                ui.horizontal(|ui|{
                                    if ui.button("Restablecer F8").clicked(){
                                        self.settings.hotkey=shortcut::DEFAULT;
                                        self.shortcut.cancel();changed=true;
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                        if ui.button(if selecting{"Cancelar"}else{"Listo"}).clicked(){close=true;}
                                    });
                                });
                            }
                            "fps"=> {
                                    ui.horizontal(|ui| {for fps in [30,60] {changed|=ui.selectable_value(&mut self.settings.fps,fps,format!("{fps} FPS")).changed();}});
                                    ui.add_space(12.);
                                    ui.horizontal(|ui| {ui.label("Personalizado");changed|=ui.add(egui::DragValue::new(&mut self.settings.fps).range(1..=240).suffix(" fps")).changed();});
                                }
                                "audio"|"mic"=> {
                                    let mic=panel=="mic";
                                    changed|=ui.checkbox(if mic {&mut self.settings.record_mic} else {&mut self.settings.record_system},"Incluir en la grabación").changed();
                                    ui.add_space(8.);
                                    let volume = if mic { &mut self.settings.mic_volume } else { &mut self.settings.pc_volume };
                                    changed |= ui.add(egui::Slider::new(volume,0..=200).suffix(" %").text("Volumen grabado")).changed();
                                    ui.small("100 % mantiene el nivel original. El volumen de Windows se conserva.");ui.separator();
                                    ui.add_space(6.);
                                    let selected=if mic {&mut self.settings.mic_device} else {&mut self.settings.output_device};
                                    changed|=ui.selectable_value(selected,None,"Predeterminado de Windows").changed();
                                    for d in if mic {&self.mic_devices} else {&self.output_devices} {changed|=ui.selectable_value(selected,Some(d.id.clone()),&d.name).changed();}
                                    ui.add_space(8.);
                                    if ui.button("Actualizar dispositivos").clicked() {self.refresh_devices();}
                                }

                            _=>{
                               ui.horizontal(|ui|{
                                   ui.label("Atajo");
                                   if ui.button(format!("  {}  ",shortcut::name(self.settings.hotkey))).on_hover_text("Cambiar tecla").clicked(){next=true;}
                                   ui.small("Inicia y detiene la grabación.");
                               });
                               ui.horizontal(|ui| {
                ui.label("Captura");
                egui::ComboBox::from_id_salt("capture_mode").selected_text(if self.settings.capture_mode == CaptureMode::Window { "Ventana / juego" } else { "Pantalla completa" }).show_ui(ui, |ui| {
                    if ui.selectable_value(&mut self.settings.capture_mode, CaptureMode::Screen, "Pantalla completa").changed() { changed = true; }
                    if ui.selectable_value(&mut self.settings.capture_mode, CaptureMode::Window, "Ventana / juego").changed() {
                        changed = true;
                        self.windows = list_windows();
                        self.last_window_refresh = Instant::now();
                        self.settings.window_hwnd.clear();
                        self.settings.window_title.clear();
                    }
                });
                ui.label("Calidad");
                egui::ComboBox::from_id_salt("quality").selected_text(match self.settings.quality { Quality::Performance => "Rendimiento · menor tamaño", Quality::Ultra => "Ultra · más detalle" }).show_ui(ui, |ui| {
                    if ui.selectable_value(&mut self.settings.quality, Quality::Performance, "Rendimiento · menor tamaño").changed() { changed = true; }
                    if ui.selectable_value(&mut self.settings.quality, Quality::Ultra, "Ultra · más detalle").changed() { changed = true; }
                });
            });
            if self.settings.capture_mode == CaptureMode::Window {
                ui.horizontal(|ui| {
                    if ui.button("↻ Ventanas").clicked() { self.windows = list_windows(); }
                    egui::ComboBox::from_id_salt("window_title").width(365.).selected_text(if self.settings.window_title.is_empty() { "Seleccionar ventana".to_owned() } else { self.settings.window_title.chars().take(46).collect() }).show_ui(ui, |ui| {
                        for window in &self.windows {
                            if ui.selectable_value(&mut self.settings.window_hwnd, window.hwnd.clone(), &window.title).changed() {
                                self.settings.window_title = window.title.clone();
                                changed = true;
                            }
                        }
                    });
                });
                if self.windows.is_empty() {
                    ui.label(egui::RichText::new("Abre el juego. Esta lista se actualiza automáticamente cada 2 s.").size(11.));
                }
                ui.label(egui::RichText::new("La captura por ventana puede no funcionar en juegos exclusivos o protegidos por anti-cheat.").size(11.));
            }
            if let Some(size) = native::estimate(&self.settings) {
                ui.small(size).on_hover_text("Estimación según la resolución y la calidad. El tamaño real varía con el movimiento y el codificador.");
            }
            ui.separator();
            ui.horizontal_wrapped(|ui|{
                ui.label("Codificación H.264");
                changed |= ui.selectable_value(&mut self.settings.compatibility, false, "Automática").on_hover_text("Usa texturas de la GPU cuando sea posible.").changed();
                changed |= ui.selectable_value(&mut self.settings.compatibility, true, "Compatible").on_hover_text("Usa la ruta de captura anterior si la imagen falla. Windows elige el codificador.").changed();
            });
            if self.settings.compatibility {
                changed |= ui.checkbox(&mut self.settings.text_edges, "Reducir bordes de color en texto")
                    .on_hover_text("Corrige letras sobre fondos neutros. Se pausa si detecta mucho movimiento o pocos fondos neutros. Desmárcalo para omitir el análisis.").changed();
            }
            changed |= ui.checkbox(&mut self.settings.protected,"Proteger la grabación en partes de 5 minutos").changed();
            ui.small(if self.settings.protected {"Cada parte se guarda en un MP4 independiente. Si hay un corte, la parte abierta puede perderse."}else{"Se guardará un único MP4. Activa la protección para conservar las partes ya cerradas."});
            ui.separator();

                            }
                        }
                    });
                });
            });
        if close || modal.should_close() {
            self.ui_panel = None;
            self.shortcut.cancel();
        } else if next {
            self.open_panel("shortcut");
        }
        if changed {
            self.persist();
        }
    }
    fn choose_destination(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Selecciona dónde guardar tus videos")
            .set_directory(&self.settings.folder)
            .pick_folder()
        {
            self.set_destination(path);
        }
    }

    fn set_destination(&mut self, path: PathBuf) {
        self.status = match update_destination(&mut self.settings, path, &config_file()) {
            Ok(()) => format!("Próximos videos: {}", self.settings.folder.display()),
            Err(error) => format!("No se cambió el destino. {error}"),
        };
    }
}
