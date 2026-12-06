use crate::{AtomId, SessionId};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const DEFAULT_MAX_PENDING_EFFECTS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PromptId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundPlayback {
    pub resource: String,
    pub channel: u16,
    pub repeat: bool,
    pub wait: bool,
    pub volume: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoundUpdate {
    pub resource: Option<String>,
    pub repeat: Option<bool>,
    pub wait: Option<bool>,
    pub volume: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoundChannelState {
    pub current: Option<SoundPlayback>,
    pub waiting: VecDeque<SoundPlayback>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptKind {
    Input { default: Option<String> },
    Alert { buttons: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptRequest {
    pub id: PromptId,
    pub title: String,
    pub message: String,
    pub kind: PromptKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptResponse {
    Text(Option<String>),
    Alert(Option<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientEffect {
    SoundPlay(SoundPlayback),
    SoundUpdate {
        channel: u16,
        update: SoundUpdate,
    },
    SoundStop {
        channel: u16,
    },
    Browse {
        window: String,
        content: Option<String>,
    },
    BrowseResource {
        resource: String,
        filename: String,
    },
    WinSet {
        control: String,
        params: String,
    },
    Prompt(PromptRequest),
    PromptResolved {
        id: PromptId,
        response: PromptResponse,
    },
    ScreenAdded(AtomId),
    ScreenRemoved(AtomId),
    ImageAdded(AtomId),
    ImageRemoved(AtomId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientEffectDelta {
    pub sequence: u64,
    pub session: SessionId,
    pub effect: ClientEffect,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionEffects {
    pub sound_channels: BTreeMap<u16, SoundChannelState>,
    pub browse_windows: BTreeMap<String, String>,
    pub winset: BTreeMap<String, String>,
    pub pending_prompts: BTreeMap<PromptId, PromptRequest>,
    pub screen: BTreeSet<AtomId>,
    pub images: BTreeSet<AtomId>,
}

impl SessionEffects {
    pub(crate) fn remove_atom(&mut self, atom: AtomId) {
        self.screen.remove(&atom);
        self.images.remove(&atom);
    }
}
