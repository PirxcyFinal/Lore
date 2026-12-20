use super::*;

const REPO: &str = "https://github.com/PirxcyFinal/Lore";

impl App {
    pub(super) fn check_update(&mut self, ctx: &egui::Context, manual: bool) {
        if !self.checking_update {
            self.checking_update = true;
            self.call(ctx, move || Reply::CheckedUpdate { manual, result: changelog::check() });
        }
    }

    pub(super) fn about(&mut self, ui: &mut Ui) {
        head(ui, tr!("About"), &format!("Lore {VERSION} · {}", tr!("Macros for Roblox Rivals")), 0.0, |_| {});
        egui::ScrollArea::vertical().id_salt("about").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(update) = &self.available_update {
                card(ui, |ui| {
                    ui.heading(tr!("Version {version} is out", version = update.version));
                    ui.hyperlink_to(tr!("Update to Lore {version}", version = update.version), update.url());
                    if update.news.is_empty() {
                        ui.label(tr!("See the release page for details."));
                    } else {
                        versions(ui, &update.news);
                    }
                });
                ui.add_space(12.0);
            }
            card(ui, |ui| {
                ui.heading(tr!("What is new"));
                ui.add_space(4.0);
                if self.checking_update {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr!("Check for updates"));
                    });
                } else if button(ui, Some(Icon::Repeat), tr!("Check for updates"), Kind::Plain).clicked() {
                    self.check_update(ui.ctx(), true);
                }
                ui.add_space(8.0);
                if let Some((current, earlier)) = self.changelog.split_first() {
                    versions(ui, std::slice::from_ref(current));
                    if !earlier.is_empty() {
                        egui::CollapsingHeader::new(tr!("Earlier versions")).show(ui, |ui| versions(ui, earlier));
                    }
                }
            });
            ui.add_space(12.0);
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.hyperlink_to("pirxcy · GitHub", REPO);
                    ui.hyperlink_to(tr!("Releases"), api::RELEASES);
                    ui.hyperlink_to("MIT", format!("{REPO}/blob/main/LICENSE"));
                });
            });
        });
    }

    /// Once the notice has cleared, show the changes the player hasn't seen yet.
    pub(super) fn news_dialog(&mut self, ctx: &egui::Context) -> bool {
        if self.news.is_empty() {
            return false;
        }
        let dialog = egui::Modal::new(Id::new("release news"))
            .frame(Frame::new().fill(CARD).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(16).inner_margin(Margin::same(22)))
            .show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 72.0).min(580.0));
                ui.heading(tr!("What is new"));
                ui.label(RichText::new(format!("Lore {VERSION}")).color(MUTED));
                ui.add_space(10.0);
                egui::ScrollArea::vertical().id_salt("news").max_height((ctx.screen_rect().height() - 180.0).clamp(100.0, 360.0)).show(ui, |ui| {
                    versions(ui, &self.news);
                });
                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| button(ui, Some(Icon::Check), tr!("Got it"), Kind::Primary).clicked()).inner
            });
        if dialog.inner || dialog.should_close() {
            self.saved.seen_news = Some(VERSION.into());
            self.news.clear();
            return true;
        }
        false
    }
}

fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    Frame::new().fill(CARD).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(14).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        contents(ui);
    });
}

fn versions(ui: &mut Ui, list: &[changelog::Version]) {
    for version in list {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("v{}", version.version)).size(17.0).strong());
            if !version.date.is_empty() {
                ui.label(RichText::new(&version.date).color(MUTED));
            }
        });
        for change in &version.changes {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("•").color(MUTED));
                ui.add(egui::Label::new(change).wrap());
            });
        }
        ui.add_space(8.0);
    }
}
