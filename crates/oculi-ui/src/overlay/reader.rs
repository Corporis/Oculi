//! What a plugin made of the selection: its text, picked right on the
//! picture, and the strip under the selection that goes with it.

use gpui::Task;
use oculi_plugin::{Model, Output};

use super::*;
use crate::{host::ModelState, reading::Reading};

/// How often a download's progress is redrawn.
pub(super) const DOWNLOAD_REDRAW: Duration = Duration::from_millis(200);
pub(super) const STRIP: f32 = theme::BAR;

pub(super) enum State {
    Working,
    Done(Reading),
    Failed(String),
}

/// An action's run on the selection. Escape, markup or another selection
/// ends it.
pub(super) struct Reader {
    action: PluginAction,
    /// The selection it was made from.
    of: Rect,
    pub state: State,
    /// The run in progress; dropping it stops it.
    pub run: Option<Task<()>>,
    /// Redraws while the model is arriving.
    watch: Option<Task<()>>,
}

impl Reader {
    pub fn is_of(&self, selection: Rect) -> bool {
        self.of == selection
    }

    pub fn reading(&self) -> Option<&Reading> {
        match &self.state {
            State::Done(reading) => Some(reading),
            _ => None,
        }
    }

    fn reading_mut(&mut self) -> Option<&mut Reading> {
        match &mut self.state {
            State::Done(reading) => Some(reading),
            _ => None,
        }
    }

    fn picked(&self) -> Option<String> {
        self.reading()?.picked()
    }

    fn finish(&mut self, result: Result<Output, String>) {
        self.state = match result {
            Ok(Output::Text(text)) => State::Done(Reading::new(text)),
            Err(why) => State::Failed(why),
        };
        self.run = None;
    }
}

// Running.
impl Overlay {
    /// Run `action` on the selection, as it looks.
    pub(super) fn run(&mut self, action: PluginAction, cx: &mut Context<Self>) {
        self.ann.settle();
        self.ann.selected = None;
        self.annotating = false;
        self.note = None;
        self.all_formats = None;
        let Some(image) = self.selected_image() else { return };
        let running = self.host.clone().run(action, image, cx);
        let run = cx.spawn(async move |this, cx| {
            let result = running.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(reader) = &mut this.reader {
                    reader.finish(result);
                }
                cx.notify();
            });
        });
        let of = self.selection.rect();
        self.reader =
            Some(Reader { action, of, state: State::Working, run: Some(run), watch: None });
        // One may be going since an earlier capture.
        self.watch_download(cx);
        cx.notify();
    }

    /// Enter: take the text there is, else run the action that answers to
    /// it, else copy the image.
    pub(super) fn enter(&mut self, cx: &mut Context<Self>) {
        if self.reader.is_some() {
            return self.take_text(cx);
        }
        match self.actions.iter().find(|a| a.action.on_enter) {
            Some(action) => self.run(*action, cx),
            None => self.copy(cx),
        }
    }

    /// ⌘C: the text picked, else the image.
    pub(super) fn copy_picked(&mut self, cx: &mut Context<Self>) {
        match self.reader.as_ref().and_then(Reader::picked) {
            Some(text) => self.finish_with(text, cx),
            None => self.copy(cx),
        }
    }

    /// Copy the text picked, or all of it.
    fn take_text(&mut self, cx: &mut Context<Self>) {
        let Some(reading) = self.reader.as_ref().and_then(Reader::reading) else { return };
        if !reading.text().is_empty() {
            let text = reading.picked().unwrap_or_else(|| reading.text().joined());
            self.finish_with(text, cx);
        }
    }

    fn finish_with(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.finish(Outcome::Cancel, cx);
    }
}

// Models.
impl Overlay {
    pub(super) fn download(&mut self, model: &'static Model, cx: &mut Context<Self>) {
        self.host.clone().download(model, cx);
        self.watch_download(cx);
        cx.notify();
    }

    /// Redraw while the action's model is arriving; once it is there, run
    /// the action again with it, unless text is already being picked.
    fn watch_download(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = self.reader.as_mut() else { return };
        let action = reader.action;
        let Some(model) = action.action.model else { return };
        if !matches!(self.host.model(model), ModelState::Downloading(_)) {
            return;
        }
        reader.watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DOWNLOAD_REDRAW).await;
                let going = this.update(cx, |this, cx| {
                    cx.notify();
                    let state = this.host.model(model);
                    let picking = this
                        .reader
                        .as_ref()
                        .is_some_and(|r| r.picked().is_some() || this.is_picking());
                    if state == ModelState::Installed && !picking {
                        this.run(action, cx);
                    }
                    matches!(state, ModelState::Downloading(_))
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        }));
    }
}

// Picking.
impl Overlay {
    /// `p`, from the corner of the image that was read.
    fn in_reading(&self, p: gpui::Point<Pixels>) -> (f32, f32) {
        let (p, r) = (self.to_pt(p), self.selection.rect());
        (p.x - r.x as f32, p.y - r.y as f32)
    }

    /// Whether a press at `p`, in image pixels, would pick text.
    pub(super) fn over_text(&self, p: Point) -> bool {
        let reading = self.reader.as_ref().and_then(Reader::reading);
        // An edge of the selection stays an edge, with text under it too.
        let on_edge =
            !matches!(self.selection.handle_at(p, self.tolerance()), None | Some(Handle::Move));
        let r = self.selection.rect();
        let at = ((p.x - r.x) as f32, (p.y - r.y) as f32);
        !on_edge && reading.is_some_and(|r| r.over(at))
    }

