//! UGN's product destinations reuse the existing account, installation and update controls.
use super::*;

/// Shared by the actual top bars and their layout check: glass scrolls horizontally;
/// blocky themes wrap within the space left beside account controls.
pub(super) fn navigation_container(theme: &Theme) -> Div {
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(4.))
        .when(!theme.glass, |d| d.flex_1().flex_wrap())
}

pub(super) fn navigation_tab(
    _page: Page,
    label: &'static str,
    active: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let id = format!("nav-{label}");
    let tab = if theme.glass {
        glass_ui::nav_tab(id.clone(), tr(label), active, theme)
    } else {
        shell::tab(id.clone(), tr(label), active, theme)
    };
    tab.debug_selector(move || id.clone())
}

fn page(id: &'static str, title: &'static str, description: &'static str, theme: &Theme) -> Div {
    div()
        .debug_selector(move || id.into())
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(page_header(title, description, theme))
}

fn note(text: &'static str, theme: &Theme) -> Div {
    div().text_color(theme.muted).child(tr(text).to_string())
}

fn link(id: &'static str, title: &'static str, url: String, theme: &Theme) -> Stateful<Div> {
    button(id, title, Kind::Secondary, theme).on_click(move |_, _, cx| cx.open_url(&url))
}

impl Launcher {
    pub(super) fn preview_installations_page(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let rows = self.instance_items(|name| shell::heading(name, &t), cx);
        page(
            "ugn-page-installations",
            "Installations",
            "Choose an installation, create another, or manage its game version and folder.",
            &t,
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    button(
                        "ugn-new-installation",
                        "New installation",
                        Kind::Primary,
                        &t,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.open_instance_dialog(None);
                        cx.notify();
                    })),
                )
                .child(
                    button(
                        "ugn-installation-edit",
                        "Edit selected installation",
                        Kind::Secondary,
                        &t,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        if let Some(instance) = this.selected_instance().cloned() {
                            this.open_instance_sheet(instance, glass_sheet::SheetTab::General);
                        }
                        cx.notify();
                    })),
                )
                .child(
                    button("ugn-installation-versions", "Versions", Kind::Ghost, &t).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.go(Page::Versions);
                            cx.notify();
                        }),
                    ),
                ),
        )
        .children(rows)
    }

    pub(super) fn preview_accounts_page(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let accounts = if t.glass {
            self.glass_account(cx)
        } else {
            self.account_rows(cx).0
        };
        page(
            "ugn-page-accounts",
            "Accounts",
            "UGN profile identity and the compatibility account have separate purposes.",
            &t,
        )
        .child(accounts)
        .child(self.online_provider_card(online_provider_ui::Placement::Home, cx))
    }

    pub(super) fn preview_updates_page(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        page(
            "ugn-page-updates",
            "Updates",
            "Check official UGN releases and choose when to install a complete update.",
            &t,
        )
        .child(self.ugn_launcher_update_bar(cx))
        .child(note(
            "Update launcher opens the verified release link in your browser. Save and quit the game and close the launcher before running the installer. Worlds and account data remain separate from program files.",
            &t,
        ))
        .child(link(
            "ugn-all-releases",
            "Release notes and downloads",
            horizon_addresses::UGN_LAUNCHER_RELEASES.into(),
            &t,
        ))
    }

    pub(super) fn preview_news_page(&self) -> Div {
        let t = self.theme;
        page(
            "ugn-page-news",
            "News",
            "Published preview changes and the current platform status.",
            &t,
        )
        .child(markdown::render(include_str!("../assets/ugn-news.md"), &t))
        .child(link(
            "ugn-news-releases",
            "Release notes and downloads",
            horizon_addresses::UGN_LAUNCHER_RELEASES.into(),
            &t,
        ))
    }

    pub(super) fn preview_support_page(&self) -> Div {
        let t = self.theme;
        page(
            "ugn-page-support",
            "Support",
            "Installation help, game logs and reproducible issue reports.",
            &t,
        )
        .child(note(
            "Keep backups before testing a preview. For a failed download, check your connection and free space, then retry setup. Use the complete package if the client or runtime is missing.",
            &t,
        ))
        .child(note(
            "Include the preview version, Windows and graphics details, the action that failed and its error message. Remove account identifiers, access tokens and private paths before sharing logs. Never share passwords or device codes.",
            &t,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(link("ugn-install-help", "Installation help", horizon_addresses::UGN_LAUNCHER_SUPPORT.into(), &t))
                .child(link("ugn-report-issue", "Report an issue", backend::issues_url(), &t))
                .child(button("ugn-support-logs", "Open game logs", Kind::Secondary, &t).on_click(|_, _, cx| {
                    let dir = backend::logs_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    glass_toast::open(cx, &dir);
                })),
        )
    }

    pub(super) fn preview_about_page(&self) -> Div {
        let t = self.theme;
        page(
            "ugn-page-about",
            "About",
            "Developed by UGN Studios from the Horizon foundation.",
            &t,
        )
        .child(glass_ui::tabular(div()).child(trf(
            "UGN Worlds Launcher {version}",
            &[("version", horizon_launcher::launcher_updates::CURRENT_VERSION)],
        )))
        .child(note(
            "Horizon Team and contributor credits, LGPL-3.0-or-later, earlier MIT grants and third-party notices remain included. UGN branding does not replace those licenses.",
            &t,
        ))
        .child(note("Not an official Minecraft product. Not affiliated with Mojang or Microsoft.", &t))
        .child(link("ugn-about-source", "Source and credits", horizon_addresses::UGN_SOURCE.into(), &t))
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, WindowAppearance};

    struct Navigation {
        page: Page,
        visits: Vec<Page>,
        glass: bool,
        strip: nav_strip::NavStrip,
    }

    impl Render for Navigation {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut t = theme::from_settings(&Settings::default(), WindowAppearance::Dark);
            t.glass = self.glass;
            // Match Launcher::render's frame lifecycle: hover-back identities are
            // numbered within each frame, so failing to reset them creates new
            // hovered elements on every redraw and prevents the test from parking.
            glass_ui::set_on(t.glass);
            glass_ui::set_light(!t.dark);
            glass_ui::set_look(t.look);
            // Layout and activation are checked in the supported reduced-motion
            // mode; motion itself has separate tests and must not drive this clock.
            cx.set_reduce_motion(true);
            let tabs = navigation_container(&t).children(Page::in_top_bar(true).map(
                |(page, label, _)| {
                    navigation_tab(page, label, self.page == page, &t).on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.page = page;
                            this.visits.push(page);
                            cx.notify();
                        },
                    ))
                },
            ));
            let navigation = if self.glass {
                self.strip.render(tabs, &t, true, window)
            } else {
                tabs
            };
            // Conservatively reserve half the minimum 960px window for edition,
            // search and account controls, as the production top bar does.
            div()
                .debug_selector(|| "ugn-nav-viewport".into())
                .w(px(480.))
                .child(navigation)
        }
    }

    #[gpui::test]
    async fn all_nine_product_destinations_are_clickable_without_upstream_promotions(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| Navigation {
            page: Page::Play,
            visits: Vec::new(),
            glass: true,
            strip: nav_strip::NavStrip::default(),
        });
        window.run_until_parked();
        let expected = [
            ("nav-Play", Page::Play),
            ("nav-Installations", Page::Installations),
            ("nav-Servers", Page::Servers),
            ("nav-Accounts", Page::Accounts),
            ("nav-Settings", Page::Settings),
            ("nav-Updates", Page::Updates),
            ("nav-News", Page::News),
            ("nav-Support", Page::Support),
            ("nav-About", Page::About),
        ];
        for glass in [true, false] {
            view.update(window, |view, cx| {
                view.glass = glass;
                view.visits.clear();
                view.strip = nav_strip::NavStrip::default();
                cx.notify();
            });
            window.run_until_parked();
            for (selector, page) in expected {
                reveal(window, selector, glass);
                let bounds = window.debug_bounds(selector).unwrap();
                let viewport = window.debug_bounds("ugn-nav-viewport").unwrap();
                assert!(
                    bounds.left() >= viewport.left()
                        && bounds.right() <= viewport.right()
                        && bounds.top() >= viewport.top()
                        && bounds.bottom() <= viewport.bottom(),
                    "{selector} escapes the navigation viewport"
                );
                window.simulate_click(bounds.center(), Default::default());
                window.run_until_parked();
                view.read_with(window, |view, _| assert_eq!(view.page, page));
            }
            reveal(window, "nav-Play", glass);
            let play = window.debug_bounds("nav-Play").unwrap();
            window.simulate_click(play.center(), Default::default());
            window.run_until_parked();
            view.read_with(window, |view, _| {
                assert_eq!(view.page, Page::Play);
                assert_eq!(
                    view.visits,
                    expected
                        .map(|(_, page)| page)
                        .into_iter()
                        .chain([Page::Play])
                        .collect::<Vec<_>>()
                );
            });
            assert!(window.debug_bounds("nav-Shop").is_none());
            assert!(window.debug_bounds("nav-Wardrobe").is_none());
        }
    }

    fn reveal(window: &mut gpui::VisualTestContext, selector: &'static str, glass: bool) {
        if !glass {
            return;
        }
        for _ in 0..30 {
            let tab = window.debug_bounds(selector).unwrap();
            let viewport = window.debug_bounds("ugn-nav-viewport").unwrap();
            let left = window
                .debug_bounds("nav-scroll-left")
                .map_or(viewport.left(), |a| a.right() + px(4.));
            let right = window
                .debug_bounds("nav-scroll-right")
                .map_or(viewport.right(), |a| a.left() - px(4.));
            if tab.left() >= left && tab.right() <= right {
                return;
            }
            // Exercise the controls offered to mouse users: synthetic wheel
            // events do not establish that the visible chevrons can reveal a tab.
            let arrow_selector = if tab.right() > right {
                "nav-scroll-right"
            } else {
                "nav-scroll-left"
            };
            let arrow = window.debug_bounds(arrow_selector).unwrap_or_else(|| {
                panic!("{selector} is clipped without a {arrow_selector} control")
            });
            assert!(
                arrow.left() >= viewport.left()
                    && arrow.right() <= viewport.right()
                    && arrow.top() >= viewport.top()
                    && arrow.bottom() <= viewport.bottom(),
                "{arrow_selector} escapes the navigation viewport"
            );
            window.simulate_click(arrow.center(), Default::default());
            window.run_until_parked();
        }
        panic!("{selector} could not be revealed by the production navigation chevrons");
    }
}
