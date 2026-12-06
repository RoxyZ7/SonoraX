use std::collections::{HashSet, VecDeque};
use std::hash::{Hash as _, Hasher as _};
use std::io::Read as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, PathPromptOptions, Task};
use logic::lyrics::{awaits_better, gather, ordered_with_romanizer};
use lyrics::LOCAL;
use lyrics::romanize::{Romanizer, Scripts};
use music::{LyricsHit, LyricsProvider, LyricsQuery, Track, TrackId, TrackKey, WritingSystem};
use rusqlite::OptionalExtension as _;

use crate::lyrics_auto;
use crate::sheets::{Sheets, Unsaved};
use crate::{
    AppSettings, Io, Outcome, Playback, Queue, QueuePosition, Session, SessionEvent, Toasts, join,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LyricsState {
    Idle,
    Loading,
    Ready,
    Instrumental,
    Missing,
    Failed(String),
}

const SAVE_DELAY: Duration = Duration::from_millis(800);
const MAX_LRC_BYTES: u64 = 1024 * 1024;
const MAX_OFFSET_MS: i32 = 15_000;

/// How many tracks keep their answer in memory. The rest are read back from the cache database,
/// so this only has to cover the track playing, the next one and a few just played.
const RECENT: usize = 16;

pub struct Lyrics {
    state: LyricsState,
    hits: Vec<LyricsHit>,
    chosen: usize,
    picked: bool,
    settled: bool,
    revision: u64,
    following: Option<String>,
    following_query: Option<LyricsQuery>,
    /// The answers looked at most recently, newest first.
    recent: VecDeque<(String, Found)>,
    store: Sheets,
    overrides: storage::Database,
    offset_ms: i32,
    offset_edit: Option<Task<()>>,
    offset_revision: u64,
    constellation_words: Option<ConstellationWords>,
    constellation_task: Option<Task<()>>,
    attached: bool,
    edit: Option<Task<()>>,
    auto: Option<Task<()>>,
    auto_for: Option<String>,
    auto_checked: bool,
    auto_failed: bool,
    attempted_auto: HashSet<(String, String)>,
    /// Answers found since the last save, written together once lookups go quiet.
    unsaved: Vec<Unsaved>,
    providers: Vec<Arc<dyn LyricsProvider>>,
    /// Whether lyrics are on at all. While off, nothing is looked up and the sheet stays empty.
    enabled: bool,
    enabled_providers: Vec<String>,
    /// The lookup permissions last applied, so changing either restarts the current sheet.
    local_online: bool,
    offline: bool,
    /// The order of the sources the answer on show was ranked by. A new order looks the track
    /// up again, from what is held, so the source now ranked first is the one shown.
    priority: Vec<String>,
    /// Whether the answer on show was ranked with word-by-word lyrics ahead of the source order.
    worded_first: bool,
    /// The writing systems the listener reads romanized. Sheets are romanized in these when they
    /// are ranked for the screen, and turning one on romanizes the sheets on screen again.
    scripts: Scripts,
    playback: Entity<Playback>,
    queue: Entity<Queue>,
    session: Entity<Session>,
    settings: Entity<AppSettings>,
    io: Io,
    task: Option<Task<()>>,
    ahead: Option<Task<()>>,
    ahead_of: Option<String>,
    prepared: Option<PreparedLyrics>,
    /// Rankings being made off the main thread for answers held in memory, by track and stamp.
    preparing: Vec<(String, u64, Task<()>)>,
    romanizing: Option<Task<()>>,
    /// The stamp last given to an answer held in memory, which tells a ranking made ahead of it
    /// apart from one of an answer it replaced.
    stamp: u64,
    save: Option<Task<()>>,
    /// Moves the old lyrics.json into the cache database, once.
    _migration: Task<()>,
}

/// The next track's lyrics and its own timing adjustment, while the current track still plays.
struct PreparedLyrics {
    id: String,
    hit: Option<LyricsHit>,
    offset_ms: i32,
}

#[derive(Default)]
struct SavedLyrics {
    offset_ms: i32,
    attachment: Option<LyricsHit>,
}

struct ConstellationWords {
    base: Arc<[music::LyricsLine]>,
    aligned: Option<Arc<[music::LyricsLine]>>,
    attempted_generation: bool,
}

impl Lyrics {
    pub fn new(
        playback: Entity<Playback>,
        queue: Entity<Queue>,
        session: Entity<Session>,
        settings: Entity<AppSettings>,
        providers: Vec<Arc<dyn LyricsProvider>>,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&playback, |this, _, cx| {
            this.follow(cx);
            this.prefetch(cx);
        })
        .detach();
        // a lookup ahead that waited on the current track's is started on a later tick
        let ticks = playback.read(cx).ticks().clone();
        cx.observe(&ticks, |this, _, cx| {
            this.follow(cx);
            this.prefetch(cx);
        })
        .detach();
        cx.observe(&queue, |this, _, cx| this.prefetch(cx)).detach();
        cx.subscribe(&session, |this, _, event, cx| {
            if !matches!(event, SessionEvent::LocalChanged) {
                return;
            }
            this.recent.retain(|(id, _)| !music::is_local_id(id));
            this.ahead = None;
            this.ahead_of = None;
            if this.following.as_deref().is_some_and(music::is_local_id) {
                this.forget(cx);
                this.follow(cx);
            }
        })
        .detach();
        cx.observe(&settings, |this, settings, cx| {
            let settings = settings.read(cx);
            let on = settings.lyrics_enabled();
            let enabled = settings.lyrics_providers();
            let priority = settings.lyrics_provider_priority();
            let worded_first = settings.lyrics_word_synced_first();
            let local_online = settings.lyrics_for_local_files();
            let offline = settings.offline_mode();
            let scripts = scripts_of(settings);
            let turned_on = !this.scripts.covers(scripts);
            this.scripts = scripts;
            if on == this.enabled
                && enabled == this.enabled_providers
                && priority == this.priority
                && worded_first == this.worded_first
                && local_online == this.local_online
                && offline == this.offline
            {
                if turned_on {
                    this.reromanize(cx);
                }
                return;
            }
            this.enabled = on;
            this.enabled_providers = enabled.to_vec();
            this.priority = priority;
            this.worded_first = worded_first;
            this.local_online = local_online;
            this.offline = offline;
            this.task = None;
            this.ahead = None;
            this.ahead_of = None;
            this.prepared = None;
            this.preparing.clear();
            this.forget(cx);
            this.follow(cx);
        })
        .detach();
        let enabled = settings.read(cx).lyrics_enabled();
        let enabled_providers = settings.read(cx).lyrics_providers().to_vec();
        let priority = settings.read(cx).lyrics_provider_priority();
        let worded_first = settings.read(cx).lyrics_word_synced_first();
        let scripts = scripts_of(settings.read(cx));
        let store = Sheets::new(storage::Cache::standard());
        let moving = store.clone();
        let migration = cx
            .background_executor()
            .spawn(async move { moving.migrate() });
        Self {
            state: LyricsState::Idle,
            hits: Vec::new(),
            chosen: 0,
            picked: false,
            settled: false,
            revision: 0,
            following: None,
            following_query: None,
            recent: VecDeque::new(),
            store,
            overrides: storage::Database::standard(),
            offset_ms: 0,
            offset_edit: None,
            offset_revision: 0,
            constellation_words: None,
            constellation_task: None,
            attached: false,
            edit: None,
            auto: None,
            auto_for: None,
            auto_checked: false,
            auto_failed: false,
            attempted_auto: HashSet::new(),
            unsaved: Vec::new(),
            providers,
            enabled,
            enabled_providers,
            local_online: settings.read(cx).lyrics_for_local_files(),
            offline: settings.read(cx).offline_mode(),
            priority,
            worded_first,
            scripts,
            playback,
            queue,
            session,
            settings,
            io,
            task: None,
            ahead: None,
            ahead_of: None,
            prepared: None,
            preparing: Vec::new(),
            romanizing: None,
            stamp: 0,
            save: None,
            _migration: migration,
        }
    }

    pub fn state(&self) -> &LyricsState {
        &self.state
    }

    pub fn following(&self) -> Option<&str> {
        self.following.as_deref()
    }

    pub fn has_attachment(&self) -> bool {
        self.attached
    }

    pub fn editing_attachment(&self) -> bool {
        self.edit.is_some()
    }

    pub fn generating(&self) -> bool {
        self.auto_for.is_some() && self.auto_for == self.following
    }

    /// Whether the current recording could not be aligned with enough confidence.
    pub fn auto_failed(&self) -> bool {
        self.auto_failed
    }

    /// Applies an attachment to the track selected when the action began, even if it ends
    /// while the file dialog is open.
    pub fn edit_attachment(&mut self, remove: bool, cx: &mut Context<Self>) {
        self.change_attachment(remove, None, cx);
    }

    /// Saves edited text from the clipboard for the currently playing track.
    pub fn paste_attachment(&mut self, text: String, cx: &mut Context<Self>) {
        self.change_attachment(false, Some(text), cx);
    }

    fn change_attachment(&mut self, remove: bool, pasted: Option<String>, cx: &mut Context<Self>) {
        let Some(id) = self.following.as_deref() else {
            return;
        };
        if self.edit.is_some() || (remove && !self.attached) {
            return;
        }
        let key = self.track_key(id, cx);
        let db = self.overrides.clone();
        let picker = (!remove && pasted.is_none()).then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            })
        });
        self.edit = Some(cx.spawn(async move |this, cx| {
            let result = async {
                let path = match picker {
                    Some(picker) => match picker.await??.and_then(|paths| paths.into_iter().next())
                    {
                        Some(path) => Some(path),
                        None => return Ok(false),
                    },
                    None => None,
                };
                let key = key.clone();
                cx.background_spawn(async move {
                    let connection = db.open()?;
                    if !remove {
                        let lrc = match (path, pasted) {
                            (Some(path), _) => read_attachment(&path)?,
                            (_, Some(text)) => {
                                anyhow::ensure!(
                                    !text.trim().is_empty() && text.len() as u64 <= MAX_LRC_BYTES,
                                    "personal lyrics are empty or too large"
                                );
                                text
                            }
                            _ => return Ok(false),
                        };
                        connection.execute(
                            "INSERT INTO lyrics_overrides (track_key, lrc) VALUES (?1, ?2)
                             ON CONFLICT(track_key) DO UPDATE SET lrc = excluded.lrc",
                            (&key, lrc),
                        )?;
                    } else {
                        connection
                            .execute("DELETE FROM lyrics_overrides WHERE track_key = ?1", [&key])?;
                    }
                    Ok::<_, anyhow::Error>(true)
                })
                .await
            }
            .await;
            this.update(cx, |this, cx| {
                this.edit = None;
                match result {
                    Ok(true) => {
                        if this
                            .following
                            .as_deref()
                            .is_some_and(|id| this.track_key(id, cx) == key)
                        {
                            this.forget(cx);
                            this.follow(cx);
                        }
                        Toasts::show(
                            Outcome::Done,
                            if remove {
                                "lyrics-file-removed"
                            } else {
                                "lyrics-file-saved"
                            },
                            cx,
                        );
                    }
                    Ok(false) => {}
                    Err(error) => {
                        log::warn!("lyrics: cannot edit attachment: {error:#}");
                        Toasts::show(
                            Outcome::Failed,
                            if remove {
                                "lyrics-file-remove-failed"
                            } else {
                                "lyrics-file-import-failed"
                            },
                            cx,
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn hits(&self) -> &[LyricsHit] {
        &self.hits
    }

    pub fn current(&self) -> Option<&LyricsHit> {
        self.hits.get(self.chosen)
    }

    /// The chosen lyrics if they belong to the track currently being drawn.
    pub fn current_for_track(&self, id: &str) -> Option<&LyricsHit> {
        self.current()
            .filter(|_| self.following.as_deref() == Some(id))
    }

    /// Supplies the prepared sheet during an overlap and while the next track takes over.
    pub fn visual_lyrics(
        &self,
        id: &str,
        position: Duration,
    ) -> (Option<&Arc<[music::LyricsLine]>>, Option<Duration>) {
        if let Some(hit) = self.current_for_track(id) {
            let lines = match &hit.lyrics {
                music::Lyrics::Synced { lines } => Some(
                    self.constellation_words
                        .as_ref()
                        .filter(|words| Arc::ptr_eq(&words.base, lines))
                        .and_then(|words| words.aligned.as_ref())
                        .unwrap_or(lines),
                ),
                _ => None,
            };
            return (lines, self.lyric_time(position));
        }
        if let Some(prepared) = self
            .prepared
            .as_ref()
            .filter(|prepared| self.enabled && prepared.id == id)
        {
            return (
                prepared.hit.as_ref().and_then(|hit| match &hit.lyrics {
                    music::Lyrics::Synced { lines } => Some(lines),
                    _ => None,
                }),
                offset_position(position, prepared.offset_ms),
            );
        }
        (None, Some(position))
    }

    /// Looks up the lyrics for a song without changing the sheet the player follows.
    pub(crate) fn for_song(
        &self,
        id: &str,
        track: &Track,
        cx: &App,
    ) -> Task<Result<music::Lyrics, LyricsState>> {
        let query = self.query(track, id, cx);
        if self.following.as_deref() == Some(id)
            && self.following_query.as_ref() == Some(&query)
            && self.state == LyricsState::Ready
            && let Some(hit) = self.current()
        {
            return Task::ready(Ok(hit.lyrics.clone()));
        }

        let settings = self.settings.read(cx);
        let priority = settings.lyrics_provider_priority();
        let worded_first = settings.lyrics_word_synced_first();
        let scripts = scripts_of(settings);
        let (enabled, asked) = self.sources(id, cx);
        let cached = match self.recent.iter().find(|(held, _)| held == id) {
            Some((_, found)) => Task::ready(Some(found.clone())),
            None => self.stored(id, track, cx),
        };
        let io = self.io.clone();

        cx.background_executor().spawn(async move {
            let cached = cached.await.unwrap_or_default();
            let providers = cached.pending(asked, &query, &enabled);
            let mut hits = cached.held(&enabled, &providers);
            let all_failed = match providers.is_empty() {
                true => false,
                false => {
                    let (sender, mut incoming) = tokio::sync::mpsc::unbounded_channel();
                    let search = query.clone();
                    let worker = io.spawn(async move { gather(providers, search, sender).await });
                    while let Some((_, mut found)) = incoming.recv().await {
                        hits.append(&mut found);
                    }
                    join(worker)
                        .await
                        .map_err(|error| LyricsState::Failed(error.to_string()))?
                        .is_empty()
                }
            };
            if all_failed {
                hits = cached.held(&enabled, &[]);
            }

            let instrumental = lyrics::instrumental(&query, &hits);
            let mut romanizer = Romanizer::new(scripts);
            let ranked =
                ordered_with_romanizer(&query, hits, &priority, worded_first, &mut romanizer);
            let state = state_for(&ranked, instrumental);
            if all_failed && state == LyricsState::Missing {
                return Err(LyricsState::Failed(
                    "all lyrics providers failed".to_owned(),
                ));
            }
            ranked.into_iter().next().map(|hit| hit.lyrics).ok_or(state)
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// A positive offset displays each lyric later in the song.
    pub fn offset_ms(&self) -> i32 {
        self.offset_ms
    }

    pub fn editing_offset(&self) -> bool {
        self.offset_edit.is_some()
    }

    pub fn lyric_time(&self, position: Duration) -> Option<Duration> {
        offset_position(position, self.offset_ms)
    }

    pub fn playback_time(&self, position: Duration) -> Duration {
        let offset = Duration::from_millis(u64::from(self.offset_ms.unsigned_abs()));
        if self.offset_ms < 0 {
            position.saturating_sub(offset)
        } else {
            position.saturating_add(offset)
        }
    }

    fn constellation_source(&self, cx: &App) -> Option<(&str, &Arc<[music::LyricsLine]>)> {
        let id = self
            .following
            .as_deref()
            .filter(|id| self.session.read(cx).slug_for(id) == Some("youtube"))?;
        let music::Lyrics::Synced { lines } = &self.current()?.lyrics else {
            return None;
        };
        lines
            .iter()
            .any(|line| {
                line.words.as_ref().is_none_or(Vec::is_empty) && !line.text.trim().is_empty()
            })
            .then_some((id, lines))
    }

    /// Reuses saved word timings or derives them in the background while Constellation is open.
    pub fn ensure_constellation_timing(&mut self, cx: &mut Context<Self>) {
        if self.constellation_task.is_some() {
            return;
        }
        let Some((id, base)) = self.constellation_source(cx) else {
            return;
        };
        let saved = self
            .constellation_words
            .as_ref()
            .filter(|saved| Arc::ptr_eq(&saved.base, base));
        if saved.is_some_and(|saved| saved.aligned.is_some() || saved.attempted_generation) {
            return;
        }
        let client = self.session.read(cx).client().filter(|_| {
            self.settled
                && self.auto.is_none()
                && !crate::Network::offline(cx)
                && lyrics_auto::supported()
        });
        let generate = client.is_some();
        if saved.is_some() && !generate {
            return;
        }
        let (id, base) = (id.to_owned(), base.clone());
        let key = self.track_key(&id, cx);
        let db = self.overrides.clone();
        let player = self.playback.read(cx);
        let quality = player.quality();
        let vault = player.vault().clone();
        let input = base.clone();
        let audio_id = id.clone();
        self.constellation_task = Some(self.io.load(
            async move {
                let version = format!("constellation:word-align-v8:{}", lyrics_auto::fingerprint(&serde_json::to_string(input.as_ref())?));
                let read_db = db.clone();
                let read_key = key.clone();
                let read_version = version.clone();
                let cached = tokio::task::spawn_blocking(move || {
                    read_db.open()?.query_row(
                        "SELECT lyrics FROM constellation_word_timing WHERE track_key = ?1 AND fingerprint = ?2",
                        (&read_key, &read_version),
                        |row| row.get::<_, String>(0),
                    ).optional().map_err(anyhow::Error::from)
                }).await??;
                if let Some(cached) = cached {
                    return Ok(Some(serde_json::from_str::<Vec<music::LyricsLine>>(&cached)?.into()));
                }
                let Some(client) = client else { return Ok(None) };
                let engine = lyrics_auto::ensure_engine().await?;
                let Some(pcm) = client.lyrics_audio(&audio_id, quality, &vault).await? else { return Ok(None) };
                tokio::task::spawn_blocking(move || {
                    let Some(aligned) = lyrics_auto::generate_words(&engine, &pcm, &input)? else { return Ok(None) };
                    db.open()?.execute(
                        "INSERT INTO constellation_word_timing (track_key, fingerprint, lyrics) VALUES (?1, ?2, ?3)
                         ON CONFLICT(track_key) DO UPDATE SET fingerprint = excluded.fingerprint, lyrics = excluded.lyrics",
                        (&key, &version, serde_json::to_string(&aligned)?),
                    )?;
                    Ok(Some(aligned.into()))
                }).await?
            },
            move |this, result: anyhow::Result<Option<Arc<[music::LyricsLine]>>>, cx| {
                this.constellation_task = None;
                let current = this.constellation_source(cx).is_some_and(|(current, lines)| current == id && Arc::ptr_eq(lines, &base));
                if current {
                    if let Err(error) = &result {
                        log::warn!("lyrics: constellation alignment failed: {error:#}");
                    }
                    this.constellation_words = Some(ConstellationWords {
                        base,
                        aligned: result.unwrap_or_default(),
                        attempted_generation: generate,
                    });
                }
                cx.notify();
                this.maybe_auto(cx);
            },
            cx,
        ));
        cx.notify();
    }

    pub fn set_offset(&mut self, offset_ms: i32, cx: &mut Context<Self>) {
        let offset_ms = offset_ms.clamp(-MAX_OFFSET_MS, MAX_OFFSET_MS);
        if self.editing_offset()
            || self.offset_ms == offset_ms
            || !self.current().is_some_and(|hit| hit.lyrics.synced())
        {
            return;
        }
        let Some(id) = &self.following else {
            return;
        };
        let key = self.track_key(id, cx);
        let stored_key = key.clone();
        let db = self.overrides.clone();
        self.offset_edit = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let connection = db.open()?;
                    if offset_ms == 0 {
                        connection.execute(
                            "DELETE FROM lyrics_offsets WHERE track_key = ?1",
                            [&stored_key],
                        )?;
                    } else {
                        connection.execute(
                            "INSERT INTO lyrics_offsets (track_key, offset_ms) VALUES (?1, ?2)
                             ON CONFLICT(track_key) DO UPDATE SET offset_ms = excluded.offset_ms",
                            rusqlite::params![stored_key, offset_ms],
                        )?;
                    }
                    Ok::<_, anyhow::Error>(())
                })
                .await;
            this.update(cx, |this, cx| {
                this.offset_edit = None;
                match result {
                    Ok(()) => {
                        if this
                            .following
                            .as_ref()
                            .is_some_and(|id| this.track_key(id, cx) == key)
                        {
                            this.offset_ms = offset_ms;
                            this.offset_revision = this.offset_revision.wrapping_add(1);
                        }
                    }
                    Err(error) => {
                        log::warn!("lyrics: cannot save timing offset: {error:#}");
                        Toasts::show(Outcome::Failed, "lyrics-offset-save-failed", cx);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Tries the next available sheet without writing over the personal copy.
    pub fn next_source(&mut self, cx: &mut Context<Self>) {
        if self.hits.len() > 1 {
            self.choose((self.chosen + 1) % self.hits.len(), cx);
        }
    }

    pub fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.hits.len() || index == self.chosen {
            return;
        }
        self.chosen = index;
        self.picked = true;
        self.revision = self.revision.wrapping_add(1);
        cx.notify();
    }

    pub fn active_line(&self, cx: &Context<Self>) -> Option<usize> {
        let music::Lyrics::Synced { lines } = &self.current()?.lyrics else {
            return None;
        };
        let playback = self.playback.read(cx);
        let position = self.lyric_time(playback.shown_time(cx).0)?;
        lyrics::active(lines, position)
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        if !self.enabled {
            return self.forget(cx);
        }
        // playback ticks twice a second, almost always with the same track
        if self.still_following(cx) {
            return;
        }
        let shown = self.playback.read(cx).shown_track(cx);
        let Some(track) = shown.as_ref() else {
            return self.forget(cx);
        };
        // the lyrics cache keys a track by its text form, as it was stored
        let Some(id) = track
            .id
            .as_ref()
            .filter(|id| !id.is_station())
            .map(TrackId::to_string)
        else {
            return self.forget(cx);
        };
        let id = id.as_str();
        let query = self.query(track, id, cx);
        if self.following.as_deref() == Some(id) {
            if self.following_query.as_ref() == Some(&query) {
                return;
            }
            self.task = None;
            self.ahead = None;
            self.ahead_of = None;
            self.recent.retain(|(held, _)| held != id);
        }
        self.following_query = Some(query);
        let (track, id) = (track.clone(), id.to_owned());
        self.following = Some(id.clone());
        self.offset_ms = 0;
        self.constellation_words = None;
        self.constellation_task = None;
        self.auto_checked = false;
        self.auto_failed = false;
        self.chosen = 0;
        self.picked = false;
        self.settled = false;
        self.attached = false;
        self.revision = self.revision.wrapping_add(1);
        self.hits.clear();
        self.state = LyricsState::Loading;
        if self.ahead_of.as_deref() == Some(&id) {
            self.ahead = None;
            self.ahead_of = None;
        }
        let db = self.overrides.clone();
        let key = self.track_key(&id, cx);
        let offset_revision = self.offset_revision;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { saved_lyrics(&db, &key) })
                .await;
            this.update(cx, |this, cx| {
                if !this.finished(&id) {
                    return;
                }
                let result = result.map(|saved| {
                    if this.offset_revision == offset_revision {
                        this.offset_ms = saved.offset_ms;
                    }
                    saved.attachment
                });
                match result {
                    Ok(Some(lyrics)) => {
                        this.attached = true;
                        this.settled = true;
                        this.hits = vec![lyrics];
                        this.state = LyricsState::Ready;
                        cx.notify();
                    }
                    result => {
                        if let Err(error) = result {
                            log::warn!("lyrics: cannot read attachment: {error:#}");
                        }
                        this.follow_providers(id, track, cx);
                    }
                }
            })
            .ok();
        }));
        cx.notify();
    }

    fn follow_providers(&mut self, id: String, track: Track, cx: &mut Context<Self>) {
        let query = self.query(&track, &id, cx);
        // A file's own lyrics are never cached, so an edit to its tags shows on the next play.
        if !self.reads_file(&id, cx)
            && let Some(found) = self.recall(&id)
            && found.usable(&query, &self.enabled_providers)
            && self
                .asked(&id, cx)
                .iter()
                .all(|provider| found.covers(provider))
        {
            self.show(&id, &found, &query, cx);
            return;
        }
        self.load(id, track, cx);
    }

    /// Checks the local track against the current query without cloning it. Steered tracks
    /// return false so [`Self::follow`] can compare their snapshots.
    fn still_following(&self, cx: &App) -> bool {
        let (Some(following), Some(query)) =
            (self.following.as_deref(), self.following_query.as_ref())
        else {
            return false;
        };
        let playback = self.playback.read(cx);
        if playback.steered(cx).is_some() {
            return false;
        }
        let Some(track) = playback.track() else {
            return false;
        };
        track
            .id
            .as_ref()
            .is_some_and(|id| !id.is_station() && *id == *following)
            && asks(
                query,
                track,
                self.session.read(cx).slug_for(following),
                following,
            )
    }

    /// Puts the held answer on screen as ranked for the current settings. Without that ranking
    /// it ranks one off the main thread and keeps a ranking of the same sources up meanwhile.
    fn show(&mut self, id: &str, found: &Found, query: &LyricsQuery, cx: &mut Context<Self>) {
        let ranking = self.ranking(query.clone());
        if let Some(shown) = found.shown.as_ref().filter(|shown| {
            shown.ranking.query == ranking.query && shown.ranking.enabled == ranking.enabled
        }) {
            if shown.ranking == ranking {
                log::debug!("lyrics: showing the answer ranked ahead");
                return self.put(shown, cx);
            }
            self.hits = shown.hits.clone();
            self.state = state_for(&self.hits, shown.instrumental);
        } else {
            self.hits.clear();
            self.state = LyricsState::Loading;
        }
        cx.notify();
        let (hits, stamp, id) = (found.hits.clone(), found.stamp, id.to_owned());
        self.task = Some(cx.spawn(async move |this, cx| {
            let shown = cx
                .background_executor()
                .spawn(async move { Arc::new(ranking.show(&hits)) })
                .await;
            this.update(cx, |this, cx| {
                this.remember(&id, stamp, shown.clone());
                if this.finished(&id) {
                    this.put(&shown, cx);
                }
            })
            .ok();
        }));
    }

    /// Puts a settled ranking on screen.
    fn put(&mut self, shown: &Shown, cx: &mut Context<Self>) {
        self.task = None;
        self.settled = true;
        self.pin(shown.hits.clone(), None);
        self.state = state_for(&self.hits, shown.instrumental);
        cx.notify();
        self.catch_up(shown.ranking.scripts, cx);
        self.prefetch(cx);
        self.maybe_auto(cx);
    }

    /// Fills in timings only after the regular sources have settled on plain lyrics.
    fn maybe_auto(&mut self, cx: &mut Context<Self>) {
        if self.auto.is_some()
            || self.constellation_task.is_some()
            || self.auto_checked
            || self.picked
            || self.hits.iter().any(|hit| hit.lyrics.synced())
        {
            return;
        }
        let Some(id) = self.following.clone() else {
            return;
        };
        if self.session.read(cx).slug_for(&id) != Some("youtube") {
            return;
        }
        let Some(hit) = self.current().cloned() else {
            return;
        };
        let music::Lyrics::Plain { text, .. } = &hit.lyrics else {
            return;
        };
        let count = text.lines().filter(|line| !line.trim().is_empty()).count();
        if !(4..=240).contains(&count) || text.lines().any(|line| line.chars().count() > 300) {
            return;
        }
        self.auto_checked = true;
        let text = text.clone();
        let key = self.track_key(&id, cx);
        let version = lyrics_auto::fingerprint(&text);
        let client = self.session.read(cx).client();
        let online = !crate::Network::offline(cx);
        let generate = lyrics_auto::supported()
            && client.is_some()
            && online
            && self.attempted_auto.insert((key.clone(), version.clone()));
        let player = self.playback.read(cx);
        let quality = player.quality();
        let vault = player.vault().clone();
        let db = self.overrides.clone();
        let for_audio = id.clone();
        let attempt = (key.clone(), version.clone());
        if generate {
            self.auto_for = Some(id.clone());
        }
        self.auto = Some(self.io.load(
            async move {
                let (db, key, version, cached) = tokio::task::spawn_blocking(move || {
                    let lrc = lyrics_auto::cached(&db, &key, &version)?;
                    Ok::<_, anyhow::Error>((db, key, version, lrc))
                })
                .await??;
                if let Some(lrc) = cached {
                    return Ok(attachment_lyrics(&lrc));
                }
                let (Some(client), true) = (client, generate) else {
                    return Ok(None);
                };
                let engine = lyrics_auto::ensure_engine().await?;
                let Some(pcm) = client.lyrics_audio(&for_audio, quality, &vault).await? else {
                    return Ok(None);
                };
                tokio::task::spawn_blocking(move || {
                    let Some(lrc) = lyrics_auto::generate(&engine, &pcm, &text)? else {
                        return Ok(None);
                    };
                    lyrics_auto::save(&db, &key, &version, &lrc)?;
                    Ok(attachment_lyrics(&lrc))
                })
                .await?
            },
            move |this, result: anyhow::Result<Option<music::Lyrics>>, cx| {
                this.auto = None;
                this.auto_for = None;
                if generate && this.following.as_deref() == Some(id.as_str()) {
                    this.auto_failed = !matches!(&result, Ok(Some(_)));
                }
                match result {
                    Ok(Some(lyrics))
                        if this.following.as_deref() == Some(id.as_str())
                            && !this.picked
                            && this.current() == Some(&hit)
                            && !this.hits.iter().any(|hit| hit.lyrics.synced()) =>
                    {
                        this.hits.insert(
                            0,
                            LyricsHit {
                                source: lyrics_auto::SOURCE,
                                lyrics,
                                ..hit
                            },
                        );
                        this.chosen = 0;
                        this.revision = this.revision.wrapping_add(1);
                    }
                    Err(error) => {
                        this.attempted_auto.remove(&attempt);
                        log::debug!("lyrics: automatic alignment unavailable: {error:#}");
                    }
                    _ => {}
                }
                cx.notify();
                this.maybe_auto(cx);
            },
            cx,
        ));
        cx.notify();
    }

    /// Ranks the answer held for `id` off the main thread and keeps the ranking with it, so the
    /// track shows its lyrics the moment it starts, whether it comes up next or is played again.
    fn prepare(&mut self, id: &str, query: &LyricsQuery, cx: &mut Context<Self>) {
        let ranking = self.ranking(query.clone());
        let Some((_, found)) = self.recent.iter().find(|(held, _)| held == id) else {
            return;
        };
        let stamp = found.stamp;
        let ranked = found
            .shown
            .as_ref()
            .is_some_and(|shown| shown.ranking == ranking);
        let ranking_now = self
            .preparing
            .iter()
            .any(|(held, at, _)| held == id && *at == stamp);
        if ranked || ranking_now {
            return;
        }
        let (hits, key) = (found.hits.clone(), id.to_owned());
        let task = cx.spawn(async move |this, cx| {
            let shown = cx
                .background_executor()
                .spawn(async move { Arc::new(ranking.show(&hits)) })
                .await;
            this.update(cx, |this, _| {
                this.preparing
                    .retain(|(held, at, _)| *held != key || *at != stamp);
                this.remember(&key, stamp, shown);
            })
            .ok();
        });
        self.preparing.push((id.to_owned(), stamp, task));
    }

    /// Keeps a ranking with the answer held for `id`, unless another answer took its place.
    fn remember(&mut self, id: &str, stamp: u64, shown: Arc<Shown>) {
        if let Some((_, found)) = self
            .recent
            .iter_mut()
            .find(|(held, found)| held == id && found.stamp == stamp)
        {
            found.shown = Some(shown);
        }
    }

    /// What a ranking for the screen is made with now, for `query`: the settings this entity
    /// follows, which its settings observer keeps current.
    fn ranking(&self, query: LyricsQuery) -> Ranking {
        Ranking {
            query,
            enabled: self.enabled_providers.clone(),
            priority: self.priority.clone(),
            worded_first: self.worded_first,
            scripts: self.scripts,
        }
    }

    /// Whether `ranking` is what [`Self::ranking`] makes now for `track` under `id`, compared
    /// field by field instead of built.
    fn ranks_now(&self, ranking: &Ranking, track: &Track, id: &str, cx: &App) -> bool {
        ranking.enabled == self.enabled_providers
            && ranking.priority == self.priority
            && ranking.worded_first == self.worded_first
            && ranking.scripts == self.scripts
            && asks(
                &ranking.query,
                track,
                self.session.read(cx).slug_for(id),
                id,
            )
    }

    /// Romanizes the sheets on screen again when they were ranked for fewer scripts than the
    /// listener reads now, which happens when one is turned on while they are ranked.
    fn catch_up(&mut self, romanized: Scripts, cx: &mut Context<Self>) {
        if !romanized.covers(self.scripts) {
            self.reromanize(cx);
        }
    }

    /// Romanizes the current sheets in the background. Applies the result only when the same
    /// sheets are still on screen and at least one gained a romanization.
    fn reromanize(&mut self, cx: &mut Context<Self>) {
        if self.hits.is_empty() {
            return;
        }
        let shown = self.hits.clone();
        let mut hits = shown.clone();
        let scripts = self.scripts;
        self.romanizing = Some(cx.spawn(async move |this, cx| {
            let hits = cx
                .background_executor()
                .spawn(async move {
                    Romanizer::new(scripts).hits(&mut hits);
                    hits
                })
                .await;
            this.update(cx, |this, cx| {
                let current = this.hits.len() == shown.len()
                    && this
                        .hits
                        .iter()
                        .zip(&shown)
                        .all(|(now, then)| unchanged(&now.lyrics, &then.lyrics));
                // a script turned on that no sheet on screen is written in changes nothing, and
                // must not put the sheet up again
                let fresh = hits
                    .iter()
                    .zip(&shown)
                    .any(|(romanized, then)| !unchanged(&romanized.lyrics, &then.lyrics));
                if !current || !fresh {
                    return;
                }
                for (now, romanized) in this.hits.iter_mut().zip(hits) {
                    now.lyrics = romanized.lyrics;
                }
                this.revision = this.revision.wrapping_add(1);
                cx.notify();
            })
            .ok();
        }));
    }

    /// The answer held in memory for `id`, which becomes the most recently used.
    fn recall(&mut self, id: &str) -> Option<Found> {
        let index = self.recent.iter().position(|(held, _)| held == id)?;
        let entry = self.recent.remove(index)?;
        let found = entry.1.clone();
        self.recent.push_front(entry);
        Some(found)
    }

    fn recalls(&self, id: &str) -> bool {
        self.recent.iter().any(|(held, _)| held == id)
    }

    /// Holds `found` in memory as the newest answer, letting the oldest go past `RECENT`, and
    /// returns the stamp it is held under.
    fn hold(&mut self, id: String, mut found: Found) -> u64 {
        self.stamp += 1;
        found.stamp = self.stamp;
        self.recent.retain(|(held, _)| *held != id);
        self.recent.push_front((id, found));
        self.recent.truncate(RECENT);
        self.stamp
    }

    /// Reads the answer stored for `id` off the main thread.
    fn stored(&self, id: &str, track: &Track, cx: &App) -> Task<Option<Found>> {
        let key = self.key(id, track, cx);
        let known: Vec<&'static str> = self
            .providers
            .iter()
            .map(|provider| provider.name())
            .collect();
        let store = self.store.clone();
        cx.background_executor().spawn(async move {
            store.get(&key, &known).map(|(hits, answered)| Found {
                hits,
                answered,
                stamp: 0,
                shown: None,
            })
        })
    }

    fn track_key(&self, id: &str, cx: &App) -> String {
        match self.session.read(cx).slug_for(id) {
            Some(slug) => format!("{slug}:{id}:lyrics"),
            None => format!("{id}:lyrics"),
        }
    }

    /// One key per track. The stored answer covers every service that has replied, whichever
    /// are enabled now, and the selection is applied when it is shown. Services that replied
    /// empty are asked again while the stored answer holds nothing usable.
    fn key(&self, id: &str, track: &Track, cx: &App) -> String {
        let key = match self.session.read(cx).slug_for(id) {
            Some(slug) => format!("{slug}:{id}:lyrics"),
            None => format!("{id}:lyrics"),
        };
        if !music::is_local_id(id) {
            return key;
        }
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (&track.name, &track.artists, &track.album, track.duration).hash(&mut hash);
        format!("{key}:{:x}", hash.finish())
    }

    /// The providers a lookup for `id` may ask. The file's own lyrics are read only for a local
    /// file, and the services only when its metadata may go online.
    fn asked(&self, id: &str, cx: &App) -> Vec<Arc<dyn LyricsProvider>> {
        let online = self.online(id, cx);
        let reads_file = self.reads_file(id, cx);
        let settings = self.settings.read(cx);
        self.providers
            .iter()
            .filter(|provider| settings.lyrics_provider_enabled(provider.name()))
            .filter(|provider| match provider.name() == LOCAL {
                true => reads_file,
                false => online,
            })
            .cloned()
            .collect()
    }

    /// Sources whose cached sheets may be shown and sources this lookup may contact.
    fn sources(&self, id: &str, cx: &App) -> (Vec<&'static str>, Vec<Arc<dyn LyricsProvider>>) {
        let settings = self.settings.read(cx);
        let enabled = self
            .providers
            .iter()
            .map(|provider| provider.name())
            .filter(|name| settings.lyrics_provider_enabled(name))
            .collect();
        let mut asked = self.asked(id, cx);
        if crate::Network::offline(cx) {
            asked.retain(|provider| provider.name() == LOCAL);
        }
        (enabled, asked)
    }

    fn query(&self, track: &Track, id: &str, cx: &App) -> LyricsQuery {
        let key = self.session.read(cx).slug_for(id).map(|provider| TrackKey {
            provider,
            id: id.to_owned(),
        });
        query_for(track, key)
    }

    /// Whether the services may be asked about this track, which a local file only allows when
    /// the user lets its metadata go online.
    fn online(&self, id: &str, cx: &App) -> bool {
        !music::is_local_id(id) || self.settings.read(cx).lyrics_for_local_files()
    }

    fn reads_file(&self, id: &str, cx: &App) -> bool {
        music::is_local_id(id) && self.settings.read(cx).lyrics_provider_enabled(LOCAL)
    }

    /// Ends a lookup's bookkeeping; true when it was for the track on screen.
    fn finished(&mut self, id: &str) -> bool {
        let current = self.following.as_deref() == Some(id);
        if current {
            self.task = None;
        }
        if self.ahead_of.as_deref() == Some(id) {
            self.ahead_of = None;
        }
        current
    }

    fn forget(&mut self, cx: &mut Context<Self>) {
        if self.following.is_none() {
            return;
        }
        self.task = None;
        self.following = None;
        self.offset_ms = 0;
        self.constellation_words = None;
        self.constellation_task = None;
        self.prepared = None;
        self.following_query = None;
        self.hits.clear();
        self.chosen = 0;
        self.picked = false;
        self.settled = false;
        self.attached = false;
        self.revision = self.revision.wrapping_add(1);
        self.state = LyricsState::Idle;
        cx.notify();
    }

    fn load(&mut self, id: String, track: Track, cx: &mut Context<Self>) {
        self.hits.clear();
        self.state = LyricsState::Loading;
        cx.notify();

        if self.ahead_of.as_deref() == Some(id.as_str()) && self.ahead.is_some() {
            self.task = self.ahead.take();
            self.ahead_of = None;
            return;
        }
        self.task = Some(self.fetch(id, track, cx));
    }

    fn prefetch(&mut self, cx: &mut Context<Self>) {
        if !self.enabled || self.task.is_some() || self.ahead_settled(cx) {
            return;
        }
        let playback = self.playback.read(cx);
        let overlap = playback.crossfade_target(cx).cloned();
        let crossfade = overlap.is_some();
        let Some(track) = overlap.or_else(|| {
            playback
                .shown_queue(cx)
                .track(QueuePosition::Upcoming(0), cx)
        }) else {
            return;
        };
        let Some(id) = track
            .id
            .as_ref()
            .filter(|id| !id.is_station())
            .map(TrackId::to_string)
        else {
            return;
        };
        if self.ahead_of.as_deref() == Some(id.as_str()) {
            return;
        }
        if self.recalls(&id) {
            // an answer held from an earlier play is ranked ahead like one looked up for it,
            // except a file's own lyrics, which are read again on every play
            if !self.reads_file(&id, cx) {
                let query = self.query(&track, &id, cx);
                self.prepare(&id, &query, cx);
            }
            if !crossfade {
                return;
            }
        }
        self.ahead_of = Some(id.clone());
        self.ahead = Some(self.fetch(id, track, cx));
    }

    /// Checks the local queue for an upcoming track that still needs a lookup or ranking.
    /// Steered queues return false so [`Self::prefetch`] can read their snapshots.
    fn ahead_settled(&self, cx: &App) -> bool {
        if self.playback.read(cx).steered(cx).is_some() {
            return false;
        }
        let Some(track) = self.queue.read(cx).upcoming().next() else {
            return true;
        };
        let Some(id) = track.id.as_ref().filter(|id| !id.is_station()) else {
            return true;
        };
        self.ahead_of.as_deref().is_some_and(|ahead| *id == *ahead)
            || self.recent.iter().any(|(held, found)| {
                *id == **held
                    && (found
                        .shown
                        .as_ref()
                        .is_some_and(|shown| self.ranks_now(&shown.ranking, track, held, cx))
                        || self.reads_file(held, cx)
                        || self
                            .preparing
                            .iter()
                            .any(|(at, stamp, _)| at == held && *stamp == found.stamp))
            })
    }

    /// Looks in memory and on disk before asking providers for missing answers or fresh file
    /// tags. Ranks cached and incoming sheets together in the background as replies arrive.
    fn fetch(&mut self, id: String, track: Track, cx: &mut Context<Self>) -> Task<()> {
        let (enabled, asked) = self.sources(&id, cx);
        let key = self.key(&id, &track, cx);
        let remembered = self.recall(&id);
        let stored = remembered.is_none().then(|| self.stored(&id, &track, cx));
        let query = self.query(&track, &id, cx);
        let ranking = Arc::new(self.ranking(query.clone()));
        let io = self.io.clone();
        let saved = (self.ahead_of.as_deref() == Some(&id)).then(|| {
            let db = self.overrides.clone();
            let key = self.track_key(&id, cx);
            cx.background_executor()
                .spawn(async move { saved_lyrics(&db, &key) })
        });
        cx.spawn(async move |this, cx| {
            let saved = match saved {
                Some(saved) => saved.await.unwrap_or_default(),
                None => SavedLyrics::default(),
            };
            if let Some(hit) = saved.attachment.clone() {
                this.update(cx, |this, cx| {
                    this.prepare_overlap(&id, &saved, Some(hit), cx);
                    this.finished(&id);
                })
                .ok();
                return;
            }
            let cached = match stored {
                Some(stored) => stored.await,
                None => remembered,
            };
            let mut cached = cached;
            if let Some(found) = cached.as_mut() {
                let (held, id) = (found.clone(), id.clone());
                // the copy shown below has to carry the stamp, so its ranking is kept with it
                if let Ok(stamp) = this.update(cx, |this, _| this.hold(id, held)) {
                    found.stamp = stamp;
                }
            }
            let cached = cached.unwrap_or_default();
            let providers = cached.pending(asked, &query, &enabled);
            if providers.is_empty() {
                this.update(cx, |this, cx| {
                    let best = cached
                        .hits
                        .iter()
                        .find(|hit| enabled.contains(&hit.source))
                        .cloned();
                    this.prepare_overlap(&id, &saved, best, cx);
                    match this.finished(&id) {
                        true => {
                            log::debug!("lyrics: showing the stored answer");
                            this.show(&id, &cached, &query, cx);
                        }
                        false => this.prepare(&id, &query, cx),
                    }
                })
                .ok();
                return;
            }

            // The cached hits from enabled sources go in first, as if they had just arrived.
            let held = cached.held(&enabled, &providers);
            let (sender, mut incoming) = tokio::sync::mpsc::unbounded_channel();
            if !held.is_empty() {
                sender.send((None, held)).ok();
            }
            let requested: Vec<&'static str> =
                providers.iter().map(|provider| provider.name()).collect();
            let mut pending = requested.clone();
            let worker = io.spawn(async move { gather(providers, query, sender).await });
            let background = cx.background_executor().clone();
            let mut romanizer = Romanizer::new(ranking.scripts);
            let mut hits = Vec::new();
            let mut ranked = Vec::new();
            let mut instrumental = false;
            let mut displayed: Option<LyricsHit> = None;
            let mut synced = false;

            while let Some((from, found)) = incoming.recv().await {
                pending.retain(|name| Some(*name) != from);
                // Reshaping a karaoke sheet and romanizing what survives the ranking can take
                // milliseconds, so it never runs on the main thread. The romanizer goes along,
                // so a sheet seen in an earlier ranking is not romanized again.
                let order = ranking.clone();
                (hits, ranked, instrumental, romanizer) = background
                    .spawn(async move {
                        let mut hits = hits;
                        hits.extend(found);
                        let instrumental = lyrics::instrumental(&order.query, &hits);
                        let ranked = order.order(hits.clone(), &mut romanizer);
                        (hits, ranked, instrumental, romanizer)
                    })
                    .await;
                let Some(best) = ranked.first().cloned() else {
                    continue;
                };
                if !synced || best.lyrics.synced() {
                    synced = best.lyrics.synced();
                    displayed = Some(best);
                }
                let waiting = displayed.as_ref().is_some_and(|displayed| {
                    awaits_better(
                        &ranking.query,
                        displayed,
                        &pending,
                        &ranking.priority,
                        ranking.worded_first,
                    )
                });
                let (painted, anchor) = (ranked.clone(), displayed.clone());
                this.update(cx, |this, cx| {
                    if this.following.as_deref() != Some(id.as_str()) {
                        this.prepare_overlap(&id, &saved, anchor, cx);
                        return;
                    }
                    this.paint(painted, anchor.as_ref(), waiting, ranking.scripts, cx);
                })
                .ok();
            }

            let answered = join(worker).await;

            this.update(cx, |this, cx| {
                this.prepare_overlap(&id, &saved, displayed.clone(), cx);
                let current = this.finished(&id);
                match answered {
                    Ok(answered) => {
                        crate::Network::reached(cx);
                        // Failed requests can leave old sheets in the cache that this ranking
                        // did not see.
                        let reusable = !this.reads_file(&id, cx)
                            && !cached.hits.iter().any(|hit| {
                                enabled.contains(&hit.source)
                                    && requested.contains(&hit.source)
                                    && !answered.contains(&hit.source)
                            });
                        let stamp = this.keep(id.clone(), key, cached, &hits, answered, cx);
                        if let Some(stamp) = stamp.filter(|_| reusable) {
                            this.remember(
                                &id,
                                stamp,
                                Arc::new(Shown {
                                    hits: ranked.clone(),
                                    instrumental,
                                    ranking: ranking.as_ref().clone(),
                                }),
                            );
                        }
                        if current {
                            this.settle(
                                ranked,
                                displayed.as_ref(),
                                instrumental,
                                ranking.scripts,
                                cx,
                            );
                        }
                    }
                    Err(error) => {
                        log::warn!("lyrics: cannot look up {}: {error:#}", track.name);
                        let reason = crate::blamed(&error, cx);
                        if current {
                            this.state = LyricsState::Failed(reason);
                            cx.notify();
                        }
                    }
                }
            })
            .ok();
        })
    }

    fn prepare_overlap(
        &mut self,
        id: &str,
        saved: &SavedLyrics,
        hit: Option<LyricsHit>,
        cx: &mut Context<Self>,
    ) {
        if self.ahead_of.as_deref() == Some(id) {
            self.prepared = Some(PreparedLyrics {
                id: id.to_owned(),
                hit,
                offset_ms: saved.offset_ms,
            });
            cx.notify();
        }
    }

    /// Shows the first synced sheet as replies arrive. A synced sheet settles the lookup when
    /// no pending source can beat it.
    fn paint(
        &mut self,
        ranked: Vec<LyricsHit>,
        displayed: Option<&LyricsHit>,
        waiting: bool,
        romanized: Scripts,
        cx: &mut Context<Self>,
    ) {
        if self.settled {
            return;
        }
        let synced = self
            .prospect(&ranked, displayed)
            .is_some_and(|hit| hit.lyrics.synced());
        if !synced || (waiting && !self.hits.is_empty()) {
            return;
        }
        match waiting {
            false => {
                log::debug!("lyrics: settling on a synced answer as it arrives");
                self.settled = true;
            }
            true => log::debug!("lyrics: showing the first synced answer while the rest arrive"),
        }
        self.apply(ranked, displayed, cx);
        self.catch_up(romanized, cx);
    }

    fn apply(
        &mut self,
        ranked: Vec<LyricsHit>,
        displayed: Option<&LyricsHit>,
        cx: &mut Context<Self>,
    ) {
        self.pin(ranked, displayed);
        if !self.hits.is_empty() {
            self.state = LyricsState::Ready;
        }
        cx.notify();
    }

    /// The hit a ranking would put on screen.
    fn prospect<'a>(
        &'a self,
        ranked: &'a [LyricsHit],
        displayed: Option<&'a LyricsHit>,
    ) -> Option<&'a LyricsHit> {
        let anchor = match self.picked {
            true => self.hits.get(self.chosen),
            false => displayed,
        };
        anchor
            .and_then(|anchor| ranked.iter().find(|hit| same(hit, anchor)))
            .or_else(|| ranked.first())
    }

    /// Stores fresh answers and retains the previous answers from failed sources.
    /// Returns the cache stamp when the lookup can be held in memory.
    fn keep(
        &mut self,
        id: String,
        key: String,
        mut found: Found,
        hits: &[LyricsHit],
        answered: Vec<&'static str>,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        // A file's own lyrics are read again on every play, so they are never kept.
        if !self.online(&id, cx) {
            return None;
        }
        let answered: Vec<&'static str> =
            answered.into_iter().filter(|name| *name != LOCAL).collect();
        if !answered.is_empty() {
            found.shown = None;
            found.hits.retain(|hit| !answered.contains(&hit.source));
            found.hits.extend(
                hits.iter()
                    .filter(|hit| answered.contains(&hit.source))
                    .cloned(),
            );
            for name in answered {
                if !found.answered.contains(&name) {
                    found.answered.push(name);
                }
            }
            if !found.hits.is_empty() {
                self.unsaved
                    .push(Sheets::unsaved(key, &found.hits, &found.answered));
                self.schedule_save(cx);
            }
        }
        Some(self.hold(id, found))
    }

    /// Applies the final ranking when the source lookup finishes, keeping a manual selection.
    fn settle(
        &mut self,
        ranked: Vec<LyricsHit>,
        displayed: Option<&LyricsHit>,
        instrumental: bool,
        romanized: Scripts,
        cx: &mut Context<Self>,
    ) {
        if !self.settled {
            log::debug!("lyrics: settling on the best answer");
            self.settled = true;
            self.pin(ranked, displayed);
            self.state = state_for(&self.hits, instrumental);
            self.catch_up(romanized, cx);
        }
        cx.notify();
        self.prefetch(cx);
        self.maybe_auto(cx);
    }

    fn pin(&mut self, ranked: Vec<LyricsHit>, displayed: Option<&LyricsHit>) {
        let anchor = match self.picked {
            true => self.hits.get(self.chosen).cloned(),
            false => displayed.cloned(),
        };
        let before = self.current().map(|hit| hit.lyrics.clone());
        let mut hits = ranked;
        let held = keep_displayed_first(&mut hits, anchor.as_ref());
        self.hits = hits;
        self.chosen = 0;
        self.picked &= held;
        if before.as_ref() != self.current().map(|hit| &hit.lyrics) {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Writes the unsaved answers once lookups have gone quiet for `SAVE_DELAY`. A write that
    /// has begun always finishes, even when another answer reschedules the save.
    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let Ok((store, unsaved)) = this.update(cx, |this, _| {
                (this.store.clone(), std::mem::take(&mut this.unsaved))
            }) else {
                return;
            };
            cx.background_executor()
                .spawn(async move { store.save(unsaved) })
                .detach();
        }));
    }
}

/// Reads a bounded UTF-8 LRC and rejects files without a timed lyric.
fn read_attachment(path: &Path) -> anyhow::Result<String> {
    anyhow::ensure!(
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lrc")),
        "expected an LRC file"
    );
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(MAX_LRC_BYTES + 1)
        .read_to_string(&mut text)?;
    anyhow::ensure!(text.len() as u64 <= MAX_LRC_BYTES, "LRC file is too large");
    anyhow::ensure!(
        attachment_lyrics(&text).is_some(),
        "LRC has no timed lyrics"
    );
    Ok(text)
}

fn attachment_lyrics(text: &str) -> Option<music::Lyrics> {
    let lines = lyrics::lrc::parse(text.trim_start_matches('\u{feff}'));
    lines
        .iter()
        .any(|line| !line.text.trim().is_empty())
        .then(|| music::Lyrics::Synced {
            lines: lines.into(),
        })
}

fn keep_displayed_first(hits: &mut Vec<LyricsHit>, displayed: Option<&LyricsHit>) -> bool {
    let Some(index) =
        displayed.and_then(|displayed| hits.iter().position(|hit| same(hit, displayed)))
    else {
        return false;
    };
    let displayed = hits.remove(index);
    hits.insert(0, displayed);
    true
}

fn same(left: &LyricsHit, right: &LyricsHit) -> bool {
    left.source == right.source
        && left.title == right.title
        && left.artist == right.artist
        && left.album == right.album
        && left.duration == right.duration
        && left.lyrics.worded() == right.lyrics.worded()
}

fn offset_position(position: Duration, offset_ms: i32) -> Option<Duration> {
    let offset = Duration::from_millis(u64::from(offset_ms.unsigned_abs()));
    if offset_ms < 0 {
        Some(position.saturating_add(offset))
    } else {
        position.checked_sub(offset)
    }
}

fn saved_lyrics(db: &storage::Database, key: &str) -> anyhow::Result<SavedLyrics> {
    let connection = db.open()?;
    let offset = connection
        .query_row(
            "SELECT offset_ms FROM lyrics_offsets WHERE track_key = ?1",
            [key],
            |row| row.get::<_, i32>(0),
        )
        .optional()?
        .unwrap_or_default()
        .clamp(-MAX_OFFSET_MS, MAX_OFFSET_MS);
    let lrc: Option<String> = connection
        .query_row(
            "SELECT lrc FROM lyrics_overrides WHERE track_key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()?;
    let attachment = lrc
        .as_deref()
        .filter(|text| !text.trim().is_empty())
        .map(|text| LyricsHit {
            source: "LRC",
            lyrics: attachment_lyrics(text).unwrap_or_else(|| music::Lyrics::Plain {
                text: text.to_owned(),
                romanized: None,
            }),
            ..LyricsHit::default()
        });
    Ok(SavedLyrics {
        offset_ms: offset,
        attachment,
    })
}
/// What the services have said about one track: every hit matched to it, unranked and from every
/// source, and the services that replied. The selection is applied when it is shown.
#[derive(Clone, Default)]
struct Found {
    hits: Vec<LyricsHit>,
    answered: Vec<&'static str>,
    /// Given when the answer is held in memory, so a ranking made ahead is only kept with the
    /// answer it was made from.
    stamp: u64,
    /// The answer as last ranked for the screen, made off the main thread, so showing it again
    /// with the same settings costs nothing.
    shown: Option<Arc<Shown>>,
}

impl Found {
    /// Sources that still need asking. Retry empty answers when none can be shown.
    fn pending(
        &self,
        mut asked: Vec<Arc<dyn LyricsProvider>>,
        query: &LyricsQuery,
        enabled: &[&str],
    ) -> Vec<Arc<dyn LyricsProvider>> {
        if self.usable(query, enabled) {
            asked.retain(|provider| !self.covers(provider));
        }
        asked
    }

    /// Enabled sheets whose sources will not be asked for a fresh answer.
    fn held(&self, enabled: &[&str], pending: &[Arc<dyn LyricsProvider>]) -> Vec<LyricsHit> {
        self.hits
            .iter()
            .filter(|hit| enabled.contains(&hit.source))
            .filter(|hit| !pending.iter().any(|provider| provider.name() == hit.source))
            .cloned()
            .collect()
    }

    /// Whether an enabled source has lyrics that can be shown, or confirms an instrumental.
    fn usable(&self, query: &LyricsQuery, enabled: &[impl AsRef<str>]) -> bool {
        self.hits.iter().any(|hit| {
            enabled.iter().any(|name| name.as_ref() == hit.source)
                && (lyrics::eligible(query, hit)
                    || (hit.instrumental && lyrics::matched(query, hit)))
        })
    }

    /// Whether `provider` has replied. Callers only reuse that answer while an enabled source
    /// holds something usable. A file's own lyrics are never covered, since they are read again
    /// on every play.
    fn covers(&self, provider: &Arc<dyn LyricsProvider>) -> bool {
        provider.name() != LOCAL && self.answered.contains(&provider.name())
    }
}

/// What ranks hits for the screen besides the hits: the track asked about, the sources the
/// listener has on and their order, whether word-by-word lyrics come first, and the scripts read
/// romanized.
#[derive(Clone, PartialEq)]
struct Ranking {
    query: LyricsQuery,
    enabled: Vec<String>,
    priority: Vec<String>,
    worded_first: bool,
    scripts: Scripts,
}

impl Ranking {
    /// `hits` in the order and shape they are shown in.
    fn order(&self, hits: Vec<LyricsHit>, romanizer: &mut Romanizer) -> Vec<LyricsHit> {
        ordered_with_romanizer(
            &self.query,
            hits,
            &self.priority,
            self.worded_first,
            romanizer,
        )
    }

    /// What `held` has from the enabled sources, ranked for the screen.
    fn show(&self, held: &[LyricsHit]) -> Shown {
        let hits: Vec<LyricsHit> = held
            .iter()
            .filter(|hit| self.enabled.iter().any(|name| name == hit.source))
            .cloned()
            .collect();
        let instrumental = lyrics::instrumental(&self.query, &hits);
        Shown {
            hits: self.order(hits, &mut Romanizer::new(self.scripts)),
            instrumental,
            ranking: self.clone(),
        }
    }
}

/// A held answer ranked for the screen, whether it says the track is instrumental, and what it
/// was ranked with.
struct Shown {
    hits: Vec<LyricsHit>,
    instrumental: bool,
    ranking: Ranking,
}

/// The writing systems the listener reads romanized, none while romanization is off.
fn scripts_of(settings: &AppSettings) -> Scripts {
    match settings.romanized_lyrics() {
        true => {
            let scripts = settings.romanization_scripts();
            WritingSystem::ALL
                .into_iter()
                .filter(|system| scripts.contains(*system))
                .collect()
        }
        false => Scripts::NONE,
    }
}

/// Whether `query` is what [`query_for`] makes of `track` with the key of `provider` and `id`,
/// compared field by field instead of built.
fn asks(query: &LyricsQuery, track: &Track, provider: Option<&'static str>, id: &str) -> bool {
    query.title == track.name
        && query.artist == track.artists
        && query.album.as_deref() == (!track.album.is_empty()).then_some(track.album.as_str())
        && query.duration == track.duration
        && query
            .track
            .as_ref()
            .map(|key| (key.provider, key.id.as_str()))
            == provider.map(|provider| (provider, id))
}

/// Whether a sheet on screen is still the one a romanization was started from: the same lines,
/// or the same text.
fn unchanged(now: &music::Lyrics, then: &music::Lyrics) -> bool {
    match (now, then) {
        (music::Lyrics::Synced { lines: now }, music::Lyrics::Synced { lines: then }) => {
            Arc::ptr_eq(now, then)
        }
        (now @ music::Lyrics::Plain { .. }, then @ music::Lyrics::Plain { .. }) => now == then,
        _ => false,
    }
}

fn state_for(hits: &[LyricsHit], instrumental: bool) -> LyricsState {
    match (hits.is_empty(), instrumental) {
        (false, _) => LyricsState::Ready,
        (true, true) => LyricsState::Instrumental,
        (true, false) => LyricsState::Missing,
    }
}

fn query_for(track: &Track, key: Option<TrackKey>) -> LyricsQuery {
    LyricsQuery {
        title: track.name.clone(),
        artist: track.artists.clone(),
        album: (!track.album.is_empty()).then(|| track.album.clone()),
        duration: track.duration,
        track: key,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use music::{Lyrics as Sheet, LyricsHit, LyricsLine, LyricsWord};

    use super::keep_displayed_first;

    fn hit(source: &'static str, lyrics: Sheet) -> LyricsHit {
        LyricsHit {
            source,
            lyrics,
            title: "title".to_owned(),
            artist: "artist".to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn a_displayed_karaoke_result_stays_selected_after_final_ranking() {
        let plain = hit("plain", lyrics::plain("line"));
        let displayed = hit(
            "karaoke",
            Sheet::Synced {
                lines: vec![LyricsLine {
                    end: Some(Duration::from_secs(1)),
                    text: "line".to_owned(),
                    words: Some(vec![LyricsWord {
                        start: Duration::ZERO,
                        end: Duration::from_secs(1),
                        text: "line".to_owned(),
                    }]),
                    ..Default::default()
                }]
                .into(),
            },
        );
        let mut final_ranking = vec![plain, displayed.clone()];

        keep_displayed_first(&mut final_ranking, Some(&displayed));

        assert_eq!(final_ranking.first(), Some(&displayed));
    }
}
