//! "Undo" for the projector, and the way back to the service after an interruption (a passage
//! asked for in the middle of a song). Both bring back everything the change took away: the slide,
//! its place in the service, the video or audio at the moment it was left, "Play Slides" and
//! Black. Part of src/state.rs.

use std::sync::Arc;

use super::{AppState, InnerState};
use crate::model::*;
use crate::mpv::Place;

/// How many steps "Undo" goes back.
const MAX_STEPS: usize = 25;

/// Live as it was before a change.
#[derive(Clone)]
pub(super) struct LiveStep {
    pub(super) layer: SlideLayer,
    /// The row marked as live and the item on it, which may have moved since.
    row: Option<(usize, String)>,
    /// None: Black (or another cover) was chosen by hand since, and that stands.
    mask: Option<MaskMode>,
    /// Only for "Clear All", which hides these too.
    props: Option<PropsLayer>,
    auto_loop: LoopState,
    /// Where the item's own video or audio was, if it was playing.
    media: Option<Place>,
    interrupted: Option<Arc<LiveStep>>,
}

impl InnerState {
    /// Item `id` in the service, Preview or Live.
    pub(super) fn item(&self, id: &str) -> Option<&ServiceItem> {
        self.service.iter().chain(&self.preview.item).chain(&self.layers.slide.item).find(|i| i.id == id)
    }

    /// Is row `to` of the service before what is live now?
    pub(super) fn is_back(&self, to: Option<usize>) -> bool {
        let live = self.layers.slide.item.as_ref().is_some_and(|i| self.in_service(i));
        live && to.zip(self.active_service_index).is_some_and(|(to, was)| to < was)
    }

    fn in_service(&self, item: &ServiceItem) -> bool {
        self.service.iter().any(|i| i.id == item.id)
    }

    /// Black, Theme, Desktop or Show was chosen by hand: neither Undo nor the way back changes it.
    pub(super) fn mask_chosen(&mut self) {
        self.undo_stack.iter_mut().for_each(|s| s.mask = None);
    }

    fn push(&mut self, step: LiveStep) {
        self.undo_stack.push(step);
        if self.undo_stack.len() > MAX_STEPS {
            self.undo_stack.remove(0);
        }
    }

    /// The items Undo and the way back would bring back: an edited song is edited there too.
    pub(super) fn each_remembered(undo_stack: &mut [LiveStep], interrupted: &mut Option<Arc<LiveStep>>, mut change: impl FnMut(&mut ServiceItem)) {
        Self::each_remembered_slide(undo_stack, interrupted, |item, _| change(item));
    }

    /// As `each_remembered`, with the slide that was on: its place when the slides change theirs.
    pub(super) fn each_remembered_slide(undo_stack: &mut [LiveStep], interrupted: &mut Option<Arc<LiveStep>>, mut change: impl FnMut(&mut ServiceItem, &mut usize)) {
        let mut on = |step: &mut LiveStep| {
            if let Some(item) = step.layer.item.as_mut() {
                change(item, &mut step.layer.slide_index);
                step.layer.slide_index = step.layer.slide_index.min(item.slides.len().saturating_sub(1));
            }
        };
        for step in undo_stack {
            on(step);
            if let Some(i) = step.interrupted.as_mut() {
                on(Arc::make_mut(i));
            }
        }
        if let Some(i) = interrupted {
            on(Arc::make_mut(i));
        }
    }

    /// What the console offers to go back to.
    pub(super) fn return_to(&self) -> Option<ReturnTo> {
        let layer = &self.interrupted.as_ref()?.layer;
        // Taken out of the service (or another service opened) since: nothing to go back to.
        let item = layer.item.as_ref().filter(|i| self.in_service(i))?;
        let tag = item.slides.get(layer.slide_index).map(|s| s.tag.clone()).unwrap_or_default();
        Some(ReturnTo { title: item.title.clone(), tag })
    }

    /// "Preview the next item": the one after the live row.
    pub(super) fn preview_next(&mut self, row: usize) {
        if self.settings.auto_preview_next
            && let Some(item) = self.service.get(row + 1).cloned()
        {
            self.preview = SlideLayer { item: Some(item), ..Default::default() };
        }
    }
}

impl AppState {
    /// Live as it is now.
    pub(super) fn step(&self, st: &InnerState) -> LiveStep {
        let item = st.layers.slide.item.as_ref();
        let own = item.is_some_and(|i| self.background_audio_for.lock().unwrap().as_deref() == Some(i.id.as_str()));
        LiveStep {
            layer: st.layers.slide.clone(),
            row: st.active_service_index.and_then(|i| Some((i, st.service.get(i)?.id.clone()))),
            mask: Some(st.layers.mask),
            props: None,
            auto_loop: st.auto_loop.clone(),
            media: own.then(|| self.mpv.place()).flatten(),
            interrupted: st.interrupted.clone(),
        }
    }

    /// Before a slide of the live item changes.
    pub(super) fn push_undo(&self, st: &mut InnerState) {
        let step = self.step(st);
        st.push(step);
    }

