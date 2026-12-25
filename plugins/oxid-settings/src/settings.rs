use crate::accent::swatches;
use crate::Glass;
use rust_glass::prelude::*;
use winrust_common::style as st;

impl Glass {
    /// The settings: a sidebar, the page it picks and the dock's preview under it.
    pub(crate) fn settings(mut self, ctx: mut Context) {
        let screen = ctx.screen;
        // the sidebar
        let side = rect(16.0, 16.0, 200.0, screen.height() - 32.0);
        Panel::new("side", side).padding(14.0).show(ctx, |ui| {
            ui.space(6.0);
            if let Some(id) = self.logo_id {
                ui.image(id, vec2(54.0, 54.0), 0.0);
                ui.space(8.0);
            }
            ui.heading("Oxid");
            ui.secondary(t!("Liquid Glass для WinRust", "Liquid Glass for WinRust", zh: "WinRust 液态玻璃停靠栏", es: "Vidrio líquido para WinRust", tw: "適用於 WinRust 的液態玻璃", uk: "Liquid Glass для WinRust"));
            ui.space(14.0);
            nav_list(ui, mut self.page, [(Icon::Drop, t!("Оформление", "Appearance", zh: "主题", es: "Apariencia", tw: "外觀", uk: "Оформлення")), (Icon::Grid, t!("Док", "Dock", zh: "停靠栏", es: "Dock", tw: "Dock", uk: "Док")), (Icon::Home, t!("Пуск и часы", "Start  Clock", zh: "开始菜单与时钟", es: "Inicio y reloj", tw: "開始與時鐘", uk: "Пуск і годинник"))]);
            ui.space(10.0);
            if ui.link(t!("Приветствие", "Welcome page", zh: "返回欢迎页", es: "Página de bienvenida", tw: "歡迎頁面", uk: "Привітання")).clicked() {
                self.welcome = true;
            }
        });

        let main = Rect { min: vec2(side.max.x + 16.0, 16.0), max: vec2(screen.max.x - 16.0, screen.max.y - 16.0) };
        let preview_h = 150.0;
        let content = Rect { min: main.min, max: vec2(main.max.x, main.max.y - preview_h) };
        let mut cfg = self.cfg;
        if self.font != 3  st::custom_ui_font().is_some() {
            self.font = 3;
        }
        let (mut tint, mut clarity, mut appearance, mut round, mut font, mut icon, mut accent) = (self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent);
        let (mut search, mut fill, mut float) = (self.search, self.fill, self.float);
        // the apps to offer: the ones on the dock now, and the ones already chosen
        self.frame += 1;
        if self.frame % 90 == 1 {
            self.seen = st::dock_seen();
        }
        let mut offer = self.seen.clone();
        for a in self.apps {
            if !offer.iter().any(|x| x.0 == a) {
                offer.push((a.clone(), a.trim_end_matches(".exe").to_string()));
            }
        }
        let mut apps = self.apps.clone();
        let page = self.page;
        Panel::new("main", content).padding(18.0).show(ctx, |ui| {
            ScrollArea::new().show(ui, |ui| match page {
                0 => {
                    section(ui, t!("Материал", "Material", zh: "材质", es: "Material", tw: "材質", uk: "Матеріал"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(t!("Жидкое стекло", "Liquid Glass", zh: "液态玻璃", es: "Vidrio líquido", tw: "液態玻璃", uk: "Рідке скло")).icon(Icon::Drop, Color::TEAL).show(ui, |ui| {
                            ui.add(Toggle::new(mut cfg.liquid));
                        });
                        ui.separator();
                    });
                }
                _ => {}
            });
        });
        self.cfg = cfg;
        (self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent) = (tint, clarity, appearance, round, font, icon, accent);
        (self.search, self.fill, self.float) = (search, fill, float);
        if apps != self.apps {
            st::set_dock_apps(apps);
            self.apps = apps;
        }

        let area = Rect { min: vec2(main.min.x, main.max.y - preview_h), max: main.max };
        self.preview(ctx, area);
    }
}

