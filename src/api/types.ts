/**
 * Named aliases for the generated wire types.
 *
 * `schema.d.ts` is machine-generated and awkward to import from
 * (`components["schemas"]["CatalogTrack"]`), so everything the apps actually
 * touch gets a plain name here. Renaming a field in Rust changes the generated
 * type, which breaks compilation at every use site — that is the point.
 */

import type { components, operations } from "./schema";

type Schemas = components["schemas"];

/**
 * Drops the `?` from a generated response type.
 *
 * A Rust `Option<T>` becomes a not-required OpenAPI property, so the generator
 * emits `title?: string | null`. But serde has no `skip_serializing_if` on these
 * fields, so the key is *always* in the JSON — it is just `null` when empty.
 * `?` would force every read site through an `undefined` check that can never
 * happen. Applied only to response bodies; request bodies really are optional.
 */
type AlwaysPresent<T> = Required<T>;

/**
 * The same normalisation applied to whatever an endpoint returns — an object,
 * an array of them, or nothing. Shallow on purpose: it drops the `?` the
 * generator puts on `Option<T>` fields, without touching a genuinely optional
 * nested field (`CastSessionStatus.position_secs` really can be absent, since
 * that one *does* carry `skip_serializing_if`).
 */
export type Present<T> = T extends readonly (infer E)[]
  ? E extends object
    ? Required<E>[]
    : T
  : T extends object
    ? Required<T>
    : T;

// ---------------------------------------------------------------- catalog ---

type CatalogTrackWire = AlwaysPresent<Schemas["CatalogTrack"]>;
/** Lifecycle keys are optional on cached/older-server catalog objects. */
export type CatalogTrack = Omit<CatalogTrackWire, "archived_at" | "deleted_at"> & {
  archived_at?: number | null;
  deleted_at?: number | null;
};
/** The resolve response proves both markers on its hidden loser. */
export type ArchivedCatalogTrack = CatalogTrack & {
  archived_at: number;
  deleted_at: number;
};
export type DuplicateFieldChoice = Schemas["DuplicateFieldChoice"];
export type DuplicateRatingChoice = Schemas["DuplicateRatingChoice"];
export type DuplicateResolveResponse = Omit<
  AlwaysPresent<Schemas["DuplicateResolveResponse"]>,
  "keeper" | "archived_loser"
> & {
  keeper: CatalogTrack;
  archived_loser: ArchivedCatalogTrack;
};
/** Client-friendly resolve input; the wrapper maps it to snake_case wire keys. */
export interface DuplicateResolveRequest {
  keeperId: number;
  duplicateId: number;
  fieldChoices: Partial<Record<string, DuplicateFieldChoice>>;
  ratingChoice?: DuplicateRatingChoice;
  backupBeforeWrite?: boolean;
}

export type LibraryStats = AlwaysPresent<Schemas["LibraryStats"]>;
export type TrackLyrics = AlwaysPresent<Schemas["TrackLyrics"]>;
export type TrackMetadata = AlwaysPresent<Schemas["TrackMetadata"]>;
export type MetadataUpdate = Schemas["MetadataUpdate"];
export type TrackBackupRecord = AlwaysPresent<Schemas["TrackBackupRecord"]>;
export type BatchMetadataItem = Schemas["BatchMetadataItem"];
export type MatchCandidate = AlwaysPresent<Schemas["MatchCandidate"]>;
export type RenameCollision = AlwaysPresent<Schemas["RenameCollision"]>;
export type SmartTransformEntryStatus = Schemas["SmartTransformEntryStatus"];
export type SmartTransformManifestStatus = Schemas["SmartTransformManifestStatus"];
export type SmartTransformDiffItem = AlwaysPresent<Schemas["SmartTransformDiffItem"]>;
export type SmartTransformDryRunResponse = AlwaysPresent<Schemas["SmartTransformDryRunResponse"]>;
export type SmartTransformManifestEntry = AlwaysPresent<Schemas["SmartTransformManifestEntry"]>;
export type SmartTransformManifestSummary = AlwaysPresent<Schemas["SmartTransformManifestSummary"]>;
export type SmartTransformManifestDetail = Omit<
  AlwaysPresent<Schemas["SmartTransformManifestDetail"]>,
  "entries"
> & { entries: SmartTransformManifestEntry[] };
/** Client-friendly plan shape; wrappers map it to the wire's `track_id`. */
export interface SmartTransformPlanItem {
  id: number;
  newPath: string;
}

