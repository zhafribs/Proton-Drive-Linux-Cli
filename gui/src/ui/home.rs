//! Home: the status hero, three honest metrics, a compact activity preview,
//! and the actions people actually use.

use super::{AppCtx, Dialog, activity, cloud, settings::Draft, widgets};
use crate::i18n::rt;
use crate::i18n::{TrUi, t};
use crate::{health, service, util};
use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeAction {
    Login,
    SyncNow,
    OpenFolder,
    Resume,
    OpenSettings,
    OpenActivity,
}

pub struct HomeView<'a> {
    pub ctx: &'a AppCtx,
    pub draft: &'a Draft,
    pub active: bool,
    pub paused_by_user: bool,
    pub status: health::UiStatus,
    pub logged_in: bool,
    pub sub_override: &'a Option<(String, f64)>,
    pub changes: &'a [crate::journal::ChangeRow],
    pub stats: Option<(u64, u64)>,
    pub dialog: &'a mut Option<Dialog>,
    pub now: f64,
    pub actions: &'a mut Vec<HomeAction>,
}

impl HomeView<'_> {
    fn ui_status(&self) -> health::UiStatus {
        self.status
    }

    fn logged_in(&self) -> bool {
        self.logged_in
    }

    fn now(&self) -> f64 {
        self.now
    }

    fn action_login(&mut self) {
        self.actions.push(HomeAction::Login);
    }

    fn action_sync_now(&mut self) {
        self.actions.push(HomeAction::SyncNow);
    }

    fn action_open_folder(&mut self) {
        self.actions.push(HomeAction::OpenFolder);
    }

    fn action_resume(&mut self) {
        self.actions.push(HomeAction::Resume);
    }
}

pub fn draw(app: &mut HomeView, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .id_salt("home-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            draw_inner(app, ui);
            widgets::scroll_focused_into_view(ui);
        });
}

