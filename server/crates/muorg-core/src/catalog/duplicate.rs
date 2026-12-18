//! Guided, non-destructive duplicate resolution.
//!
//! The HTTP layer writes chosen tags to the keeper before calling
//! [`resolve_duplicate`]. The database merge then revalidates the plan inside
//! one immediate transaction. If that transaction fails, no row is archived or
//! deleted and no history is moved; the keeper's file may already carry the
//! chosen tags, which a later scan can reconcile. No file move or delete is
//! ever part of this operation.
//!
//! Raw plays and track-keyed durable rollups are merged exactly. Non-track
//! aggregate rollups receive deltas for surviving raw rows; aggregate-only
//! contributions whose raw rows were pruned stay in place because the schema
//! has no per-track breakdown with which to reattribute them without guessing.

use super::db::{
    get_track_by_id, get_track_by_id_including_hidden, now_secs, update_track_metadata_by_id,
    CatalogTrack,
};
use crate::metadata::MetadataUpdate;
use rusqlite::{types::Value, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const DUPLICATE_METADATA_FIELDS: &[&str] = &[
    "title",
    "artist",
    "album",
    "album_artist",
    "featuring",
    "year",
    "genre",
    "track_number",
    "disc_number",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum DuplicateFieldChoice {
    Keeper,
    Duplicate,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum DuplicateRatingChoice {
    /// Keep the higher of the two ratings, or the only present rating.
    #[default]
    Max,
    Keeper,
    Duplicate,
    Clear,
}

#[derive(Debug)]
pub enum DuplicateResolveError {
    NotFound(i64),
    NotDuplicate,
    InvalidChoice(String),
    Conflict(String),
    Database(String),
}

impl DuplicateResolveError {
    fn database(error: impl ToString) -> Self {
        Self::Database(error.to_string())
    }
}

impl fmt::Display for DuplicateResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(id) => write!(f, "Track {id} not found or is no longer live"),
            Self::NotDuplicate => write!(
                f,
                "Tracks must be distinct live rows with the same normalized artist, album and title"
            ),
            Self::InvalidChoice(message) | Self::Conflict(message) | Self::Database(message) => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for DuplicateResolveError {}

impl From<String> for DuplicateResolveError {
    fn from(value: String) -> Self {
        Self::Database(value)
    }
}

impl From<rusqlite::Error> for DuplicateResolveError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Database(value.to_string())
    }
}

type ResolveResult<T> = Result<T, DuplicateResolveError>;

/// A validated snapshot shared by the file-write and DB-transaction phases.
#[derive(Clone)]
pub struct DuplicateResolutionPlan {
    pub keeper: CatalogTrack,
    pub duplicate: CatalogTrack,
    pub metadata: MetadataUpdate,
    pub field_choices: BTreeMap<String, DuplicateFieldChoice>,
    pub rating_choice: DuplicateRatingChoice,
}

impl DuplicateResolutionPlan {
    pub fn has_metadata_changes(&self) -> bool {
        self.metadata.title.is_some()
            || self.metadata.artist.is_some()
            || self.metadata.album.is_some()
            || self.metadata.album_artist.is_some()
            || self.metadata.featuring.is_some()
            || self.metadata.year.is_some()
            || self.metadata.genre.is_some()
            || self.metadata.track_number.is_some()
            || self.metadata.disc_number.is_some()
            || self.metadata.picture_base64.is_some()
    }
}

/// Catalog consequences of the already-completed file write.
#[derive(Debug, Default, Clone)]
pub struct DuplicateFileWrite {
    pub mtime_secs: Option<i64>,
    pub content_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct DuplicateResolveResponse {
    pub keeper: CatalogTrack,
    /// Loaded through the explicit hidden-row path, so its archive markers and
    /// original local/remote path are returned even though normal reads hide it.
    pub archived_loser: CatalogTrack,
}

fn normalized_part(value: Option<&str>) -> String {
    value.unwrap_or("").trim().to_lowercase()
}

fn normalized_pair(track: &CatalogTrack) -> [String; 3] {
    [
        normalized_part(track.artist.as_deref()),
        normalized_part(track.album.as_deref()),
        normalized_part(track.title.as_deref()),
    ]
}

fn is_genuine_pair(keeper: &CatalogTrack, duplicate: &CatalogTrack) -> bool {
    if keeper.id == duplicate.id {
        return false;
    }
    let keeper_key = normalized_pair(keeper);
    // Match the existing report: completely untagged rows are not duplicates,
    // while a shared title/artist with an empty album remains resolvable.
    if keeper_key.iter().all(|part| part.is_empty()) {
        return false;
    }
    keeper_key == normalized_pair(duplicate)
}

fn choose_text(
    slot: &mut Option<Option<String>>,
    keeper: &Option<String>,
    duplicate: &Option<String>,
    choice: Option<&DuplicateFieldChoice>,
) {
    if choice == Some(&DuplicateFieldChoice::Duplicate) && keeper != duplicate {
        *slot = Some(duplicate.clone());
    }
}

fn choose_number(
    slot: &mut Option<Option<u32>>,
    keeper: Option<i64>,
    duplicate: Option<i64>,
    choice: Option<&DuplicateFieldChoice>,
    field: &str,
) -> ResolveResult<()> {
    if choice == Some(&DuplicateFieldChoice::Duplicate) && keeper != duplicate {
        let value = duplicate
            .map(|value| {
                u32::try_from(value).map_err(|_| {
                    DuplicateResolveError::InvalidChoice(format!(
                        "{field} value {value} is outside the supported tag range"
                    ))
                })
            })
            .transpose()?;
        *slot = Some(value);
    }
    Ok(())
}

fn build_metadata_update(
    keeper: &CatalogTrack,
    duplicate: &CatalogTrack,
    choices: &BTreeMap<String, DuplicateFieldChoice>,
) -> ResolveResult<MetadataUpdate> {
    let mut update = MetadataUpdate::default();
    for field in choices.keys() {
        if !DUPLICATE_METADATA_FIELDS.contains(&field.as_str()) {
            return Err(DuplicateResolveError::InvalidChoice(format!(
                "Unknown duplicate metadata field: {field}"
            )));
        }
    }
    for field in DUPLICATE_METADATA_FIELDS {
        let choice = choices.get(*field);
        match *field {
            "title" => choose_text(&mut update.title, &keeper.title, &duplicate.title, choice),
            "artist" => choose_text(
                &mut update.artist,
                &keeper.artist,
                &duplicate.artist,
                choice,
            ),
            "album" => choose_text(&mut update.album, &keeper.album, &duplicate.album, choice),
            "album_artist" => choose_text(
                &mut update.album_artist,
                &keeper.album_artist,
                &duplicate.album_artist,
                choice,
            ),
            "featuring" => choose_text(
                &mut update.featuring,
                &keeper.featuring,
                &duplicate.featuring,
                choice,
            ),
            "genre" => choose_text(&mut update.genre, &keeper.genre, &duplicate.genre, choice),
            "year" => choose_number(&mut update.year, keeper.year, duplicate.year, choice, field)?,
            "track_number" => choose_number(
                &mut update.track_number,
                keeper.track_number,
                duplicate.track_number,
                choice,
                field,
            )?,
            "disc_number" => choose_number(
                &mut update.disc_number,
                keeper.disc_number,
                duplicate.disc_number,
                choice,
                field,
            )?,
            _ => unreachable!("field list and metadata mapping stay in sync"),
        }
    }
    Ok(update)
}

/// Validate a live normalized duplicate pair and build the exact keeper tag
/// patch. Missing choices default to the keeper; only actual changes are
/// written, so accepting every keeper value is a DB-only merge.
pub fn plan_duplicate_resolution(
    conn: &Connection,
    keeper_id: i64,
    duplicate_id: i64,
    field_choices: &BTreeMap<String, DuplicateFieldChoice>,
    rating_choice: DuplicateRatingChoice,
) -> ResolveResult<DuplicateResolutionPlan> {
    if keeper_id == duplicate_id {
        return Err(DuplicateResolveError::NotDuplicate);
    }
    let keeper =
        get_track_by_id(conn, keeper_id)?.ok_or(DuplicateResolveError::NotFound(keeper_id))?;
    let duplicate = get_track_by_id(conn, duplicate_id)?
        .ok_or(DuplicateResolveError::NotFound(duplicate_id))?;
    if !is_genuine_pair(&keeper, &duplicate) {
        return Err(DuplicateResolveError::NotDuplicate);
    }
    let metadata = build_metadata_update(&keeper, &duplicate, field_choices)?;
    Ok(DuplicateResolutionPlan {
        keeper,
        duplicate,
        metadata,
        field_choices: field_choices.clone(),
        rating_choice,
    })
}

/// Playback counters may advance while tags are being written; they are merged
/// from the fresh transaction snapshot. All identity/tag fields must remain
/// exactly as planned or the operation aborts rather than using stale choices.
fn comparable_track(track: &CatalogTrack) -> CatalogTrack {
    let mut comparable = track.clone();
    comparable.rating = None;
    comparable.play_count = 0;
    comparable.last_played_at = None;
    comparable.mtime_secs = 0;
    comparable
}

fn merged_rating(plan: &DuplicateResolutionPlan) -> Option<i64> {
    let keeper = plan.keeper.rating;
    let duplicate = plan.duplicate.rating;
    match plan.rating_choice {
        DuplicateRatingChoice::Max => match (keeper, duplicate) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        },
        DuplicateRatingChoice::Keeper => keeper,
        DuplicateRatingChoice::Duplicate => duplicate,
        DuplicateRatingChoice::Clear => None,
    }
}

#[derive(Debug)]
struct RawPlay {
    track_id: i64,
    played_at: i64,
    profile_id: i64,
    duration_played: Option<i64>,
    device_name: Option<String>,
    day: i64,
    week: i64,
    year: i64,
    weekday: i64,
    hour: i64,
    month: i64,
}

fn load_raw_plays(
    conn: &Connection,
    keeper_id: i64,
    duplicate_id: i64,
) -> ResolveResult<Vec<RawPlay>> {
    let mut stmt = conn.prepare(
        "SELECT track_id, played_at, profile_id, duration_played, device_name,
                played_at - (played_at % 86400),
                played_at - (played_at % (7 * 86400)),
                CAST(strftime('%Y', played_at, 'unixepoch', 'localtime') AS INTEGER),
                CAST(strftime('%w', played_at, 'unixepoch', 'localtime') AS INTEGER),
                CAST(strftime('%H', played_at, 'unixepoch', 'localtime') AS INTEGER),
                CAST(strftime('%s', played_at, 'unixepoch', 'localtime', 'start of month', 'utc') AS INTEGER)
         FROM play_history WHERE track_id IN (?1, ?2)",
    )?;
    let rows = stmt.query_map(rusqlite::params![keeper_id, duplicate_id], |row| {
        Ok(RawPlay {
            track_id: row.get(0)?,
            played_at: row.get(1)?,
            profile_id: row.get(2)?,
            duration_played: row.get(3)?,
            device_name: row.get(4)?,
            day: row.get(5)?,
            week: row.get(6)?,
            year: row.get(7)?,
            weekday: row.get(8)?,
            hour: row.get(9)?,
            month: row.get(10)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct EntityKey {
    month: i64,
    profile_id: i64,
    entity_type: String,
    entity_key: String,
}

#[derive(Debug, Default, Clone, Copy)]
struct EntityDelta {
    seconds: i64,
    plays: i64,
}

#[derive(Default)]
struct RollupDeltas {
    daily: BTreeMap<i64, i64>,
    daily_profiles: BTreeMap<(i64, i64), i64>,
    weekly_profiles: BTreeMap<(i64, i64), i64>,
    hour_profiles: BTreeMap<(i64, i64, i64, i64), i64>,
    entities: BTreeMap<EntityKey, EntityDelta>,
    discoveries: BTreeMap<(i64, String, String), i64>,
}

fn listened_secs(duration_played: Option<i64>, track: &CatalogTrack) -> i64 {
    // Match LISTENED_SECS_SQL and the existing refresh functions exactly.
    duration_played.or(track.duration_secs).unwrap_or(0)
}

fn metadata_entities(
    track: &CatalogTrack,
    device_name: Option<&str>,
) -> Vec<(&'static str, String)> {
    let mut entities = Vec::new();
    if let Some(value) = track
        .artist
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        entities.push(("artist", value.to_string()));
    }
    if let Some(value) = track
        .album
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        entities.push(("album", value.to_string()));
    }
    if let Some(value) = track
        .genre
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        entities.push(("genre", value.to_string()));
    }
    if let Some(value) = track.year {
        entities.push(("year", value.to_string()));
    }
    entities.push(("device", device_name.unwrap_or("unknown").to_string()));
    entities
}

fn compute_rollup_deltas(
    plays: &[RawPlay],
    keeper: &CatalogTrack,
    duplicate: &CatalogTrack,
    merged_keeper: &CatalogTrack,
) -> RollupDeltas {
    let mut deltas = RollupDeltas::default();
    for play in plays {
        let old_track = if play.track_id == duplicate.id {
            duplicate
        } else {
            keeper
        };
        let old_secs = listened_secs(play.duration_played, old_track);
        let new_secs = listened_secs(play.duration_played, merged_keeper);
        let seconds_delta = new_secs - old_secs;

        *deltas.daily.entry(play.day).or_default() += seconds_delta;
        *deltas
            .daily_profiles
            .entry((play.day, play.profile_id))
            .or_default() += seconds_delta;
        *deltas
            .weekly_profiles
            .entry((play.week, play.profile_id))
            .or_default() += seconds_delta;
        *deltas
            .hour_profiles
            .entry((play.year, play.profile_id, play.weekday, play.hour))
            .or_default() += seconds_delta;

        // Track rows are first merged wholesale below (including pruned raw
        // history). This delta then adjusts only the still-raw rows whose
        // duration estimate changed; their plays were already moved by merge.
        if seconds_delta != 0 {
            let key = EntityKey {
                month: play.month,
                profile_id: play.profile_id,
                entity_type: "track".to_string(),
                entity_key: merged_keeper.id.to_string(),
            };
            let entry = deltas.entities.entry(key).or_default();
            entry.seconds += seconds_delta;
        }

        // Non-track entity rows aggregate many tracks, so only contributions
        // from raw rows can be moved safely. Rollup-only (pruned) contributions
        // stay untouched instead of being stolen from unrelated tracks or
        // erased by a destructive full refresh.
        for (entity_type, entity_key) in metadata_entities(old_track, play.device_name.as_deref()) {
            let key = EntityKey {
                month: play.month,
                profile_id: play.profile_id,
                entity_type: entity_type.to_string(),
                entity_key,
            };
            let entry = deltas.entities.entry(key).or_default();
            entry.seconds -= old_secs;
            entry.plays -= 1;
        }
        for (entity_type, entity_key) in
            metadata_entities(merged_keeper, play.device_name.as_deref())
        {
            let key = EntityKey {
                month: play.month,
                profile_id: play.profile_id,
                entity_type: entity_type.to_string(),
                entity_key: entity_key.clone(),
            };
            let entry = deltas.entities.entry(key).or_default();
            entry.seconds += new_secs;
            entry.plays += 1;

            let discovery = deltas
                .discoveries
                .entry((play.profile_id, entity_type.to_string(), entity_key))
                .or_insert(play.played_at);
            *discovery = (*discovery).min(play.played_at);
        }
    }
    deltas
}

fn apply_delta(
    conn: &Connection,
    write_sql: &str,
    write_params: Vec<Value>,
    check_sql: &str,
    check_params: Vec<Value>,
) -> ResolveResult<()> {
    conn.execute(write_sql, rusqlite::params_from_iter(write_params.iter()))?;
    let (plays, seconds): (i64, i64) = conn.query_row(
        check_sql,
        rusqlite::params_from_iter(check_params.iter()),
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if plays < 0 || seconds < 0 {
        return Err(DuplicateResolveError::Conflict(
            "Duplicate merge would make a listening rollup negative; no changes were committed"
                .to_string(),
        ));
    }
    Ok(())
}

fn prune_orphaned_discoveries(
    conn: &Connection,
    keys: &BTreeSet<(i64, String, String)>,
) -> ResolveResult<()> {
    for (profile_id, entity_type, entity_key) in keys {
        // A discovery is shared by every monthly bucket for the entity. Prune
        // it only when the final bucket disappeared, not merely when one
        // month's contribution moved to the merged keeper.
        conn.execute(
            "DELETE FROM discoveries
             WHERE profile_id = ?1 AND entity_type = ?2 AND entity_key = ?3
               AND NOT EXISTS(
                   SELECT 1 FROM play_rollup_entities
                   WHERE play_rollup_entities.profile_id = discoveries.profile_id
                     AND play_rollup_entities.entity_type = discoveries.entity_type
                     AND play_rollup_entities.entity_key = discoveries.entity_key
               )",
            rusqlite::params![profile_id, entity_type, entity_key],
        )?;
    }
    Ok(())
}

fn apply_rollup_deltas(conn: &Connection, deltas: &RollupDeltas) -> ResolveResult<()> {
    for (day, delta) in &deltas.daily {
        if *delta == 0 {
            continue;
        }
        apply_delta(
            conn,
            "INSERT INTO play_history_daily (day_unix, plays, listening_secs) VALUES (?1, 0, ?2)
             ON CONFLICT(day_unix) DO UPDATE SET listening_secs = play_history_daily.listening_secs + excluded.listening_secs",
            vec![Value::Integer(*day), Value::Integer(*delta)],
            "SELECT plays, listening_secs FROM play_history_daily WHERE day_unix = ?1",
            vec![Value::Integer(*day)],
        )?;
    }
    for ((day, profile_id), delta) in &deltas.daily_profiles {
        if *delta == 0 {
            continue;
        }
        apply_delta(
            conn,
            "INSERT INTO play_history_daily_profiles (day_unix, profile_id, plays, listening_secs) VALUES (?1, ?2, 0, ?3)
             ON CONFLICT(day_unix, profile_id) DO UPDATE SET listening_secs = play_history_daily_profiles.listening_secs + excluded.listening_secs",
            vec![Value::Integer(*day), Value::Integer(*profile_id), Value::Integer(*delta)],
            "SELECT plays, listening_secs FROM play_history_daily_profiles WHERE day_unix = ?1 AND profile_id = ?2",
            vec![Value::Integer(*day), Value::Integer(*profile_id)],
        )?;
    }
    for ((week, profile_id), delta) in &deltas.weekly_profiles {
        if *delta == 0 {
            continue;
        }
        apply_delta(
            conn,
            "INSERT INTO play_history_weekly_profiles (week_unix, profile_id, plays, listening_secs) VALUES (?1, ?2, 0, ?3)
             ON CONFLICT(week_unix, profile_id) DO UPDATE SET listening_secs = play_history_weekly_profiles.listening_secs + excluded.listening_secs",
            vec![Value::Integer(*week), Value::Integer(*profile_id), Value::Integer(*delta)],
            "SELECT plays, listening_secs FROM play_history_weekly_profiles WHERE week_unix = ?1 AND profile_id = ?2",
            vec![Value::Integer(*week), Value::Integer(*profile_id)],
        )?;
    }
    for ((year, profile_id, weekday, hour), delta) in &deltas.hour_profiles {
        if *delta == 0 {
            continue;
        }
        apply_delta(
            conn,
            "INSERT INTO play_hour_year_profiles (year, profile_id, weekday, hour, plays, listening_secs) VALUES (?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT(year, profile_id, weekday, hour) DO UPDATE SET listening_secs = play_hour_year_profiles.listening_secs + excluded.listening_secs",
            vec![Value::Integer(*year), Value::Integer(*profile_id), Value::Integer(*weekday), Value::Integer(*hour), Value::Integer(*delta)],
            "SELECT plays, listening_secs FROM play_hour_year_profiles WHERE year = ?1 AND profile_id = ?2 AND weekday = ?3 AND hour = ?4",
            vec![Value::Integer(*year), Value::Integer(*profile_id), Value::Integer(*weekday), Value::Integer(*hour)],
        )?;
    }
    for (key, delta) in &deltas.entities {
        if delta.seconds == 0 && delta.plays == 0 {
            continue;
        }
        let key_params = vec![
            Value::Integer(key.month),
            Value::Integer(key.profile_id),
            Value::Text(key.entity_type.clone()),
            Value::Text(key.entity_key.clone()),
        ];
        let mut write_params = key_params.clone();
        write_params.push(Value::Integer(delta.seconds));
        write_params.push(Value::Integer(delta.plays));
        apply_delta(
            conn,
            "INSERT INTO play_rollup_entities (month_unix, profile_id, entity_type, entity_key, seconds, plays) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(month_unix, profile_id, entity_type, entity_key) DO UPDATE SET
                seconds = play_rollup_entities.seconds + excluded.seconds,
                plays = play_rollup_entities.plays + excluded.plays",
            write_params,
            "SELECT plays, seconds FROM play_rollup_entities WHERE month_unix = ?1 AND profile_id = ?2 AND entity_type = ?3 AND entity_key = ?4",
            key_params.clone(),
        )?;
        conn.execute(
            "DELETE FROM play_rollup_entities
             WHERE month_unix = ?1 AND profile_id = ?2 AND entity_type = ?3 AND entity_key = ?4
               AND plays = 0 AND seconds = 0",
            rusqlite::params_from_iter(key_params.iter()),
        )?;
    }
    for ((profile_id, entity_type, entity_key), first_played_at) in &deltas.discoveries {
        conn.execute(
            "INSERT INTO discoveries (profile_id, entity_type, entity_key, first_played_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(profile_id, entity_type, entity_key) DO UPDATE SET
                first_played_at = MIN(discoveries.first_played_at, excluded.first_played_at)",
            rusqlite::params![profile_id, entity_type, entity_key, first_played_at],
        )?;
    }

    // Run after the discovery upserts too: an upsert must not recreate a row
    // whose final entity bucket was removed above. Aggregate-only residuals
    // still have a bucket and deliberately keep their discovery.
    let mut affected_discoveries = BTreeSet::new();
    for key in deltas.entities.keys() {
        affected_discoveries.insert((
            key.profile_id,
            key.entity_type.clone(),
            key.entity_key.clone(),
        ));
    }
    affected_discoveries.extend(deltas.discoveries.keys().cloned());
    prune_orphaned_discoveries(conn, &affected_discoveries)?;
    Ok(())
}

/// Merge the one entity type that is safely identifiable even after raw history
/// was pruned: `entity_type='track'` rows contain the actual track id.
fn merge_track_rollups(conn: &Connection, keeper_id: i64, duplicate_id: i64) -> ResolveResult<()> {
    let duplicate_key = duplicate_id.to_string();
    let keeper_key = keeper_id.to_string();
    let rows = {
        let mut stmt = conn.prepare(
            "SELECT month_unix, profile_id, seconds, plays FROM play_rollup_entities
             WHERE entity_type = 'track' AND entity_key = ?1",
        )?;
        let rows = stmt.query_map([&duplicate_key], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for (month, profile_id, seconds, plays) in rows {
        conn.execute(
            "INSERT INTO play_rollup_entities (month_unix, profile_id, entity_type, entity_key, seconds, plays)
             VALUES (?1, ?2, 'track', ?3, ?4, ?5)
             ON CONFLICT(month_unix, profile_id, entity_type, entity_key) DO UPDATE SET
                seconds = play_rollup_entities.seconds + excluded.seconds,
                plays = play_rollup_entities.plays + excluded.plays",
            rusqlite::params![month, profile_id, keeper_key, seconds, plays],
        )?;
        conn.execute(
            "DELETE FROM play_rollup_entities
             WHERE month_unix = ?1 AND profile_id = ?2 AND entity_type = 'track' AND entity_key = ?3",
            rusqlite::params![month, profile_id, duplicate_key],
        )?;
    }

    let discoveries = {
        let mut stmt = conn.prepare(
            "SELECT profile_id, first_played_at FROM discoveries
             WHERE entity_type = 'track' AND entity_key = ?1",
        )?;
        let rows = stmt.query_map([&duplicate_key], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for (profile_id, first_played_at) in discoveries {
        conn.execute(
            "INSERT INTO discoveries (profile_id, entity_type, entity_key, first_played_at)
             VALUES (?1, 'track', ?2, ?3)
             ON CONFLICT(profile_id, entity_type, entity_key) DO UPDATE SET
                first_played_at = MIN(discoveries.first_played_at, excluded.first_played_at)",
            rusqlite::params![profile_id, keeper_key, first_played_at],
        )?;
        conn.execute(
            "DELETE FROM discoveries WHERE profile_id = ?1 AND entity_type = 'track' AND entity_key = ?2",
            rusqlite::params![profile_id, duplicate_key],
        )?;
    }
    Ok(())
}

/// Union membership as one entry per affected playlist. The earliest entry
/// keeps its position and earliest added_at; all other keeper/loser entries for
/// that pair collapse into it, so resolving cannot create a duplicate member.
fn merge_playlist_membership(
    conn: &Connection,
    keeper_id: i64,
    duplicate_id: i64,
) -> ResolveResult<()> {
    let playlist_ids = {
        let mut stmt = conn.prepare(
            "SELECT DISTINCT playlist_id FROM playlist_tracks WHERE track_id IN (?1, ?2) ORDER BY playlist_id",
        )?;
        let rows = stmt.query_map(rusqlite::params![keeper_id, duplicate_id], |row| {
            row.get::<_, i64>(0)
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for playlist_id in playlist_ids {
        let entries = {
            let mut stmt = conn.prepare(
                "SELECT id, added_at FROM playlist_tracks
                 WHERE playlist_id = ?1 AND track_id IN (?2, ?3)
                 ORDER BY position, id",
            )?;
            let rows = stmt.query_map(
                rusqlite::params![playlist_id, keeper_id, duplicate_id],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?)),
            )?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let Some((first_id, _)) = entries.first().copied() else {
            continue;
        };
        let added_at = entries.iter().filter_map(|(_, added_at)| *added_at).min();
        conn.execute(
            "UPDATE playlist_tracks SET track_id = ?1, added_at = ?2 WHERE id = ?3",
            rusqlite::params![keeper_id, added_at, first_id],
        )?;
        for (entry_id, _) in entries.iter().skip(1) {
            conn.execute("DELETE FROM playlist_tracks WHERE id = ?1", [entry_id])?;
        }
    }
    Ok(())
}

fn resolve_in_transaction(
    conn: &Connection,
    plan: &DuplicateResolutionPlan,
    file_write: &DuplicateFileWrite,
) -> ResolveResult<DuplicateResolveResponse> {
    let fresh = plan_duplicate_resolution(
        conn,
        plan.keeper.id,
        plan.duplicate.id,
        &plan.field_choices,
        plan.rating_choice,
    )?;
    if comparable_track(&fresh.keeper) != comparable_track(&plan.keeper)
        || comparable_track(&fresh.duplicate) != comparable_track(&plan.duplicate)
    {
        return Err(DuplicateResolveError::Conflict(
            "Either track changed while its tags were being written; review the pair and try again"
                .to_string(),
        ));
    }

    let keeper_id = fresh.keeper.id;
    let duplicate_id = fresh.duplicate.id;
    let raw_plays = load_raw_plays(conn, keeper_id, duplicate_id)?;

    // Reuse the same catalog metadata writer as PATCH /metadata. The HTTP
    // layer has already written these exact chosen values to the keeper file.
    update_track_metadata_by_id(conn, keeper_id, &fresh.metadata)?;
    let merged_keeper =
        get_track_by_id(conn, keeper_id)?.ok_or(DuplicateResolveError::NotFound(keeper_id))?;
    let deltas = compute_rollup_deltas(&raw_plays, &fresh.keeper, &fresh.duplicate, &merged_keeper);

    let play_count = fresh
        .keeper
        .play_count
        .checked_add(fresh.duplicate.play_count)
        .ok_or_else(|| {
            DuplicateResolveError::Conflict("Merged play count overflows".to_string())
        })?;
    let last_played_at = match (fresh.keeper.last_played_at, fresh.duplicate.last_played_at) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    conn.execute(
        "UPDATE tracks SET rating = ?1, play_count = ?2, last_played_at = ?3 WHERE id = ?4",
        rusqlite::params![merged_rating(&fresh), play_count, last_played_at, keeper_id],
    )?;
    if let Some(mtime_secs) = file_write.mtime_secs {
        conn.execute(
            "UPDATE tracks SET mtime_secs = ?1 WHERE id = ?2",
            rusqlite::params![mtime_secs, keeper_id],
        )?;
    }
    if let Some(content_hash) = &file_write.content_hash {
        conn.execute(
            "UPDATE tracks SET content_hash = ?1 WHERE id = ?2",
            rusqlite::params![content_hash, keeper_id],
        )?;
    }

    conn.execute(
        "UPDATE play_history SET track_id = ?1 WHERE track_id = ?2",
        rusqlite::params![keeper_id, duplicate_id],
    )?;
    conn.execute(
        "UPDATE rating_history SET track_id = ?1 WHERE track_id = ?2",
        rusqlite::params![keeper_id, duplicate_id],
    )?;
    merge_playlist_membership(conn, keeper_id, duplicate_id)?;
    merge_track_rollups(conn, keeper_id, duplicate_id)?;
    apply_rollup_deltas(conn, &deltas)?;

    let archived_at = now_secs()?;
    let archived = conn.execute(
        "UPDATE tracks SET archived_at = ?1, deleted_at = ?1
         WHERE id = ?2 AND archived_at IS NULL AND deleted_at IS NULL",
        rusqlite::params![archived_at, duplicate_id],
    )?;
    if archived != 1 {
        return Err(DuplicateResolveError::Conflict(
            "The losing track changed before it could be archived".to_string(),
        ));
    }

    let keeper =
        get_track_by_id(conn, keeper_id)?.ok_or(DuplicateResolveError::NotFound(keeper_id))?;
    let archived_loser = get_track_by_id_including_hidden(conn, duplicate_id)?
        .ok_or(DuplicateResolveError::NotFound(duplicate_id))?;
    Ok(DuplicateResolveResponse {
        keeper,
        archived_loser,
    })
}

/// Merge one validated pair and archive the loser in a single DB transaction.
/// The loser's file and path are untouched. See the module documentation for
/// the intentionally documented file-write/DB partial-failure boundary.
pub fn resolve_duplicate(
    conn: &Connection,
    plan: &DuplicateResolutionPlan,
    file_write: &DuplicateFileWrite,
) -> ResolveResult<DuplicateResolveResponse> {
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let result = resolve_in_transaction(conn, plan, file_write);
    match result {
        Ok(response) => {
            if let Err(error) = conn.execute_batch("COMMIT") {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(DuplicateResolveError::database(error));
            }
            Ok(response)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

/// Make an archived row visible again without moving its file. Merged history
/// stays with the keeper; play counters are rebuilt from any raw rows still
/// pointing at the unarchived row (normally zero after a resolve).
pub fn unarchive_track(conn: &Connection, id: i64) -> ResolveResult<CatalogTrack> {
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let result = (|| {
        let track = get_track_by_id_including_hidden(conn, id)?
            .ok_or(DuplicateResolveError::NotFound(id))?;
        if track.archived_at.is_none() {
            return Err(DuplicateResolveError::Conflict(format!(
                "Track {id} is not archived"
            )));
        }
        let root_live: i64 = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM roots WHERE id = ?1 AND deleted_at IS NULL)",
            [track.root_id],
            |row| row.get(0),
        )?;
        if root_live == 0 {
            return Err(DuplicateResolveError::Conflict(
                "Re-add the track's library root before unarchiving it".to_string(),
            ));
        }
        conn.execute(
            "UPDATE tracks SET
                archived_at = NULL,
                deleted_at = NULL,
                play_count = (SELECT COUNT(*) FROM play_history WHERE track_id = ?1),
                last_played_at = (SELECT MAX(played_at) FROM play_history WHERE track_id = ?1)
             WHERE id = ?1 AND archived_at IS NOT NULL",
            [id],
        )?;
        get_track_by_id(conn, id)?.ok_or(DuplicateResolveError::NotFound(id))
    })();
    match result {
        Ok(track) => {
            if let Err(error) = conn.execute_batch("COMMIT") {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(DuplicateResolveError::database(error));
            }
            Ok(track)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}