    pub(super) fn is_picking(&self) -> bool {
        self.reader.as_ref().and_then(Reader::reading).is_some_and(Reading::is_dragging)
    }

    /// A press; whether it was on text.
    pub(super) fn text_down(&mut self, p: gpui::Point<Pixels>, clicks: usize) -> bool {
        let (over, at) = (self.over_text(self.to_image(p)), self.in_reading(p));
        if let Some(reading) = self.reader.as_mut().and_then(Reader::reading_mut) {
            if over { reading.down(at, clicks) } else { reading.clear() }
        }
        over
    }

    pub(super) fn text_moved(&mut self, p: gpui::Point<Pixels>) {
        let at = self.in_reading(p);
        if let Some(reading) = self.reader.as_mut().and_then(Reader::reading_mut) {
            reading.moved(at);
        }
    }

    pub(super) fn text_up(&mut self) {
        if let Some(reading) = self.reader.as_mut().and_then(Reader::reading_mut) {
            reading.up();
        }
    }

    /// ⌘A; whether there was text to pick.
    pub(super) fn pick_all(&mut self) -> bool {
        let reading = self.reader.as_mut().and_then(Reader::reading_mut);
        let Some(reading) = reading.filter(|r| !r.text().is_empty()) else { return false };
        reading.pick_all();
        true
    }
}

// Drawing.
impl Overlay {
    /// A faint tint where there is text, a strong one where it is picked.
    pub(super) fn text_marks(&self, pal: Palette) -> Vec<Div> {
        let Some(reading) = self.reader.as_ref().and_then(Reader::reading) else { return vec![] };
        let (s, r) = (self.scale(), self.selection.rect());
        let mark = |[x, y, w, h]: [f32; 4], alpha| {
            div()
                .absolute()
                .left(px((r.x as f32 + x) / s))
                .top(px((r.y as f32 + y) / s))
                .w(px(w / s))
                .h(px(h / s))
                .rounded(px(2.0))
                .bg(pal.accent.opacity(alpha))
        };
        let rows = reading.text().rows.iter();
        rows.map(|l| mark([l.x, l.y, l.width, l.height], 0.10))
            .chain(reading.lit().into_iter().map(|lit| mark(lit, 0.35)))
            .collect()
    }

    /// How the run is going, the way to take the text, and the model that
    /// would read better.
    pub(super) fn strip(
        &self,
        reader: &Reader,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let model = reader.action.action.model.map(|m| (m, self.host.model(m)));
        let installed = matches!(model, Some((_, ModelState::Installed)));
        let said: SharedString = match (&self.note, &reader.state) {
            (Some(note), _) => note.clone(),
            (None, State::Working) if self.host.preparing() && !installed => {
                "首次使用，正在准备，可能要等一分钟…".into()
            }
            (None, State::Working) => format!("{}中…", reader.action.action.label).into(),
            (None, State::Failed(why)) => why.clone().into(),
            (None, State::Done(r)) if r.text().is_empty() => "没有识别到文字".into(),
            (None, State::Done(r)) => format!("拖动选择文字 · {}", r.text().engine).into(),
        };
        let take = reader
            .reading()
            .filter(|r| !r.text().is_empty())
            .map(|r| if r.picked().is_some() { "复制所选  Enter" } else { "复制全部  Enter" });
        div()
            .id("strip")
            .h(px(STRIP))
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .rounded(px(theme::RADIUS))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.separator)
            .shadow_md()
            .text_xs()
            .text_color(pal.text)
            .child(said)
            .children(take.map(|word| {
                link("take", word, pal).on_click(cx.listener(|this, _, _, cx| this.take_text(cx)))
            }))
            .children(model.map(|(model, state)| self.model_part(model, state, pal, cx)))
    }

    fn model_part(
        &self,
        model: &'static Model,
        state: ModelState,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let size = megabytes(model.bytes());
        let (said, button, word): (SharedString, _, _) = match state {
            ModelState::Absent => (model.label.into(), "download", format!("下载 {size} MB")),
            ModelState::Downloading(got) => {
                let got = megabytes(got);
                (format!("下载中 {got} / {size} MB").into(), "cancel", "取消".into())
            }
            ModelState::Failed(why) => (why.into(), "download", "重试".into()),
            ModelState::Installed => (model.label.into(), "delete", "删除模型".into()),
        };
        let button = link(button, word, pal).on_click(cx.listener(move |this, _, _, cx| {
            match button {
                "download" => this.download(model, cx),
                "cancel" => this.host.cancel(model),
                _ => this.host.delete(model),
            }
            cx.notify();
        }));
        div()
            .flex()
            .items_center()
            .gap_1()
            .pl_2()
            .border_l_1()
            .border_color(pal.separator)
            .child(div().text_color(pal.subtle).child(said))
            .child(button)
    }
}

fn link(id: &'static str, word: impl Into<SharedString>, pal: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_1p5()
        .py_0p5()
        .rounded(px(theme::CONTROL_RADIUS))
        .text_color(pal.accent)
        .hover(|d| d.bg(pal.hover))
        .cursor(CursorStyle::PointingHand)
        .child(word.into())
}

fn megabytes(bytes: u64) -> u64 {
    (bytes + 500_000) / 1_000_000
}
