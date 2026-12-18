//! Year-end "Wrapped" report (2027+), computed only from the durable rollups
//! (`play_history_daily_profiles`, `play_history_weekly_profiles`,
//! `play_hour_year_profiles`, `play_rollup_entities`, `discoveries`,
//! `rating_history`), so it still answers in later years after
//! `prune_play_history` has dropped the raw play rows. All calendar fields use
//! server-local time, same as the clock endpoint.

use rusqlite::Connection;
use serde::Serialize;

/// Listening totals for the year.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedTotals {
    pub plays: i64,
    pub listening_secs: i64,
    pub distinct_tracks: i64,
    pub distinct_artists: i64,
    pub distinct_albums: i64,
}

/// One ranked entry for a non-track entity (artist, album, genre, release
/// year, device). `key` is the entity name, the year as a string, or the
/// device name.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedEntityStat {
    pub key: String,
    pub seconds: i64,
    pub plays: i64,
}

/// One ranked track, resolved to its catalog title and artist.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedTopTrack {
    pub track_id: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub seconds: i64,
    pub plays: i64,
}

/// One day of the year with listening in it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedDay {
    pub day_unix: i64,
    pub plays: i64,
    pub listening_secs: i64,
}

/// One (epoch-aligned) week of the year with listening in it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedWeek {
    pub week_unix: i64,
    pub plays: i64,
    pub listening_secs: i64,
}

/// Plays and seconds per hour of day (0–23, server-local) for the year.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedHourBucket {
    pub hour: i64,
    pub plays: i64,
    pub listening_secs: i64,
}

/// Plays and seconds per weekday (0 = Sunday … 6 = Saturday, server-local).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedWeekdayBucket {
    pub weekday: i64,
    pub plays: i64,
    pub listening_secs: i64,
}

/// One cell of the weekday×hour heatmap, server-local.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedHeatCell {
    pub weekday: i64,
    pub hour: i64,
    pub listening_secs: i64,
}

/// Streak and peak-day facts for the year.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedStreak {
    /// Longest run of consecutive days with at least one play.
    pub longest_run_days: i64,
    pub best_day_unix: Option<i64>,
    pub best_day_secs: i64,
}

/// Entities first played inside the year ("new to you").
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedDiscoveries {
    pub artists: Vec<String>,
    pub albums: Vec<String>,
    pub genres: Vec<String>,
    pub track_count: i64,
}

/// Rating activity for the year (library-global, not per profile).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedRatings {
    /// Rating events in the year, including clears.
    pub events: i64,
    /// Average of the non-NULL ratings given in the year.
    pub average_rating: Option<f64>,
    pub five_stars: i64,
}

/// The full year-end report for one year.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WrappedReport {
    pub year: i64,
    pub totals: WrappedTotals,
    pub top_tracks: Vec<WrappedTopTrack>,
    pub top_artists: Vec<WrappedEntityStat>,
    pub top_albums: Vec<WrappedEntityStat>,
    pub top_genres: Vec<WrappedEntityStat>,
    pub top_years: Vec<WrappedEntityStat>,
    pub devices: Vec<WrappedEntityStat>,
    pub discoveries: WrappedDiscoveries,
    pub streak: WrappedStreak,
    /// Days with plays, oldest first — the daily calendar heatmap.
    pub daily: Vec<WrappedDay>,
    /// Weeks with plays, oldest first — the year week-calendar heatmap.
    pub weekly: Vec<WrappedWeek>,
    pub hours: Vec<WrappedHourBucket>,
    pub weekdays: Vec<WrappedWeekdayBucket>,
    pub heatmap: Vec<WrappedHeatCell>,
    pub ratings: WrappedRatings,
    pub playlists_created: i64,
    pub songs_added_to_playlists: i64,
    pub tracks_added_to_library: i64,
}

const TOP_LIMIT: i64 = 10;
const DISCOVERY_LIST_LIMIT: i64 = 50;