fn draw_inner(app: &mut HomeView, ui: &mut egui::Ui) {
    let status = app.ui_status();
    let (title, _) = health::status_text(status);
    let key = status.key();
    let logged_in = app.logged_in();
    let needs_login = status == health::UiStatus::NeedsLogin;
    let signed_out = status == health::UiStatus::SignedOut;
    let signing_in = status == health::UiStatus::SigningIn;

    page_head(app, ui, logged_in, needs_login, signed_out, signing_in);

    let animate = app.ctx.prefs.motion_enabled();
    ui.add_space(14.0);
    widgets::card(ui, None, |ui| {
        ui.horizontal(|ui| {
            widgets::status_orb(ui, key, animate);
            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.label(rt(title).strong().size(20.0));
                let sub = if logged_in
                    && let Some((text, at)) = &app.sub_override
                {
                    if app.now() < *at {
                        text.clone()
                    } else {
                        health::hero_sub(status, &app.ctx.health)
                    }
                } else {
                    health::hero_sub(status, &app.ctx.health)
                };
                ui.label(rt(sub).size(12.5).weak());

                if (signed_out || needs_login) && !signing_in {
                    let local = app.ctx.conf
                        .get("PROTON_SYNC_LOCAL")
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .unwrap_or_else(|| "~/ProtonDrive".to_string());
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            rt("Files will sync to")
                                .size(11.5)
                                .weak(),
                        );
                        ui.label(
                            rt(widgets::elide_middle(&local, 48))
                                .size(11.5)
                                .strong(),
                        )
                        .on_hover_text(&local);
                        let change = ui
                            .tsmall_button("Change")
                            .on_hover_text("Opens Settings > General.");
                        change.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                "Change sync folder",
                            )
                        });
                        if change.clicked() {
                            app.actions.push(HomeAction::OpenSettings);
                        }
                    });
                }

                if app.ctx.health.audit_pending == Some(true) {
                    let note = if app.ctx.health.audit_phase.as_deref() == Some("error") {
                        "Background check failed - deletes and existing-file edits stay held for safety."
                    } else {
                        "Deletes and edits to existing files are held until the background check finishes."
                    };
                    ui.label(rt(note).size(11.5).weak());
                }
                if status == health::UiStatus::DeletesHeld {
                    if app.ctx.health.deletes_wipe_guard {
                        ui.label(
                            rt(t("Nothing will be deleted while one side looks empty. Restore the \
                                 folder or fix the sync path, then check again."))
                            .size(11.5)
                            .weak(),
                        );
                    } else if widgets::secondary_button_hint(
                        ui,
                        "Review and allow once",
                        "Review the files that would be removed, then approve this batch only.",
                    ) {
                        *app.dialog = Some(Dialog::ConfirmHeldDeletes {
                            local: app.ctx.health.deletes_held_local,
                            cloud: app.ctx.health.deletes_held_cloud,
                            local_digest: app.ctx.health.deletes_held_local_digest.clone().unwrap_or_default(),
                            cloud_digest: app.ctx.health.deletes_held_cloud_digest.clone().unwrap_or_default(),
                            sample: app.ctx.health.deletes_held_sample.clone(),
                        });
                    }
                }
                if app.ctx.health.transfer_active == Some(true)
                    && app.ctx.health.transfer_total.unwrap_or(0) > 0
                {
                    let done = app.ctx.health.transfer_done.unwrap_or(0) as f32;
                    let total = app.ctx.health.transfer_total.unwrap_or(0) as f32;
                    ui.add_space(4.0);
                    ui.label(
                        rt(format!(
                            "Transferring {} / {} files",
                            app.ctx.health.transfer_done.unwrap_or(0),
                            app.ctx.health.transfer_total.unwrap_or(0)
                        ))
                        .size(11.5)
                        .weak(),
                    );
                    ui.add(
                        egui::ProgressBar::new(done / total.max(1.0))
                            .desired_width(220.0)
                            .show_percentage(),
                    );
                    for q in app.ctx.health.queue.iter().take(5) {
                        let (glyph, rel) = match q.split_once(':') {
                            Some(("up", r)) => ("\u{2191}", r),
                            Some(("down", r)) => ("\u{2193}", r),
                            _ => ("\u{b7}", q.as_str()),
                        };
                        let name = rel.rsplit('/').next().unwrap_or(rel);
                        ui.label(
                            rt(format!("{glyph} {name}"))
                                .size(11.0)
                                .weak(),
                        );
                    }
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                widgets::status_pill(ui, key, health::short_label(key));
            });
        });
    });

    ui.add_space(12.0);
    if logged_in {
        metrics(app, ui);
        ui.add_space(12.0);
        cloud_storage(app, ui);
        ui.add_space(12.0);
    }

    let full = ui.available_width();
    if full < 640.0 {
        if activity::draw_preview(
            app.changes,
            ui,
            crate::i18n::tr("Recent activity", "Aktiviti terkini"),
            4,
        ) {
            app.actions.push(HomeAction::OpenActivity);
        }
        ui.add_space(12.0);
        sync_details(app, ui);
    } else {
        ui.horizontal_top(|ui| {
            let left = (full * 0.60).max(340.0);
            let right = (full - left - 14.0).max(230.0);
            ui.allocate_ui_with_layout(
                egui::vec2(left, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    if activity::draw_preview(
                        app.changes,
                        ui,
                        crate::i18n::tr("Recent activity", "Aktiviti terkini"),
                        4,
                    ) {
                        app.actions.push(HomeAction::OpenActivity);
                    }
                },
            );
            ui.add_space(14.0);
            ui.allocate_ui_with_layout(
                egui::vec2(right, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| sync_details(app, ui),
            );
        });
    }
}

fn page_head(
    app: &mut HomeView,
    ui: &mut egui::Ui,
    logged_in: bool,
    needs_login: bool,
    signed_out: bool,
    signing_in: bool,
) {
    ui.horizontal(|ui| {
        widgets::page_title(ui, crate::i18n::tr("Home", "Utama"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if signing_in {
                ui.label(
                    rt(crate::i18n::tr(
                        "Signing in\u{2026}",
                        "Sedang log masuk\u{2026}",
                    ))
                    .weak(),
                );
            } else if signed_out || needs_login {
                let label = if needs_login {
                    crate::i18n::tr("  Sign in again", "  Log masuk semula")
                } else {
                    crate::i18n::tr("  Sign in", "  Log masuk")
                };
                if widgets::primary_button_hint(
                    ui,
                    label,
                    "Sign in with your Proton account to start syncing.",
                ) {
                    app.action_login();
                }
            } else if logged_in {
                if app.active
                    && widgets::primary_button_hint(
                        ui,
                        crate::i18n::tr("  Sync now", "  Segerak sekarang"),
                        "Run a full check now.",
                    )
                {
                    app.action_sync_now();
                }
                if widgets::secondary_button_hint(
                    ui,
                    crate::i18n::tr("  Open local folder", "  Buka folder tempatan"),
                    "Open your Proton Drive folder in the file manager.",
                ) {
                    app.action_open_folder();
                }
                let pause_label = if app.active {
                    crate::i18n::tr("  Pause", "  Jeda")
                } else if app.paused_by_user {
                    crate::i18n::tr("  Resume", "  Sambung")
                } else {
                    crate::i18n::tr("  Start syncing", "  Mula menyegerak")
                };
                let pause_hint = if app.active {
                    "Pause syncing: pick 15 minutes, 1 hour, or until you resume."
                } else if app.paused_by_user {
                    "Resume syncing."
                } else {
                    "Start the sync engine."
                };
                if widgets::secondary_button_hint(ui, pause_label, pause_hint) {
                    if app.active {
                        *app.dialog = Some(Dialog::PauseMenu);
                    } else {
                        app.action_resume();
                    }
                }
            }
        });
    });
}

