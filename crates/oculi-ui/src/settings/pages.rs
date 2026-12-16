//! What each section of Settings holds.

use gpui::{AnyElement, Context, FontWeight, div, img, prelude::*, px};
use oculi_plugin::{Action, Model};

use super::{
    Settings,
    controls::{FOOTNOTE, Group, button, detail, value},
    theme::Theme,
};
use crate::host::ModelState;

const HOME_PAGE: &str = "https://github.com/Corporis/Oculi";

impl Settings {
    pub(super) fn general(&self, theme: Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let allowed = (self.info.can_capture)();
        let said = if allowed { "已允许" } else { "未允许，现在不能截屏" };
        let open = button("open-privacy", "打开系统设置", theme, cx, |this, _| {
            (this.info.open_capture_settings)();
        });
        let mut access = Group::new("权限").row(detail("屏幕录制", said, theme).child(open));
        if !allowed {
            access = access.warning(
                "在“隐私与安全性 › 录屏与系统录音”里打开 Oculi，再重新启动 Oculi。\
                 如果开关已经打开，先把 Oculi 从列表里移除，再重新添加。",
            );
        }
        let shortcuts =
            self.info.shortcuts.iter().fold(Group::new("快捷键"), |group, (name, keys)| {
                group.row(value(*name, *keys, theme))
            });
        vec![access.render(theme), shortcuts.render(theme)]
    }

    /// The models plugins can use, under the action each is for.
    pub(super) fn models(&self, theme: Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let wanted: Vec<_> = self.wanted().collect();
        wanted
            .into_iter()
            .map(|(action, model)| self.model(action, model, theme, cx).render(theme))
            .collect()
    }

    fn model(
        &self,
        action: &'static Action,
        model: &'static Model,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Group {
        let size = megabytes(model.bytes());
        let state = self.host.model(model);
        let said = match &state {
            ModelState::Absent | ModelState::Failed(_) => format!("{size} MB · 未下载"),
            ModelState::Downloading(got) => format!("下载中 {} / {size} MB", megabytes(*got)),
            ModelState::Installed => format!("{size} MB · 已下载，识别时使用"),
        };
        let (id, word) = match &state {
            ModelState::Absent => ("download", "下载"),
            ModelState::Failed(_) => ("download", "重试"),
            ModelState::Downloading(_) => ("cancel", "取消"),
            ModelState::Installed => ("delete", "删除"),
        };
        let act = button(id, word, theme, cx, move |this, cx| {
            match id {
                "download" => this.download(model, cx),
                "cancel" => this.host.cancel(model),
                _ => this.host.delete(model),
            }
            cx.notify();
        });
        let group = Group::new(action.label)
            .row(detail(model.label, said, theme).child(act))
            .note(model.note);
        match state {
            ModelState::Failed(why) => group.warning(why),
            _ => group,
        }
    }

    pub(super) fn about(&self, theme: Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let quiet = |text: String| div().text_color(theme.secondary).child(text);
        let heading = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .pt(px(8.0))
            .child(img(self.info.logo.clone()).size(px(88.0)))
            .child(div().text_size(px(20.0)).font_weight(FontWeight::SEMIBOLD).child("Oculi"))
            .child(quiet(format!("版本 {}", self.info.version)).text_size(px(FOOTNOTE)))
            .child(quiet("截屏、识字、贴图，都在本机完成。".into()).pt(px(4.0)));
        let site = button("site", "打开", theme, cx, |_, cx| cx.open_url(HOME_PAGE));
        let facts = Group::untitled()
            .row(detail("离线运行", "只在你点下载模型时联网，截图不会上传", theme))
            .row(detail("项目主页", "github.com/Corporis/Oculi", theme).child(site));
        vec![heading.into_any_element(), facts.render(theme)]
    }
}

fn megabytes(bytes: u64) -> u64 {
    (bytes + 500_000) / 1_000_000
}