/// `[start, end)` unix bounds of the given year in server-local time. The
/// mid-year timestamp keeps the math clear of any Jan-1 DST weirdness.
fn year_bounds(conn: &Connection, year: i64) -> Result<(i64, i64), String> {
    conn.query_row(
        "SELECT CAST(strftime('%s', CAST(strftime('%s', printf('%d-06-15 12:00:00', ?1)) AS INTEGER), 'unixepoch', 'localtime', 'start of year', 'utc') AS INTEGER),
                CAST(strftime('%s', CAST(strftime('%s', printf('%d-06-15 12:00:00', ?1 + 1)) AS INTEGER), 'unixepoch', 'localtime', 'start of year', 'utc') AS INTEGER)",
        [year],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .map_err(|e| e.to_string())
}

/// `AND profile_id IN (...)` fragment for the per-profile rollup tables, plus
/// the matching bound values. Empty when no filter is given.
fn profile_clause(profiles: Option<&[i64]>) -> (String, Vec<rusqlite::types::Value>) {
    match profiles {
        None | Some([]) => (String::new(), Vec::new()),
        Some(ids) => (
            format!(
                " AND profile_id IN ({})",
                ids.iter().map(|_| "?").collect::<Vec<_>>().join(",")
            ),
            ids.iter()
                .map(|&id| rusqlite::types::Value::Integer(id))
                .collect(),
        ),
    }
}

fn entity_stats(
    conn: &Connection,
    entity_type: &str,
    month_start: i64,
    month_end: i64,
    profiles: Option<&[i64]>,
    limit: i64,
) -> Result<Vec<WrappedEntityStat>, String> {
    let (clause, mut params) = profile_clause(profiles);
    let mut stmt = conn
        .prepare(&format!(
            "SELECT entity_key, COALESCE(SUM(seconds), 0), COALESCE(SUM(plays), 0) \
             FROM play_rollup_entities \
             WHERE entity_type = ? AND month_unix >= ? AND month_unix < ?{clause} \
             GROUP BY entity_key ORDER BY 2 DESC, 3 DESC LIMIT ?"
        ))
        .map_err(|e| e.to_string())?;
    let mut values: Vec<rusqlite::types::Value> = vec![
        rusqlite::types::Value::Text(entity_type.to_string()),
        rusqlite::types::Value::Integer(month_start),
        rusqlite::types::Value::Integer(month_end),
    ];
    values.append(&mut params);
    values.push(rusqlite::types::Value::Integer(limit));
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok(WrappedEntityStat {
                key: r.get(0)?,
                seconds: r.get(1)?,
                plays: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

/// The Wrapped report for `year`, optionally restricted to a set of profiles
/// (absent or empty covers all profiles). Library-side facts (ratings,
/// playlists, catalog growth) are global by design.
pub fn get_wrapped_report(
    conn: &Connection,
    year: i64,
    profiles: Option<&[i64]>,
) -> Result<WrappedReport, String> {
    let now_year: i64 = conn
        .query_row(
            "SELECT CAST(strftime('%Y', 'now', 'localtime') AS INTEGER)",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let year = year.clamp(1970, now_year + 1);
    let (start, end) = year_bounds(conn, year)?;
    let (clause, prof_params) = profile_clause(profiles);

    // Totals from the daily rollup; distinct counts from the entity rollup.
    let mut params: Vec<rusqlite::types::Value> = vec![
        rusqlite::types::Value::Integer(start),
        rusqlite::types::Value::Integer(end),
    ];
    params.extend(prof_params.iter().cloned());
    let totals_row = conn.query_row(
        &format!(
            "SELECT COALESCE(SUM(plays), 0), COALESCE(SUM(listening_secs), 0) \
             FROM play_history_daily_profiles WHERE day_unix >= ? AND day_unix < ?{clause}"
        ),
        rusqlite::params_from_iter(params.iter()),
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    )
    .map_err(|e| e.to_string())?;
    let mut distinct: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    {
        let (clause, mut pp) = profile_clause(profiles);
        let mut values: Vec<rusqlite::types::Value> = vec![
            rusqlite::types::Value::Integer(start),
            rusqlite::types::Value::Integer(end),
        ];
        values.append(&mut pp);
        let mut stmt = conn
            .prepare(&format!(
                "SELECT entity_type, COUNT(DISTINCT entity_key) FROM play_rollup_entities \
                 WHERE month_unix >= ? AND month_unix < ? \
                 AND entity_type IN ('track', 'artist', 'album'){clause} \
                 GROUP BY entity_type"
            ))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (k, v) = row.map_err(|e| e.to_string())?;
            distinct.insert(k, v);
        }
    }

    // Top tracks, joined to the catalog for title/artist.
    let (clause, mut pp) = profile_clause(profiles);
    let mut values: Vec<rusqlite::types::Value> = vec![
        rusqlite::types::Value::Integer(start),
        rusqlite::types::Value::Integer(end),
    ];
    values.append(&mut pp);
    values.push(rusqlite::types::Value::Integer(TOP_LIMIT));
    let mut stmt = conn
        .prepare(&format!(
            "SELECT CAST(e.entity_key AS INTEGER), t.title, t.artist, \
                    COALESCE(SUM(e.seconds), 0), COALESCE(SUM(e.plays), 0) \
             FROM play_rollup_entities e \
             JOIN tracks t ON t.id = CAST(e.entity_key AS INTEGER) \
             WHERE e.entity_type = 'track' AND e.month_unix >= ? AND e.month_unix < ?{clause} \
             GROUP BY e.entity_key ORDER BY 4 DESC, 5 DESC LIMIT ?"
        ))
        .map_err(|e| e.to_string())?;
    let top_tracks: Vec<WrappedTopTrack> = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok(WrappedTopTrack {
                track_id: r.get(0)?,
                title: r.get(1)?,
                artist: r.get(2)?,
                seconds: r.get(3)?,
                plays: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let top_artists = entity_stats(conn, "artist", start, end, profiles, TOP_LIMIT)?;
    let top_albums = entity_stats(conn, "album", start, end, profiles, TOP_LIMIT)?;
    let top_genres = entity_stats(conn, "genre", start, end, profiles, TOP_LIMIT)?;
    let top_years = entity_stats(conn, "year", start, end, profiles, TOP_LIMIT)?;
    let devices = entity_stats(conn, "device", start, end, profiles, TOP_LIMIT)?;

    // Discoveries first played inside the year.
    let (clause, mut pp) = profile_clause(profiles);
    let mut values: Vec<rusqlite::types::Value> = vec![
        rusqlite::types::Value::Integer(start),
        rusqlite::types::Value::Integer(end),
    ];
    values.append(&mut pp);
    let mut stmt = conn
        .prepare(&format!(
            "SELECT entity_type, entity_key FROM discoveries \
             WHERE first_played_at >= ? AND first_played_at < ?{clause} \
             ORDER BY first_played_at"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut artists = Vec::new();
    let mut albums = Vec::new();
    let mut genres = Vec::new();
    let mut track_count: i64 = 0;
    for row in rows {
        let (t, k) = row.map_err(|e| e.to_string())?;
        match t.as_str() {
            "artist" => artists.push(k),
            "album" => albums.push(k),
            "genre" => genres.push(k),
            "track" => track_count += 1,
            _ => {}
        }
    }
    artists.truncate(DISCOVERY_LIST_LIMIT as usize);
    albums.truncate(DISCOVERY_LIST_LIMIT as usize);
    genres.truncate(DISCOVERY_LIST_LIMIT as usize);

    // Daily and weekly calendars.
    let daily: Vec<WrappedDay> = {
        let (clause, mut pp) = profile_clause(profiles);
        let mut values: Vec<rusqlite::types::Value> = vec![
            rusqlite::types::Value::Integer(start),
            rusqlite::types::Value::Integer(end),
        ];
        values.append(&mut pp);
        let mut stmt = conn
            .prepare(&format!(
                "SELECT day_unix, SUM(plays), SUM(listening_secs) \
                 FROM play_history_daily_profiles \
                 WHERE day_unix >= ? AND day_unix < ?{clause} \
                 GROUP BY day_unix ORDER BY day_unix"
            ))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |r| {
                Ok(WrappedDay {
                    day_unix: r.get(0)?,
                    plays: r.get(1)?,
                    listening_secs: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
    };
    let weekly: Vec<WrappedWeek> = {
        let (clause, mut pp) = profile_clause(profiles);
        let mut values: Vec<rusqlite::types::Value> = vec![
            rusqlite::types::Value::Integer(start),
            rusqlite::types::Value::Integer(end),
        ];
        values.append(&mut pp);
        let mut stmt = conn
            .prepare(&format!(
                "SELECT week_unix, SUM(plays), SUM(listening_secs) \
                 FROM play_history_weekly_profiles \
                 WHERE week_unix >= ? AND week_unix < ?{clause} \
                 GROUP BY week_unix ORDER BY week_unix"
            ))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |r| {
                Ok(WrappedWeek {
                    week_unix: r.get(0)?,
                    plays: r.get(1)?,
                    listening_secs: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
    };

    // Streak + best day from the daily series.
    let mut longest = 0i64;
    let mut run = 0i64;
    let mut prev: Option<i64> = None;
    let mut best_day_unix: Option<i64> = None;
    let mut best_day_secs = 0i64;
    for d in &daily {
        if d.plays > 0 {
            run = match prev {
                Some(p) if d.day_unix - p == 86_400 => run + 1,
                _ => 1,
            };
            longest = longest.max(run);
        } else {
            run = 0;
        }
        if d.listening_secs > best_day_secs {
            best_day_secs = d.listening_secs;
            best_day_unix = Some(d.day_unix);
        }
        prev = Some(d.day_unix);
    }

    // Hour / weekday / weekday×hour for the year.
    let (clause, mut pp) = profile_clause(profiles);
    let mut values: Vec<rusqlite::types::Value> =
        vec![rusqlite::types::Value::Integer(year)];
    values.append(&mut pp);
    let mut stmt = conn
        .prepare(&format!(
            "SELECT hour, SUM(plays), SUM(listening_secs) FROM play_hour_year_profiles \
             WHERE year = ?{clause} GROUP BY hour ORDER BY hour"
        ))
        .map_err(|e| e.to_string())?;
    let hours: Vec<WrappedHourBucket> = {
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |r| {
                Ok(WrappedHourBucket {
                    hour: r.get(0)?,
                    plays: r.get(1)?,
                    listening_secs: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
    };
    let mut stmt = conn
        .prepare(&format!(
            "SELECT weekday, SUM(plays), SUM(listening_secs) FROM play_hour_year_profiles \
             WHERE year = ?{clause} GROUP BY weekday ORDER BY weekday"
        ))
        .map_err(|e| e.to_string())?;
    let weekdays: Vec<WrappedWeekdayBucket> = {
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |r| {
                Ok(WrappedWeekdayBucket {
                    weekday: r.get(0)?,
                    plays: r.get(1)?,
                    listening_secs: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
    };
    let mut stmt = conn
        .prepare(&format!(
            "SELECT weekday, hour, SUM(listening_secs) FROM play_hour_year_profiles \
             WHERE year = ?{clause} GROUP BY weekday, hour"
        ))
        .map_err(|e| e.to_string())?;
    let heatmap: Vec<WrappedHeatCell> = {
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |r| {
                Ok(WrappedHeatCell {
                    weekday: r.get(0)?,
                    hour: r.get(1)?,
                    listening_secs: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
    };

    // Library-side facts (global, not per profile).
    let ratings: WrappedRatings = conn
        .query_row(
            "SELECT COUNT(*), AVG(rating), COALESCE(SUM(rating = 5), 0) \
             FROM rating_history WHERE rated_at >= ? AND rated_at < ?",
            rusqlite::params![start, end],
            |r| {
                Ok(WrappedRatings {
                    events: r.get(0)?,
                    average_rating: r.get(1)?,
                    five_stars: r.get(2)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;
    let playlists_created: i64 = conn.query_row(
        "SELECT COUNT(*) FROM playlists WHERE created_at >= ? AND created_at < ?",
        rusqlite::params![start, end],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())?;
    let songs_added_to_playlists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM playlist_tracks WHERE added_at >= ? AND added_at < ?",
        rusqlite::params![start, end],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())?;
    let tracks_added_to_library: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tracks WHERE created_at >= ? AND created_at < ? AND deleted_at IS NULL AND archived_at IS NULL",
        rusqlite::params![start, end],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())?;

    Ok(WrappedReport {
        year,
        totals: WrappedTotals {
            plays: totals_row.0,
            listening_secs: totals_row.1,
            distinct_tracks: *distinct.get("track").unwrap_or(&0),
            distinct_artists: *distinct.get("artist").unwrap_or(&0),
            distinct_albums: *distinct.get("album").unwrap_or(&0),
        },
        top_tracks,
        top_artists,
        top_albums,
        top_genres,
        top_years,
        devices,
        discoveries: WrappedDiscoveries {
            artists,
            albums,
            genres,
            track_count,
        },
        streak: WrappedStreak {
            longest_run_days: longest,
            best_day_unix,
            best_day_secs,
        },
        daily,
        weekly,
        hours,
        weekdays,
        heatmap,
        ratings,
        playlists_created,
        songs_added_to_playlists,
        tracks_added_to_library,
    })
}