fn metrics(app: &HomeView, ui: &mut egui::Ui) {
    let files = app
        .stats
        .map(|(f, _)| util::thousands(f))
        .unwrap_or_else(|| "\u{2014}".to_string());
    let bytes = app
        .stats
        .map(|(_, b)| service::human_size(b))
        .unwrap_or_else(|| "\u{2014}".to_string());
    let last = app
        .ctx
        .health
        .last_audit_dt()
        .map(|dt| util::rel_time(Some(dt)))
        .unwrap_or_else(|| "Not yet".to_string());

    ui.columns(3, |cols| {
        widgets::metric(
            &mut cols[0],
            crate::i18n::tr("Files", "Fail"),
            &files,
            crate::i18n::tr("In your sync folder", "Dalam folder segerak anda"),
        );
        widgets::metric(
            &mut cols[1],
            crate::i18n::tr("On disk", "Pada cakera"),
            &bytes,
            crate::i18n::tr("Local copy", "Salinan tempatan"),
        );
        widgets::metric(
            &mut cols[2],
            crate::i18n::tr("Last check", "Semakan terakhir"),
            &last,
            crate::i18n::tr("Background audit", "Audit latar belakang"),
        );
    });
}

fn cloud_storage(app: &HomeView, ui: &mut egui::Ui) {
    let quota = cloud::quota_usage(&app.ctx.paths.state_dir.join("quota.json"));
    widgets::card(
        ui,
        Some(crate::i18n::tr("Cloud storage", "Storan awan")),
        |ui| {
            let Some((used, total, drive, photos, fetched)) = quota else {
                ui.label(
                    rt(if app.active {
                        crate::i18n::tr(
                            "Waiting for the sync service to report your storage quota.",
                            "Menunggu perkhidmatan segerak melaporkan kuota storan anda.",
                        )
                    } else {
                        crate::i18n::tr(
                            "Start syncing to load your cloud storage quota.",
                            "Mulakan penyegerakan untuk memuatkan kuota storan awan anda.",
                        )
                    })
                    .size(12.0)
                    .weak(),
                );
                if let Some((drive_bytes, _, _)) =
                    cloud::snapshot_usage(&app.ctx.paths.snapshot_file)
                {
                    ui.add_space(6.0);
                    ui.label(
                        rt(format!(
                            "Drive data seen by the last walk: {}",
                            service::human_size(drive_bytes)
                        ))
                        .size(11.5)
                        .weak(),
                    );
                }
                return;
            };
            let free = total.saturating_sub(used);
            let ratio = if total == 0 {
                0.0
            } else {
                (used as f32 / total as f32).clamp(0.0, 1.0)
            };
            // Photos live in a volume of their own, so a single "Drive" figure
            // covered both and never tallied with the Drive folder.
            let split = if photos > 0 {
                format!(
                    "Drive {} \u{b7} Photos {}",
                    service::human_size(drive),
                    service::human_size(photos)
                )
            } else {
                format!("Drive {}", service::human_size(drive))
            };
            ui.columns(2, |cols| {
                storage_stat(&mut cols[0], "Used", &service::human_size(used), &split);
                storage_stat(
                    &mut cols[1],
                    "Free",
                    &service::human_size(free),
                    &format!("of {}", service::human_size(total)),
                );
            });
            ui.add_space(8.0);
            ui.add(
                egui::ProgressBar::new(ratio)
                    .desired_width(ui.available_width())
                    .text(format!("{:.1}%", ratio * 100.0)),
            );
            ui.add_space(5.0);
            let updated = chrono::DateTime::parse_from_rfc3339(&fetched)
                .map(|dt| util::rel_time(Some(dt)))
                .unwrap_or_default();
            let detail = if updated.is_empty() {
                format!(
                    "{} of {} used \u{b7} shared across Proton apps",
                    service::human_size(used),
                    service::human_size(total)
                )
            } else {
                format!(
                    "{} of {} used \u{b7} shared across Proton apps \u{b7} updated {updated}",
                    service::human_size(used),
                    service::human_size(total)
                )
            };
            ui.label(rt(detail).size(11.5).weak());
        },
    );
}

