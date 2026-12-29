//! The UGN-owned account, installation and native launch surface.
use super::*;

impl Launcher {
    pub(super) fn ugn_client_card(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let tag = self.selected().cloned();
        let ready = tag.as_deref().is_some_and(backend::is_prepared);
        let configured = account::client_id().is_some();
        let owned = self.owner == Some(true);
        let busy = self.preparing || self.client.is_some() || self.starting_client.is_some();
        let status = if self.preparing {
            self.prepare_fraction.map_or_else(
                || tr("Installing required game files…").to_owned(),
                |fraction| {
                    trf(
                        "Installing required game files… {percent}%",
                        &[("percent", &format!("{:.0}", fraction * 100.0))],
                    )
                },
            )
        } else if !configured {
            tr(account::NOT_CONFIGURED).to_owned()
        } else if !owned {
            tr(account::NEEDS_OWNER).to_owned()
        } else if ready {
            tr("Required files are ready. Play starts the UGN Rust Launcher client.").to_owned()
        } else {
            tr("UGN Rust Launcher will download, verify and prepare the required game files.")
                .to_owned()
        };
        let account = button("ugn-game-account", "Minecraft account", Kind::Secondary, &t)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.go(Page::Accounts);
                cx.notify();
            }));
        let install = button(
            "ugn-required-files",
            if ready {
                "Verify and repair files"
            } else {
                "Install required files"
            },
            Kind::Primary,
            &t,
        );
        let install = if configured && owned && tag.is_some() && !busy {
            install
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    horizon_launcher::preview_play::disable();
                    if let Some(tag) = this.selected().cloned() {
                        this.play_when_prepared = None;
                        this.prepare_version(tag, backend::MinecraftFrom::Install);
                    }
                    cx.notify();
                }))
                .into_any_element()
        } else {
            disabled(install).into_any_element()
        };
        let mut card = div()
            .id("ugn-client-installation")
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap(px(10.))
            .p(px(16.))
            .rounded(px(12.))
            .bg(t.surface)
            .border_1()
            .border_color(t.rule)
            .text_color(t.ink_soft)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.accent)
                    .child(tr("UGN Rust Launcher installation")),
            )
            .child(glass_ui::tabular(div()).child(status))
            .child(tr(
                "Game files are obtained from authorized sources after ownership verification.",
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(account)
                    .child(install),
            );
        // Diagnostic play remains a deliberate developer action, never an account fallback.
        if cfg!(feature = "ugn-dev-harness") && self.bundled_client_selected() && ready && !busy {
            card = card.child(
                button(
                    "ugn-local-diagnostic",
                    "Play local preview",
                    Kind::Ghost,
                    &t,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.play_local_preview();
                    cx.notify();
                })),
            );
        }
        card
    }
}