// -------------------------------------------------- listening statistics ---

export type ListeningSummary = AlwaysPresent<Schemas["ListeningSummary"]>;
export type ListeningWeek = AlwaysPresent<Schemas["ListeningWeek"]>;
export type ClockBucket = AlwaysPresent<Schemas["ClockBucket"]>;
export type TopTrackStat = AlwaysPresent<Schemas["TopTrackStat"]>;
export type TopArtistStat = AlwaysPresent<Schemas["TopArtistStat"]>;
export type TopAlbumStat = AlwaysPresent<Schemas["TopAlbumStat"]>;
/** Request body for `POST /api/tracks/{id}/play` — really is optional. */
export type RecordPlayBody = Schemas["RecordPlayBody"];

/** Year-end Wrapped report from `GET /api/stats/wrapped` (2027+). */
export type WrappedReport = Schemas["WrappedReport"];
/** One ranked Wrapped entry (artist, album, genre, release year, device). */
export type WrappedEntityStat = Schemas["WrappedEntityStat"];

// ---------------------------------------------------------------- profiles ---

/** One listening profile; profile 1 ("You") is the invisible default (NER-326). */
export type Profile = AlwaysPresent<Schemas["Profile"]>;
/** Request body for `POST /api/profiles`. */
export type ProfileBody = Schemas["ProfileBody"];

// --------------------------------------------------------------- playback ---

/** Latest opt-in Continue Listening state for a listening profile. */
export type PlaybackState = AlwaysPresent<Schemas["PlaybackState"]>;
/** Client-published Continue Listening state; `updated_at` is server-owned. */
export type PlaybackStateInput = Schemas["PlaybackStateInput"];
export type DeletePlaybackStateBody = Schemas["DeletePlaybackStateBody"];

// -------------------------------------------------------------- playlists ---

export type Playlist = AlwaysPresent<Schemas["Playlist"]>;
export type PlaylistTrackEntry = AlwaysPresent<Schemas["PlaylistTrackEntry"]>;

// ------------------------------------------------------------------- cast ---

export type CastDevice = AlwaysPresent<Schemas["CastDevice"]>;
export type CastSessionStatus = Schemas["CastSessionStatus"];
export type CastStatusResponse = Schemas["CastStatusResponse"];

// ----------------------------------------------------------------- system ---

export type AdminHealthResponse = AlwaysPresent<Schemas["AdminHealthResponse"]>;
export type BrowseEntry = AlwaysPresent<Schemas["BrowseEntry"]>;
export type BrowseResponse = AlwaysPresent<Schemas["BrowseResponse"]>;
export type ConfigEntry = AlwaysPresent<Schemas["ConfigEntry"]>;
export type ConfigSectionView = AlwaysPresent<Schemas["ConfigSectionView"]>;
export type RescanResult = AlwaysPresent<Schemas["RescanResult"]>;
export type ScanFailure = AlwaysPresent<Schemas["ScanFailure"]>;
export type RootScanPref = AlwaysPresent<Schemas["RootScanPref"]>;
export type ScanRun = Omit<AlwaysPresent<Schemas["ScanRun"]>, "failures"> & {
  failures: ScanFailure[];
};
export type ScanHistoryResponse = Omit<
  AlwaysPresent<Schemas["ScanHistoryResponse"]>,
  "runs" | "root_prefs"
> & {
  runs: ScanRun[];
  root_prefs: RootScanPref[];
};
/** Request bodies for `PUT`/`DELETE /api/admin/scan-prefs`. */
export type ScanPrefsBody = Schemas["ScanPrefsBody"];
export type DeleteScanPrefsBody = Schemas["DeleteScanPrefsBody"];
export type FetchedImage = AlwaysPresent<Schemas["FetchedImage"]>;
export type ErrorResponse = AlwaysPresent<Schemas["ErrorResponse"]>;

/**
 * The default page size of `GET /api/tracks`, straight out of the spec rather
 * than repeated as a magic 500 in each app.
 *
 * Three separate "only the first 500 tracks load" bugs — one per client — came
 * from hard-coding this and forgetting to loop. Prefer {@link fetchAllTracks}
 * or {@link streamTracks} in `endpoints.ts` over paging by hand.
 */
export const TRACKS_PAGE_SIZE = 500;

/** One page of the catalog, plus the total the server reported. */
export interface TracksPage {
  tracks: CatalogTrack[];
  /** Value of the `X-Total-Count` response header. */
  total: number;
}

export type { components, operations };