fn storage_stat(ui: &mut egui::Ui, label: &str, value: &str, sub: &str) {
    ui.label(rt(label).size(11.5).weak());
    ui.add_space(2.0);
    ui.label(rt(value).strong().size(20.0));
    ui.label(rt(sub).size(11.0).weak());
}

fn sync_details(app: &mut HomeView, ui: &mut egui::Ui) {
    let next = app
        .ctx
        .health
        .next_poll_dt()
        .map(next_check_label)
        .unwrap_or_else(|| "Not scheduled".to_string());
    let cloud_walk = cloud::snapshot_usage(&app.ctx.paths.snapshot_file)
        .and_then(|(_, _, ts)| chrono::DateTime::from_timestamp(ts as i64, 0))
        .map(|dt| util::rel_time(Some(dt.fixed_offset())))
        .unwrap_or_else(|| "Not yet".to_string());
    let engine = app
        .ctx
        .health
        .build
        .clone()
        .unwrap_or_else(|| crate::GUI_VERSION.to_string());
    let remote = if app.draft.remote.is_empty() {
        "\u{2014}".to_string()
    } else {
        app.draft.remote.clone()
    };
    let interval = app
        .ctx
        .health
        .interval
        .filter(|s| *s > 0)
        .map(interval_label)
        .unwrap_or_else(|| "\u{2014}".to_string());

    widgets::card(
        ui,
        Some(crate::i18n::tr("Sync details", "Butiran segerak")),
        |ui| {
            detail_row(
                ui,
                crate::i18n::tr("Next check", "Semakan seterusnya"),
                &next,
            );
            detail_row(
                ui,
                crate::i18n::tr("Cloud walk", "Laluan awan"),
                &cloud_walk,
            );
            detail_row(ui, crate::i18n::tr("App build", "Binaan aplikasi"), &engine);
            detail_row(ui, crate::i18n::tr("Remote folder", "Folder jauh"), &remote);
            detail_row(
                ui,
                crate::i18n::tr("Check interval", "Selang semakan"),
                &interval,
            );
        },
    );
}

fn detail_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(rt(label).size(11.5).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(rt(value).size(12.0).strong()).truncate());
        });
    });
    ui.add_space(7.0);
}

fn interval_label(secs: u64) -> String {
    if secs.is_multiple_of(3600) {
        format!("Every {} h", secs / 3600)
    } else if secs.is_multiple_of(60) {
        format!("Every {} min", secs / 60)
    } else {
        format!("Every {secs} s")
    }
}

fn next_check_label(dt: chrono::DateTime<chrono::FixedOffset>) -> String {
    let secs = (dt - chrono::Utc::now().fixed_offset()).num_seconds();
    next_check_text(secs)
}

fn next_check_text(secs: i64) -> String {
    if secs <= 0 {
        "Due now".to_string()
    } else if secs < 60 {
        format!("in {secs}s")
    } else if secs < 3600 {
        format!("in {}m", secs / 60)
    } else if secs < 86_400 {
        format!("in {}h {}m", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("in {}d {}h", secs / 86_400, (secs % 86_400) / 3600)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_check_reads_as_a_countdown() {
        assert_eq!(next_check_text(-1), "Due now");
        assert_eq!(next_check_text(0), "Due now");
        assert_eq!(next_check_text(30), "in 30s");
        assert_eq!(next_check_text(300), "in 5m");
        assert_eq!(next_check_text(3900), "in 1h 5m");
        assert_eq!(next_check_text(90_000), "in 1d 1h");
    }
}