    /// Before "Clear All".
    pub(super) fn push_undo_all(&self, st: &mut InnerState) {
        let step = LiveStep { props: Some(st.layers.props.clone()), ..self.step(st) };
        st.push(step);
    }

    /// After the slide changed; `step` is Live as it was.
    pub(super) fn push_step(&self, st: &mut InnerState, step: LiveStep) {
        // Next and Previous may have gone on to another item of the service.
        if step.layer.item.as_ref().map(|i| &i.id) != st.layers.slide.item.as_ref().map(|i| &i.id) {
            st.interrupted = None;
        }
        st.push(step);
    }

    /// Before `item` goes live; `step` is Live as it still is.
    pub(super) fn push_undo_item(&self, st: &mut InnerState, step: LiveStep, item: &ServiceItem) {
        if st.in_service(item) {
            st.interrupted = None;
        } else if st.interrupted.is_none() && step.layer.item.as_ref().is_some_and(|i| st.in_service(i)) {
            st.interrupted = Some(Arc::new(step.clone()));
        }
        st.push(step);
    }

    pub fn live_undo(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if let Some(step) = st.undo_stack.pop() {
            if let Some(mask) = step.mask {
                st.layers.mask = mask;
            }
            if let Some(before) = &step.props {
                st.layers.props.logo_visible = before.logo_visible;
                st.layers.props.countdown_target = before.countdown_target.clone();
            }
            st.interrupted = step.interrupted.clone();
            self.restore(&mut st, step);
        }
        self.commit(&mut st)
    }

    /// Back to where the service was left when something from outside it went live.
    pub fn live_return(&self) -> AppSnapshot {
        let mut st = self.inner.lock().unwrap();
        if st.return_to().is_some() {
            self.push_undo(&mut st);
            if let Some(step) = st.interrupted.take() {
                self.restore(&mut st, Arc::unwrap_or_clone(step));
            }
            if st.settings.unblank_on_live || st.layers.mask == MaskMode::ClearText {
                st.layers.mask = MaskMode::Normal;
            }
        }
        self.commit(&mut st)
    }

    fn restore(&self, st: &mut InnerState, mut step: LiveStep) {
        let id = |l: &SlideLayer| l.item.as_ref().map(|i| i.id.clone());
        if id(&step.layer) == id(&st.layers.slide) {
            // Back a slide in the same item: its background, its video and "Play Slides" stay as
            // they are now.
            step.layer.background = st.layers.slide.background.take();
        } else {
            self.media_as_before(st, &step);
            if (step.auto_loop.enabled || st.auto_loop.enabled)
                && let Some(me) = self.me.upgrade()
            {
                me.restart_loop_task(step.auto_loop.enabled, step.auto_loop.interval_secs);
                st.auto_loop = step.auto_loop;
            }
        }
        st.layers.slide = SlideLayer { back: true, ..step.layer };
        let row = step.row.and_then(|(i, id)| {
            let there = st.service.get(i).is_some_and(|item| item.id == id);
            if there { Some(i) } else { st.service.iter().position(|item| item.id == id) }
        });
        if row != st.active_service_index {
            st.active_service_index = row;
            if let Some(row) = row {
                st.preview_next(row);
            }
        }
    }

    /// What the change started stops, and the video or audio it stopped goes on from there.
    /// Something started by hand in the Media tab plays on, unless it is a video.
    fn media_as_before(&self, st: &InnerState, step: &LiveStep) {
        let item = step.layer.item.as_ref();
        let has = |i: &&ServiceItem| i.kind == ServiceItemKind::Media || !i.background_audio.is_empty();
        // (Its audio had ended: what plays now, or is started by hand later, isn't this item's.)
        let mine = item.filter(|i| has(i) && step.media.is_some()).map(|i| i.id.clone());
        let was_playing = std::mem::replace(&mut *self.background_audio_for.lock().unwrap(), mine).is_some();
        match (item, &step.media) {
            (Some(item), Some(place)) => self.play_on(item, place.clone(), st.settings.effective_video_screen()),
            _ if was_playing || self.mpv.is_playing_video() => self.stop_mpv_async(),
            _ => {}
        }
    }

    fn play_on(&self, item: &ServiceItem, place: Place, screen: u32) {
        let mpv = Arc::clone(&self.mpv);
        let (media, repeat, sound) = (item.kind == ServiceItemKind::Media, item.play.repeat, item.sound_only());
        let tracks = item.background_audio.clone();
        let request = mpv.ask_to_play(!media || sound);
        let me = self.me.clone();
        tokio::spawn(async move {
            let done = if media {
                mpv.play_from(request, &place, repeat, sound, screen).await
            } else {
                mpv.play_tracks_from(request, &tracks, &place, screen).await
            };
            if let Err(e) = done {
                tracing::warn!("Could not go on with {}: {e}", place.path);
            }
            if let Some(state) = me.upgrade() {
                state.broadcast_now();
            }
        });
    }
}
