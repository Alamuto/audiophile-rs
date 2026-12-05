# Apêndice: as funções do Antra, módulo por módulo

Gerado da árvore do `Antra-main` (05/12/2026), sem os testes nem o frontend web. Cada função herda o veredito
do seu módulo; os motivos e as funções que se destacam estão em `ANTRA.md`. Depois do travessão vem a primeira
linha da docstring ou do comentário, quando existe. São só nomes: nada daqui é copiado para o código (o Antra é Elastic License 2.0).

## `antra/__init__.py` (1 linhas): já temos


## `antra/__main__.py` (694 linhas): já temos

_Antra CLI entry point._

- `def _choose_from_rank_group`
- `def _choose_numbered_option`
- `def print_summary`
- `def print_preview`
- `def print_inspection`
- `def choose_source_preference`
- `def choose_output_format`
- `def print_duplicate_albums`
- `def print_duplicate_songs`
- `def print_dedupe_report`
- `def print_song_dedupe_report`
- `def print_user_library`
- `def choose_library_selections`
- `def print_bulk_progress`
- `def print_cleanup_candidates`
- `def print_cleanup_report`
- `def confirm_cleanup`
- `def confirm_song_dedupe`
- `def process_resources`
- `def process_library_mode`
- `def main`
- `def run`

## `antra/cli/__init__.py` (0 linhas): já temos


## `antra/cli/spotify_cli.py` (295 linhas): adotar a ideia (R4)

_CLI commands for Spotify account management._

- `def setup_spotify_cli`
- `def handle_spotify_cli`

## `antra/core/__init__.py` (1 linhas): já temos


## `antra/core/amazon_music_fetcher.py` (734 linhas): não adotar

_Amazon Music URL fetcher — extracts track lists from Amazon Music URLs._

- `def is_amazon_music_url` — Return True if the URL looks like an Amazon Music URL.
- `class AmazonMusicFetcher` — Resolves Amazon Music URLs to lists of TrackMetadata.
- `def _get_dq` — Extract a double-quoted HTML attribute value, unescaping HTML entities.
- `def _parse_duration` — Parse a "MM:SS" or "H:MM:SS" duration string into milliseconds.
- `def _parse_iso_duration` — Parse an ISO 8601 duration string (e.g. "PT3M42S", "PT1H2M3S") into milliseconds.
- `def __init__`
- `def fetch` — Resolve an Amazon Music URL to a list of TrackMetadata objects.
- `def _parse_url` — Return (domain, url_type, asin). Raises ValueError on bad URLs.
- `def _fetch_track` — Fetch a single track's metadata from the track detail page.
- `def _fetch_album` — Fetch album track listing from the album detail page.
- `def _fetch_playlist` — Fetch playlist track listing from the playlist detail page.
- `def _get_page` — Fetch an Amazon Music page. Uses Googlebot UA which causes Amazon
- `def _get_page_with_cookies` — Retry the page request using Amazon session cookies.
- `def _parse_track_page` — Parse a /tracks/{ASIN} page.
- `def _parse_tracklist_page` — Parse an album or playlist page.
- `def _parse_jsonld_album` — Parse schema.org JSON-LD embedded in the album page.
- `def _assign_disc_numbers_from_html` — Scan the album HTML for disc section headers and stamp disc_number on tracks.
- `def _extract_album_metadata` — Extract album name and artwork URL from the page's detail header.
- `def fetch_artist_discography_info` — Return artist metadata + full album list for the discography picker UI.

## `antra/core/apple_fetcher.py` (1099 linhas): não adotar

_Apple Music URL fetcher — extracts track lists from Apple Music URLs._

- `def _clean_itunes_url` — Drop iTunes' `uo=4` tracking parameter from a music.apple.com URL.
- `def _itunes_artwork` — Upscale iTunes' 100x100 thumbnail URL. Returns None unchanged.
- `def _itunes_year` — `1975-10-31T12:00:00Z` -> 1975. None when absent or unparseable.
- `def is_apple_music_url` — Return True if the URL looks like an Apple Music URL.
- `class AppleFetcher` — Resolves Apple Music URLs to lists of TrackMetadata.
- `def __init__`
- `def parse_url` — Parse an Apple Music URL and return (url_type, entity_id) without
- `def fetch` — Resolve an Apple Music URL to a list of TrackMetadata objects.
- `def _fetch_song` — Look up a single song.
- `def _fetch_album` — Fetch all tracks in an album.
- `def _fetch_album_page_context` — Best-effort scrape of album-level page metadata used for foldering and order.
- `def _fetch_playlist` — Fetch tracks from an Apple Music playlist via the Catalog API.
- `def _fetch_playlist_meta` — Return (playlist_name, playlist_artwork_url) from the Catalog API.
- `def _fetch_playlist_name`
- `def _playlist_via_catalog_api` — Paginate through the Apple Music Catalog API to fetch all playlist tracks.
- `def _playlist_via_rss` — Fallback: Apple publishes an RSS feed for curated playlists, e.g. Top Charts.
- `def _get_developer_token` — Get a developer token for the Apple Music Catalog API.
- `def _fetch_token_from_web_player` — Extract the anonymous Apple Music API token from the web player bundle.
- `def _item_to_metadata` — Convert an iTunes API result item to TrackMetadata.
- `def _catalog_item_to_metadata` — Convert an Apple Music Catalog API track attributes dict to TrackMetadata.
- `def fetch_artist_discography_info` — Return artist metadata + full album list for the discography picker UI.
- `def search_artists` — Search Apple Music for artists by name via the iTunes Search API.
- `def search_songs` — Search Apple Music for songs. Returns UI rows, iTunes' order kept.
- `def search_albums` — Search Apple Music for albums. Returns UI rows, iTunes' order kept.
- `def _itunes_search` — One iTunes Search call. Returns [] on any failure, never raises.
- `def _fetch_artist_artwork` — Try to get artist photo from the Apple Music Catalog API.
- `def _split_artists` — Split a combined artist string into individual names.
- `def _upgrade_artwork_url` — Upgrade iTunes thumbnail URL from 100x100 to 1200x1200.
- `def _lookup`
- `def _lookup`
- `def _has_songs`

## `antra/core/apple_library.py` (363 linhas): não adotar

_Apple Music user-library client for the desktop My Library screen._

- `def is_apple_library_url`
- `def extract_apple_library_playlist_id`
- `class AppleLibraryClient` — Fetch a user's Apple Music library (saved songs + library playlists).
- `def __init__`
- `def get_library`
- `def get_saved_songs_tracks`
- `def get_library_playlist_tracks`
- `def _get_saved_songs_count`
- `def _get_all_playlists`
- `def _playlist_summary`
- `def _get_library_playlist_meta`
- `def _iter_collection`
- `def _get_json`
- `def _relaxations` — Yield plainer variants of a rejected parameter set.
- `def _library_song_to_metadata`
- `def _extract_description`
- `def _artwork_url`
- `def _split_artists`

## `antra/core/availability.py` (491 linhas): não adotar

_Album availability helpers for Antra surfaces._

- `def is_supported_album_url`
- `def lookup_album_availability`
- `def _extract_spotify_album_id`
- `def _looks_like_deezer_album`
- `def _extract_deezer_album_id`
- `def _spotify_headers`
- `def _spotify_totp_code`
- `def _spotify_fast_access_token`
- `def _spotify_get_json`
- `def _spotify_partner_album`
- `def _spotify_market_state`
- `def _spotify_public_album_html`
- `def _spotify_allowed_markets_from_html`
- `def _lookup_spotify_album`
- `def _lookup_deezer_album`

## `antra/core/config.py` (556 linhas): já temos

_Configuration management via .env / environment variables._

- `def _split_urls`
- `class Config`
- `def _int_env` — int() an env var, falling back to the default on blank/garbage.
- `def _verify_threshold` — Fingerprint mismatch limit, clamped to a sane band.
- `def load_config` — Load configuration from environment variables.

## `antra/core/control.py` (35 linhas): já temos

_Cooperative download control helpers for future desktop frontends._

- `class DownloadController` — Thread-safe pause/resume/cancel state for long-running downloads.
- `def __init__`
- `def pause`
- `def resume`
- `def cancel`
- `def wait_if_paused`
- `def is_paused`
- `def is_cancelled`

## `antra/core/discovery.py` (385 linhas): não adotar

- `class AppleDiscovery` — Fetches and caches Top Charts and Genre Playlists from Apple Music.
- `class SpotifyDiscovery` — Discovery data from Spotify's personalised home feed.
- `def __init__`
- `def _load_cache`
- `def _save_cache`
- `def get_discovery_data`
- `def get_genres`
- `def _fetch_fresh_data`
- `def _format_item`
- `def __init__`
- `def _load_cache`
- `def _save_cache`
- `def _cache_key`
- `def get_genres` — Spotify's home feed has no genre facet equivalent to Apple's charts.
- `def get_discovery_data`
- `def _fetch_fresh_data`
- `def _best_image` — Largest available cover. The home feed uses several shapes depending
- `def _format_node`

## `antra/core/endpoint_manifest.py` (325 linhas): não adotar

_Runtime endpoint manifest loader._

- `class EndpointManifest`
- `def manifest_fetch_disabled` — True when the desktop layer has already supplied the endpoints.
- `def load_endpoint_manifest` — Load the endpoint manifest from remote, falling back to the local cache.
- `def _fetch_remote_manifest`
- `def _extract_gist_id`
- `def _extract_manifest_from_gist_payload`
- `def _parse_manifest`
- `def _normalize_url_list`
- `def _write_cache`
- `def _read_cache`
- `def health_endpoints`

## `antra/core/engine.py` (2392 linhas): já temos

_Download engine — orchestrates resolve → download → tag → organize._

- `def _is_mount_lost_error` — Return True if the exception looks like the output filesystem vanished.
- `def _is_server_error` — Return True if the exception looks like a remote server 5xx failure.
- `def _summarize_source_error` — Condense an adapter download-failure message into a short chain tag.
- `class EngineConfig`
- `class DownloadEngine`
- `def __init__`
- `def _signal_output_lost` — Record the first mount-loss error so workers can abort fast.
- `def _emit`
- `def _hydrate_track_metadata`
- `def _fetch_lyrics_if_needed`
- `def _enrich_genres_if_needed` — Populate track.genres from MusicBrainz when Spotify didn't provide any.
- `def _enrich_track_metadata_if_needed` — Fill missing metadata (ISRC, track number, release date, genre, artwork) from Deezer + iTunes.
- `def _metadata_debug_snapshot` — Compact metadata snapshot for post-resolve / pre-tag diagnostics.
- `def _log_pre_tag_metadata_diagnostics` — Log a structured before/after enrichment snapshot and flag missing key tags.
- `def _audio_format_from_path`
- `def _quality_label_from_file` — `source_kbps` is the bitrate of the LOSSY file we were handed before any re-encode.
- `def _lossy_source_bitrate_kbps` — Real bitrate of a lossy download, measured from the file; the adapter's own claim
- `def _source_is_lossy_only` — A source that only has lossy audio (YouTube, JioSaavn, Apple without its wrapper) is
- `def _should_convert_output`
- `def _format_conversion_log`
- `def _requires_lossless_output`
- `def _is_lossy_output_mode`
- `def _probe_duration_seconds`
- `def _probe_duration_seconds_with_ffprobe`
- `def _container_is_unreadable` — True only when a probing tool ran successfully as a process and still
- `def _audio_verification_problem` — Reason to reject `file_path` as the wrong recording, else None.
- `def _strict_format_problem` — Reject a lossy file delivered under a lossless output format
- `def _final_delivery_problem` — Last gate before a track is counted as delivered (v1.1.8 BUG-6 defect B).
- `def _is_truncated_download`
- `def _get_truncation_reason`
- `def _get_tiny_lossless_file_reason`
- `def _is_truncated_flac_by_size`
- `def _get_flac_truncation_reason` — Detect truncated FLAC downloads by comparing actual file size against
- `def _fails_flac_decode_probe` — Return True when ffmpeg cannot fully decode the FLAC cleanly.
- `def _discard_file`
- `def _output_base_snapshot` — Files already sitting at this output stem before a download attempt.
- `def _cleanup_failed_attempt` — Remove any file that appeared at this output stem during a failed
- `def _stash_for_overwrite` — Move the existing file aside before an overwrite re-download.
- `def _finish_overwrite_stash`
- `def _retag_existing` — tag_only: refresh an existing file's tags without re-downloading it.
- `def download_track` — Full pipeline for a single track.
- `def _download_track_impl`
- `def _take_prefetched` — Consume the prefetched resolution for a track, if one is ready.
- `def _prefetch_worker`
- `def _start_prefetch`
- `def _stop_prefetch`
- `def _warn_if_platform_pin_unavailable` — Emit ONE notice when the pasted platform cannot serve this download.
- `def _write_sidecars` — Write .cue / .nfo / .json beside the audio, from the files on disk.
- `def _replaygain_active`
- `def _apply_track_replaygain` — Measure one delivered file and write its track gain/peak.
- `def _rg_album_key`
- `def _apply_album_replaygain` — Write album gain/peak for every release this batch delivered in full.
- `def _handle_playlist_orphans` — Report (or, in auto mode, delete) files the playlist no longer holds.
- `def _renumber_playlist` — Rename playlist files to their current positions, in place in `results`.
- `def _common_release_folder` — The one release folder this batch wrote into, or "" if it spans several.
- `def download_playlist` — Download all tracks in a playlist in parallel, returning results in original order.
- `def _severe_mismatch`
- `def _worker`

## `antra/core/events.py` (45 linhas): já temos

_Structured events emitted by the download engine._

- `class EngineEventType`
- `class EngineEvent`

## `antra/core/exceptions.py` (7 linhas): já temos

_Antra Core Exceptions_

- `class AntraError` — Base class for all Antra exceptions.

## `antra/core/external_music_fetcher.py` (1263 linhas): não adotar

_Metadata fetchers for non-Spotify streaming URLs._

- `def _mirror_key` — Key used to authenticate metadata calls against the VPS mirrors.
- `def is_tidal_url`
- `def is_qobuz_url`
- `def is_deezer_url`
- `def _qobuz_failure_hint`
- `class ExternalMusicFetcher` — Resolve TIDAL, Qobuz, and Deezer URLs to normalized track metadata.
- `def __init__`
- `def fetch`
- `def _stamp_request_kind`
- `def _fetch_deezer`
- `def _deezer_walk_tracks` — Walk `/{kind}/{id}/tracks` page by page; never raises.
- `def _deezer_album_tracks`
- `def _deezer_playlist_tracks` — A playlist embeds at most 400 tracks and, like an album, sets no
- `def _deezer_get`
- `def _extract_deezer_kind_id`
- `def _resolve_deezer_shortlink_via_songlink`
- `def _deezer_track`
- `def _best_deezer_cover`
- `def _fetch_qobuz`
- `def _fetch_qobuz_via_mirror` — Fetch Qobuz metadata via the VPS mirror — no local credentials required.
- `def _qobuz_adapter`
- `def _extract_qobuz_kind_id`
- `def _qobuz_track`
- `def _qobuz_image`
- `def _fetch_tidal`
- `def _fetch_tidal_public` — Fetch Tidal metadata via the VPS mirror server — no local session required.
- `def _scrape_tidal_album_page` — Scrape Tidal's album web page for JSON-LD metadata as a fallback.
- `def _scrape_tidal_track_page` — Scrape Tidal's track web page for JSON-LD metadata as a fallback.
- `def _tidal_scrape_artists`
- `def _tidal_scrape_image`
- `def _tidal_track_from_public` — Convert a public Tidal API track object to TrackMetadata.
- `def _tidal_session`
- `def _extract_tidal_kind_id`
- `def _tidal_track`
- `def _tidal_artist_names`
- `def _tidal_artist_name`
- `def _tidal_image`
- `def _resolve_redirect`

## `antra/core/isrc_cache.py` (211 linhas): não adotar

_Persistent Spotify track ID → ISRC cache (v1.1.8 FEAT-6)._

- `def get_isrc_cache` — Return a process-wide ISRCCache for db_path (cached), or None on failure.
- `class ISRCCache` — Spotify track ID → ISRC memory backed by SQLite.
- `def __init__`
- `def default_path`
- `def get` — Return a cached ISRC, "" for a cached negative, or None if unknown.
- `def get_many` — Bulk lookup — one query for a whole playlist rather than N.
- `def put` — Cache an ISRC (or a negative result when isrc is falsy).
- `def put_many` — Cache a batch of resolutions in one transaction.
- `def stats` — Small diagnostic summary (used by tests and logging).

## `antra/core/isrc_enricher.py` (433 linhas): não adotar

_Spotify track ID -> ISRC enrichment._

- `def spotify_id_to_gid` — Convert a 22-char base62 Spotify id to the 32-char hex GID spclient uses.
- `def _date_from_spclient` — spclient gives {'year': 2022, 'month': 10, 'day': 28}; any part may be absent.
- `class ISRCEnricher`
- `def guessed_isrc_is_acceptable` — True when a text-search hit is a safe enough basis for borrowing its ISRC.
- `def __init__`
- `def _open_session`
- `def _close_session`
- `def _generate_totp`
- `def _get_anonymous_token`
- `def _refresh_token` — Refresh once for all workers: only the first thread to see a 401 fetches.
- `def _fetch_track_meta_via_gid` — Return (status, meta). status is 'ok', 'missing', 'throttled' or 'error'.
- `def _fetch_isrc_via_gid` — Single-track ISRC lookup (kept for callers of the old helper).
- `def _apply_meta` — Fill gaps only. Returns True when an ISRC was set.
- `def enrich_tracks` — Fill missing ISRCs (and track/disc/date gaps). Returns ISRCs filled.
- `def enrich_via_gid` — Alias kept in step with the Antra-Web copy, which calls it by this name.
- `def work`

## `antra/core/metadata_enricher.py` (920 linhas): adotar a ideia, em parte (R2.6, R4)

_Centralized metadata enrichment pipeline._

- `def _clean_search_title` — Drop version/mix/remaster suffixes so catalog lookups hit the base track.
- `def _cache_key`
- `class MetadataEnricher` — Fill TrackMetadata gaps from adapters + free external APIs.
- `def _apply_cache`
- `def _merge_source_meta` — Apply metadata from the winning adapter's source API response.
- `def _enrich_from_deezer`
- `def _deezer_isrc_enrich` — Look up a track by ISRC on Deezer, then fetch the album for genre/label/art.
- `def _deezer_album_enrich` — Fetch Deezer album by ID and extract genre, label, hi-res artwork.
- `def _apply_album_cache`
- `def _ensure_release_year` — Last-resort year fill: Deezer track-by-ISRC carries a reliable release_date.
- `def _enrich_from_itunes`
- `def _enrich_from_musicbrainz`
- `def _mb_label_iswc_lookup`
- `def _mb_text_search_genre`
- `def _lyrics_apple_mirrors` — Apple mirror pool for the lyrics fetcher (v1.1.8 FEAT-9).
- `def _lyrics_mirror_key`
- `def _enrich_lyrics`
- `def _upgrade_artwork` — Always attempt iTunes 3000×3000 — the highest resolution free art source.
- `def _is_spotify_art`
- `def _artist_plausible` — Is `candidate_artist` plausibly the same act as ours?
- `def _album_titles_match`
- `def _normalize_release_title`
- `def _score_similarity`
- `def enrich` — Enrich track in-place.  Never raises — silently degrades on any failure.

## `antra/core/models.py` (196 linhas): já temos

_Core data models for Antra._

- `class AudioFormat`
- `class DownloadStatus`
- `class TrackMetadata` — Normalized track metadata from Spotify.
- `class SearchResult` — Result from a source adapter search.
- `class DownloadResult` — Outcome of a download attempt.
- `class SpotifyPlaylistSummary` — Spotify playlist or collection entry available to the current user.
- `class SpotifyLibrary` — Current user library overview for playlist selection flows.
- `class PlaylistFailure` — Per-playlist failure captured during bulk fetch/download.
- `class BulkDownloadProgress` — Progress notification emitted while processing multiple playlists.
- `class BulkDownloadReport` — Combined results for a multi-playlist run.
- `def primary_artist`
- `def artist_string`
- `def duration_seconds`
- `def quality_label`
- `def selection_key`

## `antra/core/musicbrainz_fetcher.py` (68 linhas): já temos

- `def _mb_get`
- `def enrich_metadata` — Query MusicBrainz by ISRC to find missing genres and the ISWC composer code.

## `antra/core/podcast.py` (1138 linhas): não adotar

_Spotify podcast episode fetcher and downloader._

- `class PodcastAlreadyExistsError` — Raised when the episode file already exists on disk (skipped, not failed).
- `class PodcastEpisode`
- `def _gid_hex`
- `def _gid_hex_candidates` — Generate plausible Spotify GID hex values for a base62 Spotify ID.
- `def _extract_id`
- `def _safe_filename`
- `def _id_from_uri` — Extract ID from spotify URI form: spotify:{kind}:{id}
- `def _coerce_duration_ms` — Normalize Spotify duration payloads to integer milliseconds.
- `def _coerce_release_date` — Convert Spotify date/timestamp payloads to YYYY-MM-DD when possible.
- `def _first_image_url` — Best-effort extraction of artwork URL from various Spotify payload shapes.
- `def is_podcast_url` — True if url points to a Spotify episode or show page.
- `class SpotifyPodcastClient` — Fetches Spotify podcast metadata and CDN stream URLs via sp_dc cookie auth.
- `class PodcastDownloader` — Downloads and tags Spotify podcast episodes to disk.
- `def __init__`
- `def __init__`
- `def _get_token`
- `def _fetch_token_via_totp` — Exchange sp_dc cookie for an authenticated Bearer token using the
- `def _fetch_client_token`
- `def _api_headers`
- `def _request` — Request with automatic 401 token refresh and 429 backoff.
- `def _get` — GET with automatic 401 token refresh and 429 Retry-After back-off.
- `def _post`
- `def _pathfinder`
- `def rate_limit` — Enforce inter-download delay and hourly cap.
- `def _fetch_spclient_episode_payload` — Fetch episode payload from Spotify spclient metadata endpoint.
- `def _fetch_episode_via_spclient` — Fetch episode metadata from Spotify's spclient endpoint.
- `def fetch_episode`
- `def fetch_show` — Return (show_name, episodes) for all episodes of a podcast show.
- `def get_stream_url` — Resolve episode ID to a CDN stream URL.
- `def __init__`
- `def download_episode` — Download one episode.  Applies rate-limit delay, resolves stream URL,
- `def _decrypt_episode_if_needed`
- `def _is_encrypted_mp4`
- `def _tag_episode`
- `def _spc_get`

## `antra/core/premium.py` (38 linhas): não adotar

_Session-level cache for Gist-fetched premium server endpoints._

- `def fetch_premium_endpoints` — Fetch premium server endpoint JSON from a raw Gist URL (one-shot, session-cached).

## `antra/core/provider_stats.py` (165 linhas): adotar a ideia (R4)

_Persistent provider (adapter) reliability memory._

- `def get_provider_stats` — Return a process-wide ProviderStats for db_path (cached), or None on failure.
- `class ProviderStats` — Per-adapter success/failure memory backed by SQLite.
- `def __init__`
- `def default_path`
- `def record` — Record one download outcome for an adapter. Failures are non-fatal.
- `def _buckets` — adapter name → bucket (success / neutral / recent-failure).
- `def rank` — Stable-sort adapters: recent-success first, recent-failure last.

## `antra/core/resolver.py` (1589 linhas): já temos

_Multi-source resolver. Tries adapters in priority order (waterfall)._

- `class SourceResolver` — Waterfall resolver: iterates adapters in priority order and returns
- `def __init__`
- `def last_resolve_report` — Return the per-adapter search outcomes from this thread's most recent
- `def record_outcome` — Persist a download outcome for adapter_name (SF-1). Non-fatal.
- `def _album_source_key`
- `def record_album_source_success`
- `def record_album_source_failure`
- `def _preferred_album_adapter_name`
- `def _album_adapter_proven_hires`
- `def _rank_by_stats` — Reorder a single tier by persistent reliability, preserving input order
- `def _rank_within_tiers` — Apply persistent reliability ranking inside each priority tier without
- `def _mark_rate_limited` — Record that an adapter is unreliable; deprioritize it globally for cooldown_seconds.
- `def _is_rate_limited` — Return True if the adapter is still in its rate-limit cooldown window.
- `def _rotate_tier`
- `def _atmos_service` — Return the service an Atmos request is pinned to, or None.
- `def _build_resolve_order` — Build a per-call adapter list for resolve().
- `def _service_adapter_names`
- `def _adapter_matches_service`
- `def _service_label`
- `def platform_pin_is_available` — True when at least one adapter in THIS resolver's chain can serve `service`.
- `def _note_pin_conflict` — Record, ONCE per resolver, that a platform pin could not be honoured.
- `def pin_conflict_notice` — Plain-language, user-facing summary of the pin conflict, or None.
- `def _build_track_resolve_order`
- `def _should_skip_adapter_for_track`
- `def _is_quality_aware_mode`
- `def _is_lossless_only_mode`
- `def _serves_native_lossy` — Can this adapter hand us the REQUESTED lossy format directly?
- `def _has_usable_lossless` — True when a real (non lossy-only) service already produced a result the engine can
- `def _is_lossy_preferred_mode`
- `def _is_lossless16_mode`
- `def _is_lossless24_mode`
- `def _quality_tier`
- `def _prefer_native_lossless_source`
- `def _lossless_sort_key` — Sort key for comparing lossless results across adapters.
- `def _lossless_cmp` — Compare two (result, adapter) candidates. -1 if a < b, 1 if a > b.
- `def _explicit_penalty` — Return a similarity score penalty when prefer_explicit is on, the target
- `def _track_wants_hires` — Return True if Apple Music reports the track is available in hi-res lossless.
- `def _candidate_key`
- `def _meets_quality_aware_threshold`
- `def _result_looks_clean` — Return True if the result appears to be a clean/edited version while
- `def _passes_identity_gate` — Always-on identity sanity gate (v1.1.8 BUG-1) — applied to EVERY
- `def _passes_strict_identity`
- `def _accepts_result_immediately`
- `def resolve` — Waterfall search: try each adapter in priority order.
- `def _parallel_ok`
- `def _search`

## `antra/core/service.py` (2383 linhas): já temos

_Reusable application service for CLI and future desktop frontends._

- `def _is_auth_error` — Return True if the exception looks like a Spotify auth/credential failure.
- `def _split_config_urls`
- `def _parse_enabled_sources`
- `def _merge_amazon_direct_creds_json`
- `def normalize_source_preference`
- `def normalize_source_preferences`
- `def serialize_source_preferences`
- `def detect_atmos_service` — Map a pasted URL to the service whose Atmos mix should be used (FEAT-1).
- `def resolve_atmos_output_format` — Resolve the unified 'atmos' choice to a concrete atmos-<service> format.
- `def _resolve_apple_mirrors` — Apple mirror pool (v1.1.8 FEAT-9).
- `def _resolve_deezer_mirrors` — Deezer mirror for lyrics: env/config first, else the endpoint manifest.
- `def _validated_supporter_mirror_key` — A personal key the desktop layer has already validated as a supporter key.
- `def _resolve_mirror_api_key` — Key used to authenticate against the mirror servers.
- `def normalize_output_format`
- `def describe_source_preference`
- `def describe_output_format`
- `def _fetch_gist_apple_mirror` — Fetch the Apple mirror URL from mirrors.txt on the Gist.
- `class RuntimeOptions`
- `class AntraService` — Coordinates config, Spotify metadata, adapters, and downloads.
- `def __init__`
- `def build_runtime_config`
- `def _filter_adapters_by_source_preference`
- `def validate_config`
- `def build_adapters` — Build the active download chain for the app.
- `def _enrich_isrcs` — Bulk-enrich ISRCs and release dates for Spotify-sourced tracks missing them.
- `def _stamp_disc_totals` — Normalize disc numbering, year, and track order across each album group.
- `def _album_group_key`
- `def _infer_apple_album_disc_numbers_from_source_order`
- `def _disc_track_numbers_look_reliable`
- `def fetch_playlist_tracks`
- `def _apply_source_intent`
- `def _infer_request_kind`
- `def _apply_request_kind`
- `def _fill_missing_years` — For any track still missing release_year after the metadata fetch,
- `def _preserve_track_identity`
- `def _should_preserve_source_album_metadata`
- `def _enrich_apple_tracks_with_spotify_metadata`
- `def _hydrate_track_from_spotify_search`
- `def _spotify_candidate_matches_track`
- `def enrich_tracks_for_download`
- `def _fetch_apple_tracks`
- `def _fetch_apple_library_tracks`
- `def _fetch_soundcloud_tracks`
- `def _fetch_external_music_tracks`
- `def _fetch_spotfetch_tracks`
- `def _fetch_youtube_music_tracks`
- `def _fetch_liked_songs_tracks` — Fetch Liked Songs via GraphQL Partner API and convert to TrackMetadata.
- `def _liked_songs_to_metadata` — Convert raw liked-songs dicts (from SpotifyLibraryClient) to TrackMetadata.
- `def _fetch_amazon_music_tracks`
- `def search_artists` — Search for artists by name. Returns scored results for the UI.
- `def search_catalog` — Search the catalogue for songs, albums or artists.
- `def _search_spotify_catalog` — Partner GraphQL first, then the public Web API. [] if both fail.
- `def _make_spotify_client`
- `def _fetch_via_metadata_proxy` — Fetch Spotify metadata via VPS proxy to bypass ISP throttling of Spotify APIs.
- `def _fetch_tracks_with_client`
- `def login_spotify_user`
- `def logout_spotify_user`
- `def has_spotify_user_login`
- `def get_user_library`
- `def select_playlists`
- `def fetch_library_selections`
- `def download_library_selections`
- `def build_engine`
- `def download_tracks`
- `def download_playlist`
- `def source_group_enabled`
- `def _mirror_url` — Env var takes precedence; manifest fills in when env var is blank.
- `def _fill`
- `def _raw_page`

## `antra/core/soundcloud_fetcher.py` (400 linhas): não adotar

_SoundCloud URL fetcher — extracts track lists from SoundCloud URLs._

- `def is_soundcloud_url` — Return True if the URL looks like a SoundCloud URL.
- `class SoundCloudFetcher` — Resolves SoundCloud URLs to lists of TrackMetadata.
- `def __init__`
- `def fetch` — Resolve a SoundCloud URL to a list of TrackMetadata objects.
- `def _resolve` — Call the SoundCloud resolve endpoint to get entity data.
- `def _fetch_paginated_tracks` — Paginate through a playlist's tracks_uri to get all track objects.
- `def _fetch_tracks_by_ids` — Hydrate track stub objects via the /tracks endpoint in chunks.
- `def _fetch_playlist_tracks` — Extract tracks from a playlist response.
- `def _parse_track` — Convert a SoundCloud track API object to TrackMetadata.
- `def _get_client_id` — Return a valid SoundCloud client_id.
- `def _scrape_client_id` — Fetch the SoundCloud homepage, find the hashed JS bundle URLs

## `antra/core/spotfetch_fetcher.py` (347 linhas): não adotar

_SpotFetch URL fetcher — retrieves Spotify track/album/playlist metadata_

- `class SpotFetchFetcher` — Resolves Spotify URLs to lists of TrackMetadata via the SpotFetch proxy.
- `def __init__`
- `def fetch` — Resolve a Spotify URL to a list of TrackMetadata objects.
- `def _detect_type` — Return (url_type, spotify_id). Raises ValueError on bad URLs.
- `def _fetch_track`
- `def _fetch_album`
- `def _fetch_playlist`
- `def _fetch_artist` — Fetch all tracks from an artist's discography via the SpotFetch proxy.
- `def fetch_artist_discography_info` — Return artist metadata + full album/single/EP list via SpotFetch proxy.
- `def _get`
- `def _parse_track` — Convert a SpotFetch track object to TrackMetadata.

## `antra/core/spotify.py` (2746 linhas): não adotar

_Spotify Web API client — supports playlists, albums, tracks, and artists._

- `def _parse_explicit` — Read Spotify's explicit flag out of whichever payload shape we got.
- `def _explicit_from_itunes` — iTunes spells it ``trackExplicitness``: explicit / cleaned / notExplicit.
- `class SpotifyResourceError` — Raised when a Spotify resource cannot be fetched with the available token.
- `class SpotifyAvailabilityError` — Raised when a Spotify resource exists but is unavailable in the active market.
- `def _normalize_spotify_url` — Strip locale prefix (e.g. /intl-es/) from Spotify URLs.
- `def _strip_id` — Extract the bare Spotify ID from a URL of the given type.
- `def _detect_type` — Return 'playlist', 'album', 'track', or 'artist' based on the URL.
- `def _year_from_release_date` — `1975-10-31`, `1975-10` or `1975` -> 1975. None when unusable.
- `class SpotifyClient` — Wraps Spotipy to extract normalized TrackMetadata.
- `def __init__`
- `def _oauth` — Return an authenticated Spotipy client using PKCE (no secret needed).
- `def _is_token_still_valid` — Quick check without making a network call.
- `def login_user` — Trigger the OAuth flow to log in a user.
- `def logout_user` — Delete any cached OAuth tokens.
- `def has_user_login` — Return True if we have a valid cached PKCE token.
- `def get_current_user_library` — Fetch the authenticated user's profile and collection of playlists/albums.
- `def get_library_selection_tracks` — Fetch all tracks for a library selection (playlist, liked songs, or album).
- `def _fetch_liked_songs` — Fetch every track in the user's Liked Songs collection.
- `def get_playlist_tracks` — Fetch tracks from any Spotify URL (playlist, album, track, artist).
- `def _fetch_playlist`
- `def _resolve_playlist_client` — Return the right Spotipy client for this playlist without side-effects.
- `def _fetch_playlist_meta` — Return (playlist_name, playlist_artwork_url, owner, description) for an authenticated playlist.
- `def _fetch_playlist_name`
- `def _get_with_retry_public`
- `def _fetch_public_playlist_embed` — Fallback for public playlists when the Web API blocks playlist_items.
- `def _fetch_all_playlist_track_ids` — Return every track ID in a playlist, regardless of size or access tier.
- `def _fetch_track_ids_via_web_api` — Paginate the public playlist_items endpoint.
- `def _get_anonymous_access_token` — Return an anonymous Bearer token for Spotify's internal partner API.
- `def _get_totp_access_token` — Generate a Spotify anonymous access token using the web player's TOTP
- `def _fetch_track_ids_via_partner_api` — Use Spotify's internal GraphQL API (the endpoint the web player calls) to
- `def _fetch_tracks_batch`
- `def _extract_next_data`
- `def _collect_public_track_items` — Collect track-like objects from the public page payload.
- `def _iter_public_track_items`
- `def _extract_track_ids_from_html`
- `def _playlist_access_error`
- `def _fetch_album`
- `def search_track` — Search Spotify for a track by string query (e.g. 'Artist Title'),
- `def _get_anonymous_token` — Fetch a short-lived anonymous Spotify token from the web player endpoint.
- `def search_artists` — Search for artists by name. Returns scored list for the artist search UI.
- `def search_songs` — Song search via the public Web API. [] when Spotify is unreachable.
- `def search_albums` — Album search via the public Web API. [] when Spotify is unreachable.
- `def _search_catalog_public`
- `def _spotify_images`
- `def _track_search_row`
- `def _album_search_row`
- `def _search_artists_itunes` — Artist search via public iTunes Search API — no credentials required.
- `def _search_track_itunes`
- `def _fetch_public_album_page`
- `def _fetch_album_via_partner_api` — Fetch album tracks using Spotify's internal partner GraphQL API with an
- `def _pick_best_cover` — Return the largest cover art URL from a list of {url, width, height} dicts.
- `def _fetch_track`
- `def fetch_artist_discography_info` — Return artist metadata + full album/single/EP list (no track listings).
- `def _fetch_artist_discography_info_itunes` — Fallback for fetching artist discography securely via iTunes Search API.
- `def _discography_release_key`
- `def _discography_release_explicit_score`
- `def _discography_release_sort_key`
- `def _dedupe_discography_albums`
- `def _fetch_artist_top`
- `def _fetch_public_artist_page` — Scrape the artist embed page for their top tracks payload.
- `def enrich_album_data` — Fetch album details (genres, full artwork URL) for a track.
- `def _batch_fetch_isrcs_anonymous` — Fetch ISRCs for tracks that are missing them, without credentials.
- `def batch_enrich_album_data` — Enrich album data for a list of tracks using batched /albums API calls.
- `def enrich_public_track_metadata` — Best-effort public metadata fallback for artwork/year without locking in fuzzy genres.
- `def _fetch_public_track_page`
- `def _fetch_public_track_page_data`
- `def _enrich_track_metadata_via_itunes` — Fill missing public metadata from iTunes Search.
- `def _extract_meta_content`
- `def _extract_public_track_duration_ms`
- `def _parse_public_artists`
- `def _parse_public_track_description`
- `def _parse_track`
- `def _current_market`
- `def _extract_available_markets`
- `def _album_available_in_market`
- `def _format_availability_note`
- `def _raise_if_album_unavailable`
- `def _apply_album_availability`
- `def _fetch_full_album_data_anonymous`
- `def _fetch_full_album_data`
- `def _hydrate_discography_availability`
- `def _find_token`
- `def extract_track_id`

## `antra/core/spotify_auth.py` (289 linhas): adotar a ideia (R4)

_Spotify OAuth PKCE authentication manager._

- `class SpotifyWebPlayerAuth` — Authenticates via Spotify web player sp_dc cookie or a manual access token.
- `class SpotifyAuthManager`
- `def __init__`
- `def get_token` — Return valid access token, refreshing if needed.
- `def _refresh_token` — Exchange sp_dc cookie for web player access token using TOTP mechanism.
- `def get_headers` — Return request headers with valid Bearer token.
- `def is_valid` — Check if the current auth (cookie or token) can produce
- `def force_refresh` — Force token refresh on next get_token() call.
- `def __init__`
- `def is_authenticated` — Returns True if a valid cached token exists.
- `def authenticate` — Returns authenticated Spotify client.
- `def get_user_display_name` — Return the logged-in user's display name, or None if not authenticated.
- `def logout` — Clear cached token. User will need to log in again.
- `def get_client` — Return client if authenticated, None otherwise. Never opens browser.
- `def _make_pkce`

## `antra/core/spotify_fetcher.py` (318 linhas): não adotar

- `class SpotifyFetcher` — Fetches Spotify playlist and library data.
- `def __init__` — auth_manager: existing SpotifyAuthManager (PKCE), optional
- `def get_auth_method` — Returns which auth method is currently active.
- `def _get_headers` — Get auth headers. Prefers web player (no restrictions).
- `def _get_with_retry` — Execute a GET request with automatic retry for 401s and 429s.
- `def _paginate` — Fetch all pages from a paginated Spotify endpoint.
- `def fetch_playlist_tracks` — Fetch all tracks from a playlist URL or ID.
- `def fetch_user_playlists` — Fetch all of the authenticated user's playlists.
- `def fetch_saved_tracks` — Fetch user's Liked Songs library.
- `def fetch_liked_count` — Return total number of Liked Songs.
- `def fetch_album_tracks` — Fetch all tracks from an album URL or ID.
- `def _track_to_metadata` — Convert raw Spotify track dict to Antra TrackMetadata.
- `def _extract_playlist_id` — Extract playlist ID from:

## `antra/core/spotify_library.py` (857 linhas): adotar a ideia (R4)

_Spotify Library client — Liked Songs + user playlists (including algorithmic)._

- `class SpotifyLibraryClient` — Fetch a user's Spotify library (playlists + Liked Songs count).
- `def __init__`
- `def _get_server_time` — Fetch Spotify's server Unix timestamp from the HTTP Date header.
- `def _fetch_access_token` — Exchange sp_dc → short-lived bearer token via TOTP flow.
- `def _ensure_access_token`
- `def _get_client_version` — Scrape the Spotify web player client version for client token requests.
- `def _fetch_client_token` — POST to clienttoken.spotify.com to get a Partner API client token.
- `def _ensure_client_token`
- `def _graphql` — Execute a persisted GraphQL query against api-partner.spotify.com.
- `def _get_liked_songs_count` — Get total Liked Songs count via fetchLibraryTracks GraphQL.
- `def _extract_count` — Find a track/item count across the several shapes Spotify's libraryV3
- `def _get_all_playlists` — Fetch all library playlists using libraryV3 GraphQL.
- `def _get_saved_albums` — Fetch all saved albums using libraryV3 GraphQL (filters=["Albums"]).
- `def _get_followed_artists` — Fetch all followed/saved artists using libraryV3 GraphQL (filters=["Artists"]).
- `def get_liked_songs_tracks` — Fetch all Liked Songs as a list of dicts with Spotify track metadata.
- `def get_library` — Return the full library dict consumed by the Go binding.
- `def _dig`

## `antra/core/spotify_partner.py` (485 linhas): não adotar

_Spotify artist search + discography via the web player's partner GraphQL API._

- `def persisted_hash`
- `def is_stale_hash` — Spotify answers an unknown hash with 412 "Invalid query hash" (measured
- `def refresh_persisted_hash` — The live hash for `operation` if it differs from `stale`, else None.
- `def post_persisted_payload` — post_persisted for call sites that already build the full GraphQL payload.
- `def post_persisted` — POST a persisted query via `post` (requests.post-compatible), retrying once with the
- `class SpotifyPartnerClient` — Thin wrapper: reuses SpotifyLibraryClient for auth, adds hash discovery.
- `def _once`
- `def __init__`
- `def _lib`
- `def _cache_path`
- `def operation_hashes` — Operation name -> sha256, scraped from the live bundle and cached.
- `def _hash_for`
- `def _query`
- `def search_artists` — Real Spotify artist results: name, avatar, followers, Spotify URL.
- `def _artist_overview_safe`
- `def search_songs`
- `def search_albums`
- `def _search_uris` — URIs of one kind out of a searchV2 payload, in the order returned.
- `def _hydrate`
- `def _track_row_safe`
- `def _album_row_safe`
- `def fetch_artist_discography_info` — Same contract as AppleFetcher/SpotifyClient.fetch_artist_discography_info.
- `def _artist_id_from`
- `def _format_release`
- `def _best_image`
- `def collect`

## `antra/core/track_collector.py` (130 linhas): não adotar

- `class TrackCollector`
- `def parse_track_from_gql`
- `def extract_tracks_from_playlist_gql`
- `def extract_tracks_from_fetch_library_tracks`
- `def deduplicate_and_build`

## `antra/core/youtube_music_fetcher.py` (280 linhas): não adotar

_YouTube Music metadata fetcher._

- `def is_youtube_music_url` — Return True for any music.youtube.com URL.
- `class YouTubeMusicFetcher` — Fetch track metadata from YouTube Music URLs via yt-dlp.
- `def fetch` — Fetch track metadata from any YouTube Music URL.
- `def _fetch_single`
- `def _fetch_playlist`
- `def _info_to_track`
- `def _best_thumbnail` — Return the highest-resolution thumbnail URL from a yt-dlp info dict.

## `antra/json_cli.py` (3962 linhas): já temos

- `def _extract_mutagen_tags` — Normalise tag objects from any mutagen format into a flat dict.
- `def _probe_via_mutagen` — Pure-Python probe via mutagen — used when ffprobe is unavailable.
- `class JsonLogHandler`
- `def setup_json_logging`
- `def emit_event`
- `def emit_progress`
- `def _infer_playlist_content_type` — Infer a display label (ALBUM, PLAYLIST, SINGLE, TRACK) from the URL and track list.
- `def _playlist_artists_string` — Format album-level artist names into a display string (e.g. 'Future & Metro Boomin').
- `def _format_track_release_date` — Format the release date of the first track as 'Apr 12 2024' or '2024'.
- `def _track_from_payload`
- `def _playlist_header`
- `def _stamp_row_ids` — Give every track a row id, leaving any it already carries alone.
- `def _verify_row_ids` — Keep row keying only while every track has a distinct id.
- `def _preview_rows`
- `def _make_organizer`
- `def _run_track_selection`
- `def _selection_summary`
- `def _run_playlist_import` — Download an imported playlist file (v2.0.0 PORT-3).
- `def _emit` — Print a JSON event line to stdout (picked up by the Go process).
- `def _wrap_tidal_session_payload` — Normalize a pasted TIDAL session blob into the shape expected by tidalapi's
- `def _build_tidal_session_payload`
- `def _validate_tidal_auth`
- `def _download_podcast_url` — Handle a Spotify podcast URL (episode or show).
- `def _run_tidal_oauth_login` — Initiate TIDAL OAuth device-code login using tidalapi's login_oauth_simple.
- `def _write_config_atomic` — Replace config.json without ever exposing a truncated file.
- `def _update_config_file`
- `def _detect_windows_default_browser_family`
- `def _detect_macos_default_browser_family` — Read macOS default browser from LaunchServices plist.
- `def _browser_candidate_specs`
- `def _find_free_local_port`
- `def _get_playwright_chromium_exe` — Return the path to Playwright's downloaded Chromium executable.
- `def _launch_debug_browser_process` — Launch a Chromium-family browser with remote debugging enabled so Playwright
- `def _launch_manual_browser_process` — Launch a browser window for the user to log in manually (no CDP needed).
- `def _cleanup_debug_browser`
- `class _CDPSession` — Single WebSocket connection to the browser debug endpoint.
- `def _cdp_connect` — Wait for Chrome to expose its debug endpoint, then connect.
- `def _cdp_get_page_tabs` — Return all page-type tabs from /json.
- `def _cdp_attach_tab` — Attach to a target and return its sessionId.
- `def _cdp_setup_tab` — Enable Network + Page domains and optionally inject an init script.
- `def _cdp_navigate`
- `def _cdp_evaluate`
- `def _cdp_get_cookies`
- `def _parse_request_headers_amazon` — Extract Amazon auth fields from a request headers dict. Returns dict or None.
- `def _parse_request_headers_apple` — Extract Apple Music auth fields from a request headers dict. Returns dict or None.
- `def _cdp_read_probe` — Read the JS capture probe store from the page.
- `def _cdp_find_music_tab` — Return the sessionId of the tab whose URL contains host_fragment.
- `def _cdp_setup_all_tabs` — Attach to all existing page tabs, enable Network+Page, inject probe,
- `def _capture_amazon_session_headless_async` — Launch headless Chromium with pre-loaded Amazon cookies and capture auth headers.
- `def _run_capture_sp_dc` — Open a browser, navigate to Spotify login, and poll CDP cookies until sp_dc appears.
- `def _run_apple_browser_login`
- `def _amazon_sentinel_path` — Sentinel file that Go writes when the user clicks 'I'm Signed In'.
- `def _build_amazon_cookie_header`
- `def _build_amazon_cookie_string_from_context`
- `def _extract_cookie_value`
- `def _run_amazon_browser_login`
- `def _run_auto_sync` — Download new tracks from all tracked playlists.
- `def _persist_tracked_playlists` — Write updated tracked_playlists back to config.json.
- `def _sp_dc_from` — Read the Spotify session cookie for the early-exit subcommands.
- `def main`
- `def _popen_utf8_default`
- `def emit`
- `def _summary`
- `def _find_in_dir` — Glob for chromium-* subdirs and return the first valid executable.
- `def __init__`
- `def _next_id`
- `def start`
- `def stop`
- `def _recv_loop`
- `def send`
- `def on` — Subscribe to a browser-level CDP event.
- `def on_session` — Subscribe to a session-scoped CDP event.
- `def off_session`
- `def _on_attached`
- `def _runner`
- `def _runner`
- `def _clean_token`
- `def _clean_value`
- `def _runner`
- `def _oauth_print` — Intercept tidalapi's print callback to emit structured JSON events.
- `def _track_id`
- `def _make_handler`
- `def _make_handler2`
- `def _on_req`
- `def _on_event`
- `def _art_str`
- `def _art_int`
- `def _art_bool`
- `def _on_page`
- `def _handler`
- `def _handler`
- `def _on_req_hdrs`
- `def _on_req_hdrs`

## `antra/sources/__init__.py` (1 linhas): já temos


## `antra/sources/amazon.py` (1906 linhas): não adotar

- `def _int_or` — int() for manifest attributes that may be empty or non-integral ("", "24.0").
- `def _humanize_amazon_error`
- `class _TlsFallbackSession` — A `requests.Session` that retries once over curl_cffi's TLS stack when the
- `def _first_isrc`
- `def _extract_amazon_album_url`
- `class _DirectAmazonClient` — Direct Amazon Music DMLS/Widevine client — no proxy server needed.
- `class AmazonAdapter` — Amazon Music adapter using a community stream proxy pool.
- `def _diagnose` — Run with: python -m antra.sources.amazon
- `def __init__`
- `def headers`
- `def _curl_get`
- `def _log_proxy_diagnostics` — Surface an active proxy when TLS fails (v1.1.8 BUG-2).
- `def get`
- `def _get_dmls_url` — Return the correct regional DMLS endpoint for the configured marketplace.
- `def __init__`
- `def is_configured`
- `def _get_marketplace` — Return (marketplaceId, territoryId) for the DMLS API.
- `def _safe_json_loads`
- `def _build_headers`
- `def _get_manifest`
- `def _parse_manifest`
- `def _get_license_key`
- `def process_track` — Returns {"streamUrl": str, "decryptionKey": str}.
- `def __init__`
- `def _normalize_mirror_url` — Normalize one mirror entry to a usable https URL, or drop it.
- `def _get_working_mirror` — Return a working mirror from the pool.
- `def is_available` — Check if ffmpeg is installed and at least one download path is ready.
- `def _resolve_via_mirror` — Ask the self-hosted Amazon mirror to resolve Spotify IDs.
- `def _clean_search_title`
- `def _verify_scraped_asin` — Fetch the Amazon track page for a scraped ASIN and verify it actually
- `def _probe_asin_is_music` — Ask the mirror /api/probe/{asin} whether an ASIN is a music track.
- `def _verify_guessed_asin` — Gate an ASIN that was GUESSED rather than read from an Amazon URL.
- `def _verify_scraped_asin_any_store` — _verify_scraped_asin() across the main storefronts, used only when the
- `def _search_amazon_music_web` — Fallback ASIN lookup against Amazon Music web pages.
- `def _album_cache_key`
- `def _album_urls_via_songlink`
- `def _fetch_album_tracks_from_urls`
- `def _fetch_amazon_album_candidates`
- `def _candidate_duration_ok` — Reject candidates whose declared duration is severely off the
- `def _resolve_via_album_page` — Resolve a track against the matched Amazon album page's tracklist.
- `def _lookup_spotify_isrc_via_soundplate`
- `def _ensure_spotify_isrc`
- `def search` — Resolve track to Amazon Music ASIN.
- `def download` — Download and decrypt a track using its Amazon ASIN.
- `def should_retry_download`
- `def _process_download`
- `def _decrypt_file` — Decrypt via ffmpeg.
- `def _decrypt_cenc_python` — Pure-Python AES-CTR CENC decryption: the fallback for when ffmpeg's
- `def _finalize_audio` — Remux to .flac if lossless FLAC is wrapped in M4A container.
- `def _is_lossless_output`
- `def _is_playable_without_decryption`
- `def _probe_audio_stream`
- `def _remux_to_flac` — Bit-perfect container swap.

## `antra/sources/apple.py` (1806 linhas): não adotar

- `class _DirectAppleClient` — Direct Apple Music WebPlayback + Widevine CDM client — no proxy server needed.
- `class AppleAdapter` — Apple Music adapter.
- `def __init__`
- `def is_configured`
- `def _amp_headers`
- `def _play_headers`
- `def _get_webplayback`
- `def get_catalog_song`
- `def lookup_track_by_isrc`
- `def search_text_track`
- `def _select_best_asset`
- `def _score_variant_line`
- `def _select_best_variant_url` — Pick the highest-quality ALAC variant from an HLS master playlist.
- `def _resolve_lossless_playlist`
- `def _extract_pssh_uris`
- `def _build_pssh`
- `def _pssh_to_kid_hex`
- `def _get_content_keys`
- `def process_track` — Returns {streamUrl, decryptionKey, keyMap, codec, quality, bitDepth, sampleRate}.
- `def __init__`
- `def _get_working_mirror`
- `def _wait_for_request_slot`
- `def _api_get`
- `def _coerce_lossless_metadata`
- `def _public_itunes_search` — Resolve title+artist → best-matching song via Apple's public iTunes
- `def _requires_atmos`
- `def is_available`
- `def _probe_wrapper_availability` — Ask the mirror's /status endpoint whether wrapper is running.
- `def search`
- `def _apply_quality_from_data`
- `def _apply_lossy_metadata`
- `def download`
- `def should_retry_download`
- `def _process_download`
- `def _download_and_decrypt_cenc_hls` — Download Apple Music HLS CENC stream and decrypt with Python AES-CTR.
- `def _iter_sample_entries` — Yield (offset, size, fourcc) for each entry in the first stsd box.
- `def _cenc_scheme_of` — Encryption scheme from sinf/schm, e.g. b'cenc' (CTR) or b'cbcs' (CBC).
- `def _retype_sample_entries` — Point each encrypted sample entry at its real codec and disarm sinf.
- `def _decrypt_cenc_python` — Pure-Python AES-CTR CENC decryption for CMAF/fMP4 streams.
- `def _rewrite_hls_playlist`
- `def _resolve_playlist`
- `def _select_lossless_variant_url`
- `def _validate_downloaded_file`
- `def _quality_rank`
- `def _score`
- `def _priority`
- `def _score`
- `def _get_part`

## `antra/sources/base.py` (73 linhas): não adotar

_Abstract base class for all audio source adapters._

- `class RateLimitedError` — Raised by a source adapter when it receives a 429 / rate-limit response.
- `class BaseSourceAdapter` — All source adapters implement this interface.
- `def is_available` — Return True if credentials/dependencies are configured.
- `def search` — Search for the track. Return best SearchResult or None.
- `def download` — Download audio to output_path (without extension).
- `def hydrate_track_metadata` — Optionally enrich TrackMetadata using source-specific metadata.
- `def mark_failed_result` — Optionally blacklist a failed result so future searches can skip it.
- `def should_retry_download` — Return False when retrying the same result would be wasted work.
- `def should_exclude_adapter_after_failure` — Return False when the adapter can still provide alternative matches.

## `antra/sources/deezer.py` (376 linhas): não adotar

_Deezer source adapter — lossless FLAC via ARL token + Blowfish decryption._

- `def _generate_blowfish_key` — Derive per-track Blowfish key using Deezer's algorithm.
- `def _decrypt_chunk` — Decrypt a single 2048-byte Blowfish-CBC (ECB mode) chunk.
- `def _decrypt_stream` — Deezer encrypts every 3rd 2048-byte block with Blowfish.
- `def _build_session`
- `def _gw_api_call` — Make a call to Deezer's internal GW-Light API.
- `class DeezerAdapter` — Downloads lossless FLAC (or 320kbps MP3 fallback) from Deezer.
- `def __init__`
- `def is_available`
- `def _get_session`
- `def search`
- `def _search_by_isrc`
- `def _search_by_text`
- `def _build_result`
- `def download`
- `def _build_cdn_url` — Construct Deezer's CDN URL using the same hash algorithm as the web player.
- `def _download_encrypted` — Stream-download the encrypted audio data.

## `antra/sources/deezer_mirror.py` (438 linhas): não adotar

_Deezer mirror adapter — 16-bit FLAC via your self-hosted deezer_server.py._

- `def _decrypt_stream` — Decrypt Deezer's Blowfish-encrypted stream.
- `class DeezerMirrorAdapter` — Downloads 16-bit FLAC from your self-hosted Deezer mirror server.
- `def _extract_deezer_mirror_source_meta`
- `def __init__`
- `def is_available`
- `def _reset_availability`
- `def _has_severe_duration_mismatch`
- `def search`
- `def _clean_title` — Strip featured/with suffixes for cleaner search queries.
- `def _text_search`
- `def _text_search_with_title`
- `def _requires_lossless`
- `def download`
- `def should_retry_download`

## `antra/sources/hifi.py` (930 linhas): não adotar

_HiFi adapter — free FLAC via community-run hifi-api instances._

- `class HifiAdapter` — Free FLAC via community hifi-api instances (Tidal backend).
- `def _diagnose` — Run with: python -m antra.sources.hifi
- `def _rate_limit_test` — Fire 10 searches in rapid succession and observe which endpoints
- `def __init__`
- `def is_available` — Available when the manifest provided at least one endpoint.
- `def is_throttled` — Return True when HiFi is significantly rate-limited and should be skipped
- `def _is_endpoint_backed_off` — Return True if the endpoint is currently in its 429 cooldown window.
- `def _mark_endpoint_429` — Put the endpoint in a 60-second cooldown after receiving a 429 response.
- `def _get_live_endpoints` — Return endpoints that respond to a health check, cached for 5 minutes.
- `def search` — Search all live endpoints in parallel, return best match.
- `def _search_by_isrc` — Search for track by ISRC across all endpoints in parallel.
- `def _search_by_text` — Text search with similarity scoring.
- `def _item_to_result`
- `def _infer_bit_depth`
- `def download` — Get a streaming URL from the hifi-api /track/ endpoint,
- `def should_retry_download`
- `def _get_stream_url` — Call /track/ endpoint and decode the manifest to extract stream URLs.
- `def _parse_dash_manifest` — Parse a DASH MPD manifest and return all segment URLs.
- `def _stream_url_to_file` — Download a single URL to a file.
- `def _download_segments` — Download DASH segments and concatenate them into a single file.
- `def _remux_m4a_to_flac` — Remux M4A container to FLAC via ffmpeg. No re-encoding — bit-perfect.
- `def _try_ffmpeg_concat` — Use ffmpeg to concat segments into a clean output file.
- `def _probe_duration_seconds`
- `def _looks_like_preview_clip`
- `def _discard_invalid_download`
- `def _check`
- `def _fetch`
- `def _fetch`

## `antra/sources/jiosaavn.py` (656 linhas): não adotar

_JioSaavn source adapter — provides high-quality MP4/M4A audio downloads._

- `def _to_seconds` — Duration from an API field that may be a number, a numeric string, "" or null.
- `def _decrypt_url` — Decrypt the JioSaavn download URL.
- `class JioSaavnAdapter`
- `def __init__` — quality: one of "12", "48", "96", "160", "320"
- `def is_available`
- `def search` — Search JioSaavn for the best matching track.
- `def _search_via_community_api` — Use saavn.dev community API.
- `def _search_via_official_api` — Use JioSaavn's internal API.
- `def _best_match`
- `def _parse_item` — Extract (title, artists, duration_seconds, song_id) from an API item.
- `def _score_match`
- `def _build_queries`
- `def _title_variants`
- `def _clean_text`
- `def _extract_artwork_url`
- `def hydrate_track_metadata`
- `def download` — Download the AAC file to output_path with the correct extension.
- `def _get_stream_url` — Fetch and decrypt the actual download URL for a song.
- `def _fetch_song_metadata`
- `def _get_song_via_community_api`
- `def _get_song_via_official_api`
- `def _get_url_via_community_api`
- `def _get_url_via_official_api`
- `def _normalize_media_url`
- `def _extract_official_song`
- `def _extract_album_name`
- `def _extract_plain_lyrics`
- `def _stream_to_file`
- `def _infer_extension`
- `def add`

## `antra/sources/link_aggregators.py` (150 linhas): adotar a ideia (R4)

_Extra cross-platform link resolvers for OdesliEnricher (AUDIT-API-1)._

- `def ids_from_links` — Platform ids from track URLs, keyed like OdesliEnricher's other resolvers.
- `def _spotify_url`
- `def squigly_links`
- `def unitune_links`
- `def musicbrainz_links`
- `def resolve_extra` — Squigly -> MusicBrainz -> Unitune, stopping once an Amazon id is found.

## `antra/sources/netease.py` (291 linhas): não adotar

_NetEase Cloud Music source adapter (网易云音乐)._

- `def _is_cjk_heavy`
- `def _cjk_sim` — Raw SequenceMatcher on lowercased strings — handles trad/simplified variants.
- `class NetEaseAdapter`
- `def is_available`
- `def should_retry_download` — Don't retry geo-restricted tracks — retries would always fail.
- `def search`
- `def _best_match`
- `def _score`
- `def download` — Download via yt-dlp using the NetEase song URL.
- `def _build_queries`
- `def _variants`
- `def _artwork`
- `def _add`
- `def _add`

## `antra/sources/odesli.py` (698 linhas): adotar a ideia (R4)

_Link resolver — cross-platform track ID lookup._

- `def _pick_amazon_product_asin` — Best ASIN from amazon.com product-search (asin, product_title) pairs.
- `def _load_cache`
- `def _save_cache`
- `def _to_slug` — Convert a string to a Songwhip-style URL slug.
- `def _extract_amazon_asin`
- `class OdesliEnricher` — Resolve platform-specific track IDs using a pool of resolvers.
- `def __init__`
- `def resolve` — Return {platform: id} for the given track.
- `def _search_amazon` — Search amazon.com/s for the track in the digital-music-track category.
- `def _try_itunes_odesli` — Resolve via iTunes Search API → Odesli(Apple Music URL).
- `def _try_songwhip` — Fetch from Songwhip's public slug-based API.
- `def _lookup_deezer_track_url_by_isrc`
- `def _try_deezer_songlink`
- `def _try_songstats`
- `def _collect_songstats_links`
- `def _apply_songstats_links`
- `def _assign_songstats_link`
- `def _extract_songwhip`
- `def _try_odesli` — Odesli fallback with exponential backoff on 429.
- `def _build_odesli_params`
- `def _extract_odesli`
- `def _store`

## `antra/sources/qobuz.py` (420 linhas): não adotar

_Qobuz source adapter — preferred for lossless FLAC downloads._

- `class QobuzAdapter`
- `def _extract_qobuz_source_metadata` — Extract rich metadata from a Qobuz API track/album response.
- `def __init__`
- `def is_available`
- `def _requires_strict_24bit`
- `def _refresh_credentials` — Scrape fresh app_id and app_secret from open.qobuz.com's JS bundle.
- `def _login` — Authenticate and store user auth token.
- `def _api_get` — Wrapper for GET requests that automatically catches stale credentials.
- `def search`
- `def _search_by_isrc`
- `def _search_by_text`
- `def _item_to_result`
- `def download` — Fetch a time-limited streaming URL and download the FLAC.
- `def _stream_to_file`

## `antra/sources/qobuz_mirror.py` (471 linhas): não adotar

_Qobuz mirror adapter — 24-bit FLAC via your self-hosted qobuz_server.py._

- `class QobuzMirrorAdapter` — Downloads 24-bit FLAC from your self-hosted Qobuz mirror server.
- `def _mirror_detail` — Best-effort read of the mirror's JSON `detail` from an error response.
- `def _extract_qobuz_mirror_source_meta`
- `def __init__`
- `def _requires_strict_24bit`
- `def is_available`
- `def _reset_availability`
- `def _text_search_queries`
- `def _has_severe_duration_mismatch`
- `def _direct_result` — The exact Qobuz track a Qobuz link named - no searching at all.
- `def search`
- `def _text_search`
- `def download`
- `def should_retry_download`
- `def add_artist`
- `def add_query`

## `antra/sources/soulseek.py` (1031 linhas): já temos

_Soulseek source adapter via slskd._

- `class _SoulseekFile`
- `class SoulseekAdapter` — Lossless-first Soulseek adapter backed by a slskd instance.
- `def __init__` — :param base_url: Full base URL to slskd, e.g. "http://localhost:5030".
- `def is_available`
- `def search`
- `def _run_search`
- `def download` — Enqueue the selected file in slskd's download queue and wait until it
- `def mark_failed_result`
- `def should_retry_download`
- `def should_exclude_adapter_after_failure`
- `def _search_cache_key`
- `def _next_unblocked_cached_result`
- `def _iter_download_entries`
- `def _extract_transfer_state`
- `def _resolve_download_path`
- `def _candidate_download_path`
- `def _candidate_download_paths`
- `def _get_downloads_dir`
- `def _iter_downloaded_files`
- `def _resolve_download_path_via_files_api`
- `def _files_api_candidates`
- `def _seed_hardlink` — Create a hardlink at the original slskd download path pointing to the
- `def _cleanup_empty_download_dirs`
- `def _format_megabytes`
- `def _format_speed_megabytes`
- `def _parse_file`
- `def _format_from_extension`
- `def _score_file`
- `def _add`
- `def _add`

## `antra/sources/tidal.py` (594 linhas): não adotar

_Tidal source adapter — lossless FLAC via tidalapi._

- `class TidalAdapter`
- `def __init__`
- `def is_available`
- `def _has_direct_credentials`
- `def _wrap_session_payload`
- `def _build_session_payload`
- `def _ensure_session_file`
- `def _get_session`
- `def search`
- `def _search_by_platform_id` — Resolve a cross-platform TIDAL ID first, bypassing fuzzy catalog search.
- `def _track_to_result`
- `def _try_mirror_download` — Attempt to download via the mirror pool.
- `def download` — Download Tidal track as FLAC.
- `def _resolve_direct_stream` — Resolve a PKCE-safe direct audio URL from TIDAL playback metadata.
- `def _download_single_url`
- `def _stream_url_to_file`
- `def _download_segments`
- `def _try_ffmpeg_concat`

## `antra/sources/tidal_mirror.py` (1022 linhas): não adotar

_Tidal mirror adapter — 24-bit HiRes FLAC via your self-hosted tidal_server.py._

- `class TidalMirrorAdapter` — Downloads 24-bit HiRes FLAC from your self-hosted Tidal mirror server.
- `def _extract_tidal_source_meta` — Extract metadata from a Tidal API response dict.
- `def __init__`
- `def _requires_strict_24bit`
- `def _requires_16bit` — True when the user explicitly wants 16-bit FLAC/ALAC. With TV-client
- `def _requires_aac` — Caller asked for AAC, so Tidal's HIGH tier is the goal, not a failure.
- `def _quality_fields` — SearchResult quality fields, honest about AAC mode.
- `def _requires_atmos`
- `def _stream_params` — Quality query params for the mirror's /api/stream and /api/track calls.
- `def is_available`
- `def _reset_availability`
- `def _album_cache_key`
- `def _cache_album_id_from_track`
- `def _search_cached_album`
- `def _text_search_queries`
- `def _has_severe_duration_mismatch`
- `def search`
- `def _search_by_isrc` — Exact ISRC match via the mirror, with duration sanity checks.
- `def _upgrade_via_isrc` — Given a Tidal id Odesli picked, look for a better-mastered release.
- `def _build_result` — Build SearchResult from ISRC search response.
- `def _item_to_result` — Build SearchResult from HiFi-compatible search item.
- `def download`
- `def _download_single`
- `def _download_segments`
- `def _strict24_message` — Build the user-facing strict-24 error text.
- `def should_retry_download` — Don't retry definitive failures — only transient ones.
- `def should_exclude_adapter_after_failure`
- `def _ffprobe_duration` — Return audio duration in seconds via ffprobe, or None if unavailable.
- `def _check_preview_clip` — Raise RuntimeError if downloaded file appears to be a CDN preview clip (≤30s).
- `def _is_m4a_by_magic` — Return True if the file is an M4A/MP4 container (ISO Base Media ftyp box).
- `def _remux_m4a_to_flac`

## `antra/sources/youtube.py` (413 linhas): não adotar

_YouTube source adapter backed by yt-dlp._

- `def _visitor_id`
- `def _innertube_audio` — Download the best direct audio stream via InnerTube; None on ANY failure.
- `class YouTubeAdapter`
- `def is_available`
- `def should_retry_download`
- `def search`
- `def download`
- `def _entry_to_result`
- `def _score`
- `def _build_queries`
- `def _title_variants`
- `def _safe_stem`
- `def add`
- `def add`

## `antra/utils/__init__.py` (1 linhas): já temos


## `antra/utils/audio_verify.py` (284 linhas): adotar a ideia (R4)

_Verify that a downloaded file actually contains the requested recording._

- `class VerifyResult`
- `def fingerprint` — Raw Chromaprint fingerprint of ``path``, or None when unavailable.
- `def best_bit_error_rate` — Slide ``preview`` across ``full``; return the best (lowest) bit-error rate.
- `def _norm`
- `def _download_preview`
- `def _deezer_preview`
- `def _itunes_preview` — iTunes search, accepted only when title, artist AND duration all agree.
- `def fetch_preview` — Free 30s preview of the requested recording, or (None, '').
- `def verify_file` — Check the audio in ``file_path`` against the store preview of the track.
- `def is_mismatch`
- `def rate`

## `antra/utils/cenc.py` (219 linhas): não adotar

_AES-CTR ('cenc' scheme) decryption of fragmented-MP4 samples, in memory._

- `def _read_box` — (size, type, header_len) for the box at ``pos``, or None if unreadable.
- `def _find_first`
- `def _parse_senc` — Return [(iv_bytes, subsamples_or_None), ...].
- `def _parse_trun` — Return (data_offset_or_None, [sample_sizes], has_per_sample_sizes).
- `def _parse_tfhd_default_size` — default_sample_size from a tfhd box body, or None when absent.
- `def _decrypt`
- `def decrypt_cenc_ctr_inplace` — Decrypt every 'cenc' (AES-CTR) sample in ``raw`` in place.

## `antra/utils/cleanup.py` (137 linhas): já temos

- `class CleanupCandidate`
- `class CleanupReport`
- `def _measure_path`
- `def _candidate`
- `def find_cleanup_candidates`
- `def cleanup_project_junk`

## `antra/utils/config.py` (9 linhas): já temos

- `def get_config_dir` — Return %LOCALAPPDATA%\Antra, creating it if needed.

## `antra/utils/deezer_lyrics.py` (131 linhas): não adotar

_Time-synced Deezer lyrics, through our Deezer mirror's `/api/lyrics/{deezer_track_id}`._

- `def _norm`
- `def _title_overlap`
- `def _matches` — Is the Deezer recording found by ISRC the one the track is?
- `def resolve_deezer_id` — The Deezer track id for `track`: the id it already carries, else its ISRC resolved through our
- `def fetch_deezer_lyrics` — (plain, synced_lrc) from the Deezer mirror, or None. Same return shape as the Apple source.

## `antra/utils/fsutil.py` (50 linhas): já temos

_Small filesystem helpers shared by the writers of user-visible files._

- `def write_atomic` — Write `data` to `path` so a failure never leaves a truncated file.

## `antra/utils/inspector.py` (67 linhas): já temos

- `def inspect_audio_file`
- `def _first`

## `antra/utils/library_index.py` (246 linhas): já temos

_Persistent library identity index (v2.0.0 SF-4)._

- `def get_library_index` — Return a process-wide LibraryIndex for db_path (cached), or None.
- `def compute_logic_version` — Fingerprint the key-derivation logic so a code change invalidates the cache.
- `class LibraryIndex` — Per-file identity-key cache backed by SQLite.
- `def __init__`
- `def default_path`
- `def load_root` — Return {path: (mtime_ns, size, resolved, keys)} for one root.
- `def store` — Upsert (path, mtime_ns, size, resolved, keys) rows for one root.
- `def prune_missing_roots` — Drop every row whose library root no longer exists on disk.
- `def prune` — Delete rows for this root whose file no longer exists.

## `antra/utils/library_maintenance.py` (505 linhas): adotar a ideia (R4)

_Library maintenance helpers for album duplicate detection and consolidation._

- `class TrackEntry`
- `class AlbumEntry`
- `class DuplicateAlbumGroup`
- `class DuplicateSongGroup`
- `class DedupeReport`
- `class SongDedupeReport`
- `def find_duplicate_albums`
- `def dedupe_duplicate_albums`
- `def find_duplicate_songs`
- `def dedupe_duplicate_songs`
- `def _scan_album_entries`
- `def _scan_track_entries`
- `def _read_track_entry`
- `def _read_tag_fields`
- `def _track_identity_keys`
- `def _album_key`
- `def _choose_canonical_album`
- `def _choose_canonical_track`
- `def _resolve_move_target`
- `def _move_sidecars`
- `def _rewrite_playlist_manifests`
- `def _delete_track_bundle`
- `def _remove_empty_dir` — Remove `path` if empty, then each empty parent - but never `stop_at` or above it.
- `def _filename_title`
- `def _strip_year_suffix`
- `def _has_year_suffix`
- `def _is_under_albums`
- `def _normalize`
- `def _quality_rank`
- `def _majority`
- `def _first`
- `def _id3_text`
- `def _id3_txxx`
- `def _first_freeform`

## `antra/utils/logging_setup.py` (116 linhas): adotar a ideia (R7)

_Logging configuration for Antra._

- `class SafeConsoleHandler` — Console handler that degrades gracefully on narrow Windows encodings.
- `class SuppressConsoleNoiseFilter` — Hide noisy third-party/API fallback logs from console while keeping file logs.
- `def _default_log_dir`
- `def setup_logging`
- `def emit`
- `def filter`

## `antra/utils/longpath.py` (92 linhas): já temos

_Windows extended-length path support (v1.1.8 BUG-6)._

- `def is_windows`
- `def extended_path` — Return `path` usable by Python's file APIs regardless of its length.
- `def shorten_for_display` — Strip the extended-length prefix again for logs and user-facing messages.
- `def path_too_long` — True when this path would exceed the classic Windows limit.

## `antra/utils/lyrics.py` (659 linhas): adotar a ideia (R2.6)

_Lyrics fetching — synced-first waterfall across multiple providers (v1.1.8 FEAT-9)._

- `def _norm` — Loose normalisation for comparing titles/artists across providers.
- `def _tokens_overlap`
- `def last_lrc_timestamp_seconds` — Seconds of the final timestamp in an LRC block, or None.
- `def strip_word_tags` — Enhanced (word-level) LRC -> plain line-level LRC.
- `def _stamp`
- `def _lines_to_lrc` — [(start_ms, text)] -> (plain, line-level LRC); empty lines are dropped.
- `def _ttml_seconds`
- `def ttml_to_lines` — Line start (ms) and text from every <p> of an Apple-style TTML document.
- `def count_synced_lines`
- `class LyricsFetcher` — Multi-provider, synced-first lyrics resolution.
- `def _stamp_ms`
- `def validate_and_strip_lrc` — Parse LRC timestamps and strip any lines whose timestamp exceeds
- `def lrc_to_sylt_frames` — Convert LRC text to mutagen SYLT format: list of (text, timestamp_ms).
- `def __init__`
- `def fetch` — Return (plain_text, synced_lrc). Either may be None.
- `def _providers` — Ordered (name, callable) pairs — cheapest good answer first.
- `def _is_unreachable` — True when the host could not be reached at all, as opposed to
- `def _candidate_is_plausible` — Reject lyrics that are probably for a different recording.
- `def _simplify_title` — Drop decorations that stop a catalogue matching: feat credits,
- `def _resolve_apple_id_by_isrc` — Apple catalog id for an ISRC, via our authenticated mirror.
- `def _fetch_apple` — Apple Music lyrics via our mirror's /api/lyrics endpoint.
- `def _fetch_deezer` — Deezer synced lyrics via our mirror (see antra/utils/deezer_lyrics.py).
- `def _resolve_apple_id` — Find the Apple catalog id for a track.
- `def _fetch_lrclib_exact`
- `def _fetch_lrclib_search` — Search LRCLIB, preferring a SYNCED result and verifying the match.
- `def _fetch_lrcred` — lrc.red serves word-level LRC by ISRC (404 when it has none).
- `def _fetch_lyricsplus`
- `def _fetch_boidu` — BetterLyrics' backend (TTML). Uncached queries need a key, so most
- `def _cache`

## `antra/utils/lyrics_cache.py` (154 linhas): adotar a ideia (R2.6)

_Persistent lyrics cache (v1.1.8 FEAT-9)._

- `def get_lyrics_cache`
- `class LyricsCache`
- `def __init__`
- `def default_path`
- `def make_key` — ISRC when available — it is the only stable identifier. Otherwise fall
- `def get` — Return (plain, synced, provider) or None when absent/expired.
- `def put`
- `def stats`

## `antra/utils/matching.py` (478 linhas): adotar a ideia (R2.6)

_String similarity helpers for track matching._

- `def _as_text` — API fields arrive as null or numbers; the scorer must not raise on them.
- `def normalize` — Lowercase, strip punctuation, collapse spaces.
- `def strip_collab` — Remove collaboration credits from a track title before sending to catalog
- `def string_similarity` — 0.0–1.0 similarity between two strings after normalization.
- `def version_markers` — Extract the set of recording-class markers from a title's suffix
- `def mix_designator` — The distinguishing words of a title's mix/edit designator.
- `def _strip_designator_segments` — Drop the mix/edit designator from a title so the SONG can be compared on
- `def designator_mismatch` — True when the two titles name different mixes/edits of the same song —
- `def version_mismatch` — True when the two titles carry different recording-class markers —
- `def _is_tribute_artist`
- `def _artist_tokens` — Split a credit string into individual act names, normalized.
- `def _names_one_inside_the_other` — True when normalized `a` appears inside `b` (or vice versa) on whole-word
- `def artist_match_score` — 0.0-1.0 confidence that `result_artist` names the act in `query_artists`.
- `def score_similarity`
- `def duration_close` — Return True if durations are within an adaptive tolerance window.
- `def has_severe_duration_mismatch` — True when a candidate's length is so far from the requested one that it is
- `def search_match_score` — How well a catalogue search hit answers the query. 0.0-1.0 (issue #58).
- `def _drop`
- `def _capped`

## `antra/utils/mirror_http.py` (237 linhas): não adotar

_Shared TLS-resilient HTTP session and plain-language network errors for the_

- `class TlsFallbackSession` — `requests.Session` that retries once over curl_cffi's TLS stack.
- `def has_http_status` — True when `code` appears as a standalone number in an error message.
- `def ensure_complete_transfer` — Raise if a streamed body is shorter than the Content-Length it announced.
- `def humanize_network_error` — Turn a raw TLS/connection error into something a user can act on.
- `def normalize_mirror_url` — Normalize one mirror entry to a usable https URL, or drop it.
- `def dedupe_mirrors` — Normalize then dedupe. Order matters: the incoming list is deduped on raw
- `def __init__`
- `def headers`
- `def trust_env`
- `def trust_env`
- `def _log_proxy_diagnostics`
- `def _curl_get`
- `def get`
- `def post`

## `antra/utils/musicbrainz.py` (97 linhas): já temos

_MusicBrainz genre enricher._

- `def _throttle` — Block until it's safe to make the next request.
- `def fetch_genres` — Return a list of genre strings for the given ISRC, or [] if none found.

## `antra/utils/organizer.py` (1547 linhas): já temos

_Handles library layout, global deduplication, and playlist manifest generation._

- `def normalize_prune_mode` — Coerce a configured prune mode to one of PRUNE_MODES, defaulting to "ask".
- `def _prune_missing_roots_once` — Drop rows for libraries that no longer exist — at most once per process.
- `class LibraryOrganizer` — Library structure (no Albums/ or Playlists/ wrappers):
- `def __init__`
- `def get_output_path` — Return the target output path WITHOUT extension.
- `def playlist_in_library_mode` — True when playlist tracks are filed into the library (issue #78).
- `def playlist_folder_for` — The folder a playlist's files live in, in playlist_folder mode.
- `def playlist_stem_for` — The filename (no extension) this track should carry RIGHT NOW.
- `def _with_disc_folder` — Append CD<n>/ in multi_disc_handling=folder mode (v2.0.0 DMX-4).
- `def release_folder_for` — The album folder a track belongs to — its parent, minus a CD<n>/ level.
- `def artist_folder_for` — The artist folder a track sits under, or None when there is not one.
- `def _single_track_output_path`
- `def _extract_album_from_folder_leaf` — Strip year decorations to get just the album name from a rendered folder leaf.
- `def _album_folder`
- `def _find_existing_album_folder` — Return an existing year-variant folder for *album_part* under *parent*.
- `def _format_filename`
- `def is_already_downloaded` — Return canonical file path if the track already exists in the library.
- `def conflict_behavior` — skip | overwrite | append_counter | tag_only (v2.0.0 DMX-5).
- `def retag_target` — The file tag_only should re-tag, or None to leave it untouched.
- `def mark_downloaded`
- `def mark_failed`
- `def ensure_playlist_copy` — Return this track's file inside the playlist folder, making one if needed.
- `def _is_in_folder` — True when file_path sits DIRECTLY in folder (not in a subfolder).
- `def _playlist_copy_in_folder` — This track's existing file inside `folder`, whatever number it carries.
- `def _playlist_folder_identity_index` — identity key -> path, for the audio files directly inside `folder`.
- `def _remember_playlist_file` — Fold a file this run just created into the folder index.
- `def renumber_playlist_folder` — Rename this playlist's files so their numbers match current positions.
- `def _two_phase_rename` — Stage every source aside, then drop them onto their destinations.
- `def _repath` — Point the dedup state and in-memory indexes at the renamed files.
- `def find_playlist_orphans` — Audio files in the playlist folder that the playlist no longer contains.
- `def prune_playlist_orphans` — Delete the given orphans. Returns the paths actually removed.
- `def _forget_paths` — Drop deleted files from the dedup state and in-memory indexes.
- `def write_playlist_manifest`
- `def _resolve_conflict_path`
- `def _mark_done`
- `def _identity_text_variants` — (title, artists) pairs this track could be filed under.
- `def _track_identity_keys`
- `def _build_identity_index`
- `def _load_track_entries_from_state`
- `def _legacy_state_key_to_identity`
- `def _load_state`
- `def _save_state`
- `def _extract_identity_keys_from_file`
- `def _isrc_from_identity_keys`
- `def _isrcs_disagree`
- `def _remember_path_isrc`
- `def _known_isrc_for_path` — The ISRC of an existing file, from memory or from its own tags.
- `def _is_positively_different_recording`
- `def _file_matches_track_identity` — Return True only when an existing file is the same logical track.
- `def _existing_file_is_positively_different` — True ONLY when the existing file can be positively identified as a
- `def _extract_flac_identity_keys`
- `def _extract_mp3_identity_keys`
- `def _parse_track_number` — Parse a track number from any of the shapes tags use: 7, "7", "7/12".
- `def _extract_mp4_identity_keys`
- `def _extract_filename_identity_keys`
- `def _first_upc` — Return the first UPC/barcode found under any known spelling.
- `def _identity_keys_from_values`
- `def _first`
- `def _id3_text`
- `def _id3_text_list`
- `def _id3_txxx`
- `def _first_freeform`
- `def _normalize_identity_part`
- `def _artists_canonical_key` — Return a source-independent sorted key for a set of artists.
- `def _safe`
- `def _moved`
- `def _is_gone`

## `antra/utils/playlist_export.py` (346 linhas): adotar a ideia (R2.5)

_Export a resolved tracklist to CSV / M3U8 / XSPF / JSON / TXT (v2.0.0 FR-3)._

- `def _track_uri` — A stable locator for the track, in whatever service it came from.
- `def _explicit` — 'true'/'false', or blank when genuinely unknown.
- `def _cell`
- `def _relative_output_path` — The path this track is EXPECTED to occupy under the library root.
- `def _used_columns` — Split the Exportify columns into those with data and those without.
- `def _write_csv`
- `def _write_m3u8`
- `def _write_xspf`
- `def _write_json`
- `def _write_txt`
- `def export_playlist` — Write `tracks` to `out_path` in `fmt`. Returns a summary dict.
- `def suggested_filename` — A safe default filename for the save dialog.

## `antra/utils/playlist_import.py` (158 linhas): adotar a ideia (R2.5)

_v2.0.0 PORT-3 - turn imported playlist-file rows into downloadable tracks._

- `def _text`
- `def _bounded_int`
- `def normalize_isrc` — A malformed ISRC is worse than none: the resolver matches ISRC-first, so a
- `def sanitize_row` — One row, bounded. Returns None when the row cannot be downloaded.
- `def sanitize_rows` — (usable rows, number dropped). Rows beyond MAX_TRACKS count as dropped.
- `def playlist_name`
- `def tracks_from_rows` — Build TrackMetadata in file order.
- `def load_import_payload` — Read the JSON Go wrote and return a validated import.

## `antra/utils/post_command.py` (379 linhas): adotar a ideia (R4)

_v2.0.0 DMX-6 - post-download command hook._

- `def normalize_command_mode` — Clamp an arbitrary string to a known mode. Unknown -> the default.
- `def normalize_timeout` — Clamp the timeout into [MIN_TIMEOUT, MAX_TIMEOUT]. Junk -> the default.
- `def split_template` — Split the command TEMPLATE into argv elements, before any value is known.
- `def render_argv` — Substitute {token} values into already-split argv elements.
- `def _batch_injection_risk`
- `def _kill_tree` — Kill the hook AND anything it spawned; a lone kill() leaves grandchildren.
- `def _execute` — Run the hook; return an object with returncode/stdout/stderr.
- `class PostCommandConfig`
- `class PostCommandRunner` — Executes the hook. Every failure is contained: a hook can never fail a track.
- `def __post_init__`
- `def active`
- `def __init__`
- `def _skip_reason`
- `def _run`
- `def _log_output`
- `def run_for_track`
- `def run_for_batch`
- `def _sub`

## `antra/utils/replaygain.py` (282 linhas): já temos

_v2.0.0 SF-2 - ReplayGain 2.0 analysis and tags._

- `class Loudness`
- `def _energy`
- `def _lufs`
- `def integrated_from_blocks` — BS.1770-4 integrated loudness from momentary gating blocks.
- `def gain_for`
- `def album_loudness` — (integrated LUFS, peak) for a release, gated over every track's blocks.
- `def format_gain`
- `def format_peak`
- `def parse_blocks`
- `def parse_peak` — Linear sample peak from astats' summary, or None when absent/-inf.
- `def _ffmpeg`
- `def measure` — Decode `path` once and return its loudness, or None on any failure.
- `def write_tags` — Write (gain_db, peak) pairs in each container's convention.
- `def gain_db`

## `antra/utils/runtime.py` (247 linhas): não adotar

- `def _scan_meipass_ffmpeg` — Scan sys._MEIPASS/imageio_ffmpeg/binaries/ for the binary directly.
- `def get_ffmpeg_exe` — Return the absolute path to the ffmpeg binary, or None if not found.
- `def get_ffprobe_exe` — Return the absolute path to the ffprobe binary, or None if not found.
- `def get_fpcalc_exe` — Return the absolute path to the Chromaprint `fpcalc` binary, or None.
- `def _is_ephemeral` — True when `path` lives inside PyInstaller's _MEIPASS extraction dir.
- `def _stable_copy` — Copy `src` out of the bundle into `dest_dir` and return the new path.
- `def export_runtime_binaries` — Return (ffmpeg, ffprobe) paths that outlive this process.
- `def get_clean_subprocess_env` — Return os.environ copy with the PyInstaller _MEIPASS dir stripped from
- `def ensure_runtime_environment`
- `def get_app_data_dir` — Return a persistent, writable per-user data directory for Antra.

## `antra/utils/sidecars.py` (553 linhas): adotar a ideia (R4)

_Sidecar files — .cue / .nfo / .json  (v2.0.0 PORT-2)_

- `class SidecarFile` — One planned file: an absolute path plus the exact text to write.
- `def _safe` — Filesystem-safe base name. Mirrors the organizer's conservative rules.
- `def _cue_quote` — CUE has no escape sequence for a double quote — replace it.
- `def _artists`
- `def _album_artists`
- `def _seconds`
- `def _clean_isrc`
- `def _disc_of`
- `def group_entries` — Bucket (track, absolute_path) pairs by their parent directory.
- `def _group_name` — Base name for the sidecars in a directory.
- `def _audio_files_in` — Count audio files in a directory, or None when it cannot be read.
- `def filter_to_covered` — Keep only directories this run fully accounts for. See COVERAGE RULE.
- `def build_cue` — One CUE sheet for one disc, in the file-per-track layout.
- `def _fmt_duration`
- `def build_nfo` — Human-readable metadata dump.
- `def build_json` — Machine-readable metadata dump.
- `def plan_sidecars` — Plan every sidecar for already-grouped, already-covered directories.
- `def write_sidecars` — Write each planned file. One bad path never stops the rest.
- `def write_release_sidecars` — group -> coverage filter -> plan -> write. The engine's single entry point.
- `def __init__`
- `def __repr__`
- `def _real_number`

## `antra/utils/slskd_manager.py` (411 linhas): já temos

_Managed slskd bootstrap/start helpers._

- `class SlskdBootstrapManager` — Download and start a managed slskd daemon for Soulseek source support.
- `def __init__`
- `def ensure_running` — Ensure a managed slskd process is running and reachable.
- `def _resolve_root_dir`
- `def _platform_asset_suffix`
- `def _download_and_extract_latest`
- `def _resolve_base_url`
- `def _find_free_port`
- `def _locate_slskd_exe`
- `def _start_process`
- `def _wait_until_reachable`
- `def _is_reachable`
- `def _kill_managed_slskd` — Kill orphans if we don't know the API key but daemon is running locally.
- `def _read_api_key`
- `def _write_api_key`
- `def _read_state`
- `def _write_state`
- `def _write_config`
- `def _get_or_create_web_password`
- `def get_web_ui_info` — Return {url, username, password} for the slskd web UI, or None if not running.

## `antra/utils/slskd_onboarding.py` (290 linhas): já temos

_Native Soulseek (slskd) setup and integration manager._

- `def is_slskd_reachable` — Check if the slskd API is up and running.
- `def find_free_port` — Finds an available local port dynamically.
- `def get_latest_slskd_release_url` — Fetch the latest release download URL matching the current OS.
- `def download_and_extract_slskd` — Download and extract the slskd binary to the local system.
- `def generate_config` — Generate the slskd.yml configuration file.
- `def save_env_variables` — Write or append the generated config variables to .env.
- `def start_slskd` — Launch slskd binary in the background seamlessly.
- `def _interactive_setup`
- `def ensure_slskd` — Ensure slskd is natively running. Setup an instance if none is available.

## `antra/utils/tagger.py` (1059 linhas): já temos

_File tagger using mutagen._

- `def render_date` — Render the date tag in the user's chosen format.
- `def _sniff_image_mime`
- `class ArtworkPreferences` — v2.0.0 FR-2 — user control over cover art, embedded and on disk.
- `def tag_problem_for` — Why tag() returned False: "unsupported" (container cannot hold tags) or
- `class FileTagger`
- `def __post_init__`
- `def __init__`
- `def _want` — True when this tag should be written. An unknown id is always on.
- `def _text` — v2.0.0 DMX-2 — the title / artist strings to WRITE.
- `def _date_tag` — The rendered date tag.
- `def _year_tag` — The bare 4-digit year, independent of `date_format`.
- `def _advisory_value` — The `rtng` value for this file, or None to write no atom at all.
- `def _id3_v1`
- `def _antra_provenance` — Provenance key/value pairs written into every tagged file (FEAT-4).
- `def tag` — Tag file at file_path with all available metadata. Returns True on success.
- `def _render_sidecar_stem` — Render a cover/artist filename from the shared filename tokens.
- `def save_cover_art_sidecar`
- `def save_artist_image_sidecar` — Write an artist image into the artist folder (v2.0.0 FR-2).
- `def _write_image_sidecars`
- `def _resolve_artist_image_url` — Deezer free artist search — no auth, and it covers regional catalogues.
- `def _fetch_artist_image`
- `def _write_antra_provenance` — Write ANTRA_VERSION / ANTRA_DOWNLOADED / ANTRA_SOURCE (v1.1.8 FEAT-4).
- `def _tag_flac`
- `def _tag_mp3`
- `def _tag_mp4`
- `def _fetch_artwork` — Artwork prepared for EMBEDDING (one copy per track).
- `def _existing_cover_sidecar`
- `def _fetch_raw_artwork` — Artwork prepared for the SIDECAR (one file per folder).
- `def _prepare_sidecar_artworks`
- `def _transform_artwork` — Resize/recompress artwork only when a preference actually asks for it.
- `def _write_lyrics_sidecars` — Writes .lrc and .txt sidecar files for external players.
- `def embed_lyrics` — Embed lyrics into audio file metadata.

## `antra/utils/transcoder.py` (341 linhas): já temos

_Audio transcoding helpers for user-selected output formats._

- `class ConversionPlan`
- `class AudioTranscoder`
- `def __init__`
- `def _is_lossy`
- `def _mp4_is_lossy` — True if an MP4-family file holds a lossy codec, False if lossless.
- `def _lossy_family` — Coarse lossy-format identity, used to tell a re-encode (different
- `def _target_lossy_family`
- `def blocks_lossy_reencode` — True when this conversion would be a lossy → different-lossy re-encode
- `def needs_conversion`
- `def cap_kbps` — Encode bitrate for a lossy -> lossy conversion: the configured one, but never more
- `def convert` — `max_source_kbps` is the bitrate of a LOSSY source (None for lossless or unknown); it
- `def _plan`
- `def _can_normalize_aac_container`
- `def _probe_codec_name`
- `def _source_bit_depth` — Bits-per-sample of a lossless source (FLAC/ALAC), or None if unknown.

## `antra_shared/__init__.py` (23 linhas): já temos


## `antra_shared/filename_prefs.py` (864 linhas): já temos

- `def normalize_conflict_behavior`
- `def migrate_legacy_templates`
- `def apply_casing` — Recase `text`. An unrecognised mode is a no-op, never a crash.
- `def strip_album_version`
- `def dedupe_artists` — First-occurrence dedup, case- and whitespace-insensitive.
- `def split_featured` — Split a title into (base, [featured artists]) without losing anything.
- `def _format_featured`
- `def artist_separator` — The chosen join string, or None for "keep the native representation".
- `def resolve_various_artists` — albumVariousArtists OFF: file a compilation under the track's own artist.
- `class TransformedText` — Output-only strings derived from a track. TrackMetadata is untouched.
- `def transform_text` — Apply the DMX-2 transforms and return the strings to WRITE.
- `def build_web_preview_context`
- `def build_single_track_stem`
- `def build_track_stem`
- `def build_album_zip_name`
- `def build_folder_path`
- `def _collapse_artist_list` — Join artists into a string, collapsing to 'A, B & N others' if too long.
- `def build_context`
- `def _norm_name`
- `def _format_date_token` — ISO only, cut to the precision the catalogue actually has.
- `def _split_artist_roles` — (main, featured, all) with NO invented roles.
- `def _track_id_token`
- `def _dmx3_tokens`
- `def render_template`
- `def sanitize_filename_segment`
- `def _collapse_orphaned_separators`
- `def _apply_whitespace_policy`
- `def _format_track_token`
- `def disc_folder_name` — The per-disc subfolder a track belongs in, or None (v2.0.0 DMX-4).
- `def is_disc_folder_name` — True for a folder name disc_folder_name() can produce.
- `def _track_quality`
- `def _track_bitrate`
- `def _track_codec`
- `def _stringify`
- `def _legacy_single_track_template`
- `def _legacy_album_track_template`
- `def _legacy_folder_template`
- `def _take`

## `build_desktop.py` (123 linhas): não adotar

_build_desktop.py — one-command build for the Antra desktop app._

- `def run`
- `def check_tools`
- `def check_upx`
- `def main`

## `packaging/flatpak/stage.py` (102 linhas): não adotar

_Stage the inputs flatpak-builder needs, next to the manifest._

- `def main`

## `packaging/flatpak/verify_stage.py` (112 linhas): não adotar

_Cross-check the staged Flatpak inputs against the manifest._

- `def ck`
- `def main`

## `tools/fetch_fpcalc.py` (109 linhas): não adotar

_Vendor the Chromaprint `fpcalc` binary for this platform._

- `def asset_for_platform`
- `def extract`
- `def main`

## `antra-wails/analyzer.go` (690 linhas): já temos

- `func parseLastFloat` — parseLastFloat finds the last regex match in text and returns it as float64.
- `func runAudioStats` — runAudioStats measures peak, RMS, LUFS-I, LRA, and true peak.
- `func measureRMSAboveFreq` — measureRMSAboveFreq applies a highpass at freqHz to a 30-second window
- `func detectFrequencyCutoff` — detectFrequencyCutoff estimates the highest frequency that still contains
- `func extractSampleRate` — extractSampleRate pulls the audio sample rate from a ffprobe result map.
- `func extractDuration` — extractDuration pulls the audio duration from a ffprobe result map.
- `func validateAnalysisFile` — validateAnalysisFile vets a path the webview hands to ffprobe / the backend.
- `func ScanFolder` — ScanFolder returns sorted audio file paths from a directory (non-recursive).
- `func AnalyzeAudio` — AnalyzeAudio runs ffprobe for metadata, ffmpeg showspectrumpic for the
- `func parseLRC` — parseLRC converts raw LRC text into a sorted slice of LyricsLine.
- `func GetTrackLyrics` — GetTrackLyrics reads embedded lyrics from filePath via ffprobe and returns
- `func PickAnalyzerFiles` — PickAnalyzerFiles opens a multi-file picker filtered to audio files.
- `func WriteFile` — WriteFile writes raw bytes (base64-encoded) to a file path on disk.
- `func resolveWritableTarget` — resolveWritableTarget returns the path to write, or an error unless filePath is a
- `func resolveExe` — resolveExe returns exePath if non-empty, otherwise falls back to name (looked up via PATH).
- `func runFFProbe`
- `func generateSpectrogram`

## `antra-wails/app.go` (298 linhas): não adotar

- `func NewApp` — NewApp creates a new App application struct
- `func startup` — startup is called when the app starts. The context is saved
- `func domReady` — domReady is called after the frontend DOM has finished loading.
- `func startAutoSyncTicker` — startAutoSyncTicker checks every minute whether the auto-sync schedule has
- `func maybeRunAutoSync` — maybeRunAutoSync reads config.json, checks whether the current time matches
- `func ensureFfmpegPaths` — ensureFfmpegPaths resolves the bundled ffmpeg/ffprobe exactly once per
- `func cacheFfmpegPaths` — cacheFfmpegPaths asks the bundled Python backend where its ffmpeg lives so
- `func shutdown` — shutdown is called when the application is closing.
- `func readSlskdPID` — readSlskdPID returns the PID stored by SlskdBootstrapManager in its state
- `func slskdStatePath` — slskdStatePath returns the platform-specific path to slskd's state.json.

## `antra-wails/app_backend.go` (2695 linhas): não adotar

- `func getAppDataDir`
- `func getConfigPath`
- `func getHistoryPath`
- `func GetConfig` — GetConfig returns the application configuration
- `func SaveConfig` — SaveConfig saves the configuration and marks first run as complete
- `func writeFileAtomic` — writeFileAtomic writes data to a temp file beside path, fsyncs it and renames it
- `func GetHistory` — GetHistory returns the application history
- `func AddHistory` — AddHistory appends a new run to the history file
- `func ClearHistory` — ClearHistory deletes history
- `func PickDirectory` — PickDirectory opens a folder selection dialog for the user
- `func CancelDownload` — CancelDownload cancels the active download session
- `func StartDownload` — StartDownload starts the Python backend process and streams output
- `func RetryTrackDownload`
- `func startBackendProcess`
- `func attachActiveDownload`
- `func detachActiveDownload`
- `func clearActiveDownload`
- `func shouldHideLogMessage` — shouldHideLogMessage returns true for internal/noisy log lines that the
- `func validateBackendLinks` — validateBackendLinks refuses link arguments the backend's argparse would read as
- `func killCommandTree` — killCommandTree stops cmd and everything it spawned. The per-platform work
- `func runPythonCommand`
- `func ValidateTidalAuth`
- `func StartTidalOAuthLogin` — StartTidalOAuthLogin initiates the TIDAL OAuth device-code login flow.
- `func containsStr`
- `func startBrowserLoginFlow`
- `func StartAppleBrowserLogin`
- `func StartAmazonBrowserLogin`
- `func CaptureSpDC`
- `func ConfirmAmazonLogin` — ConfirmAmazonLogin is called by the frontend when the user has signed into
- `func GetArtistDiscography` — GetArtistDiscography fetches the full release list for an artist URL.
- `func getArtistDiscographyViaPython`
- `func unwrapDiscographyJSON` — unwrapDiscographyJSON unpacks {"type":"discography","data":{...}} → just the data object.
- `func GetSpotifyLibrary` — GetSpotifyLibrary returns the user's Spotify library (Liked Songs + playlists).
- `func getSpotifyLibraryViaPython`
- `func GetAppleMusicLibrary` — GetAppleMusicLibrary returns the user's Apple Music library (saved songs + playlists).
- `func getAppleMusicLibraryViaPython`
- `func parseLibraryOutput` — parseLibraryOutput scans newline-delimited JSON output and extracts a single
- `func ExportPlaylist` — ExportPlaylist resolves `url` and writes its tracklist to a file the user
- `func parseExportOutput` — parseExportOutput scans newline-delimited JSON for the playlist_exported
- `func RunAutoSync` — RunAutoSync triggers an immediate auto-sync of all tracked playlists.
- `func searchArtistsArgs` — SearchArtists searches for artists by name using the given source ("spotify" or "apple").
- `func SearchArtists` — Returns a JSON string: {"type":"artist_search","data":[...]} or {"error":"..."}
- `func searchCatalogArgs` — searchCatalogArgs builds the backend argv for a catalogue search.
- `func SearchCatalog` — SearchCatalog searches for songs, albums or artists (issue #58 - the app
- `func GetDiscoveryData`
- `func GetDiscoveryGenres`
- `func GetAlbumAvailability` — GetAlbumAvailability fetches country-by-country availability for a Spotify or
- `func GetSpotifyStatus`
- `func LoginSpotify`
- `func LogoutSpotify`
- `func GetSpotifyPlaylists`
- `func SetSpotifyCookie`
- `func SetSpotifyToken`
- `func supporterContext` — supporterContext resolves, in a single /api/keys/validate round-trip, the two
- `func chooseCredential` — chooseCredential is the whole decision, kept pure so the table can be tested
- `func endpointEnv` — endpointEnv hands the resolved mirror URLs to the Python backend as env vars.
- `func endpointEnvFrom`
- `func resolveBackendCommand`
- `func uniqueCleanPaths`
- `func getEndpointManifestCachePaths`
- `func fetchEndpointsFromAccount` — fetchEndpointsFromAccount asks the website for the mirror endpoints, using the
- `func invalidateEndpointManifest`
- `func loadEndpointManifest`
- `func resolveEndpointManifest`
- `func readEndpointManifestCache`
- `func fetchManifestFromURL`
- `func extractGistID`
- `func fetchManifestFromGistAPI`
- `func writeEndpointManifestCache`
- `func unmarshalEndpointManifest`
- `func normalize`
- `func normalizeURLList`
- `func endpointsForHealthSource`
- `func GetSlskdWebUIInfo` — CheckSourceHealth probes all known endpoints for a given source ("hifi", "amazon",
- `func getSlskdStatePath`
- `func probeHifiEndpoint`
- `func CheckSourceHealth` — - HiFi:   search + track manifest probe must both succeed
- `func ValidateKey` — ValidateKey checks an arbitrary key against the server WITHOUT persisting it,
- `func validateKeyAgainstServer` — validateKeyAgainstServer performs the actual /api/keys/validate round-trip.
- `func GetKeyInfo` — GetKeyInfo validates the currently configured Antra API key against the VPS
- `func SaveCoverArt` — SaveCoverArt downloads the album/playlist cover art at maximum resolution
- `func preserveCorruptConfig` — preserveCorruptConfig copies an unreadable config.json aside once, so the

## `antra-wails/artwork_theme.go` (599 linhas): já temos

- `func artSrgbToLinear`
- `func artLinearToSrgb01`
- `func artRgbToOklch`
- `func artOklchToLinearRGB` — artOklchToLinearRGB returns UNCLAMPED linear RGB, so callers can test gamut.
- `func artInGamut`
- `func artOklchToRGB255`
- `func artOklchToHex`
- `func artMaxChroma` — artMaxChroma binary-searches the largest in-gamut chroma at (L, H).
- `func artClampChroma` — artClampChroma clamps c so the accent is in gamut in BOTH modes. Dark binds
- `func artHistogram`
- `func hue`
- `func artArc`
- `func artAnalyse`
- `func artRound`
- `func artFloorTo` — artFloorTo truncates rather than rounds. Chroma is emitted at 4 decimal
- `func artToSeed` — artToSeed turns an analysis into the seed values style.css expects.
- `func artSamplePixels` — artSamplePixels walks the decoded image on an even grid. Sampling rather than
- `func artSeedFromImage`
- `func artFetchImage`
- `func ArtworkFallbackSeed` — ArtworkFallbackSeed is what style.css declares under [data-theme="artwork"].
- `func ExtractArtworkSeed` — ExtractArtworkSeed downloads a cover and returns the theme seed as JSON.

## `antra-wails/custom_theme.go` (310 linhas): adotar a ideia (R2.7)

- `func customFindBase`
- `func customFindAccent`
- `func customSeed` — customSeed builds the nine-slot seed for a (base, accent) pair.
- `func CustomFallbackSeed` — CustomFallbackSeed is what style.css declares under [data-theme="custom"].
- `func CustomThemeTable` — CustomThemeTable returns both axes with their preview colours, so the picker
- `func CustomThemeSeed` — CustomThemeSeed returns the seed for one (base, accent) pair as JSON, in the

## `antra-wails/device_login.go` (560 linhas): não adotar

- `func describeSignInFailure` — describeSignInFailure turns a transport error into something a user can act
- `func isDNSFailure`
- `func isTimeout`
- `func isTrustedAntraHost` — isTrustedAntraHost reports whether a base URL may be given the device token.
- `func deviceAuthURL`
- `func StartDeviceLogin` — StartDeviceLogin asks the website for a device code and returns it so the UI
- `func parseDeviceCode` — parseDeviceCode decodes the /api/device/code reply and refuses a
- `func PollDeviceLogin` — PollDeviceLogin checks once whether the user has approved the code. The
- `func storedDeviceToken` — storedDeviceToken returns the device token, tolerating installs written before
- `func SignOutDevice` — SignOutDevice clears the stored device token. It also clears a token left in
- `func mirrorBases` — mirrorBases returns up to `limit` mirror base URLs from the manifest. Any
- `func deviceTierIsSupporter` — deviceTierIsSupporter maps the token's tier claim to supporter status. Kept in
- `func invalidateDeviceStatus` — invalidateDeviceStatus drops the cache so the next read measures again. Called
- `func GetDeviceAccountStatus` — GetDeviceAccountStatus asks a mirror whether the stored device token is still
- `func fetchDeviceAccountStatus`
- `func deviceTokenExpiry` — deviceTokenExpiry reads the expiry out of a token locally. The payload is
- `func RenewDeviceTokenIfNeeded` — RenewDeviceTokenIfNeeded refreshes the stored token when it is close to

## `antra-wails/download_queue.go` (624 linhas): já temos

- `func newDownloadQueue`
- `func filePath`
- `func importsPath`
- `func importPayloadPath`
- `func kindHasPayload` — kindHasPayload reports whether a job stores a JSON payload beside the queue
- `func newQueueID`
- `func validQueueID` — validQueueID guards every id that is later joined into a file path, so a
- `func clampTitle`
- `func normalizeQueueURLs` — normalizeQueueURLs mirrors the frontend filter in startDownload.
- `func defaultURLTitle`
- `func shortURL`
- `func load` — load reads the persisted queue once. Any job found is, by definition, from a
- `func saveLocked` — saveLocked writes via temp file + rename so a crash mid-write can never leave
- `func pruneOrphanImportsLocked`
- `func snapshotLocked`
- `func snapshot`
- `func addLocked`
- `func addURLs`
- `func addImport` — addImport stores the payload beside the queue so an import survives a
- `func addSelection` — addSelection stores a previewed selection the same way addImport stores an
- `func readImportPayload`
- `func indexLocked`
- `func removeLocked`
- `func clearRestoredIfDoneLocked`
- `func remove` — remove deletes a waiting job. The running job is refused: Stop is the way to
- `func clearWaiting` — clearWaiting removes every job except the running one.
- `func setPaused`
- `func claimNext` — claimNext marks the first waiting job running and returns it. It refuses when
- `func claimByID` — claimByID starts one specific job regardless of pause - used when the user
- `func claimLocked`
- `func unclaim` — unclaim puts a job that failed to START back at the head of the queue and
- `func finish` — finish records how the running job's process ended. A job that completed,
- `func setTitle`
- `func waitingPosition`

## `antra-wails/download_queue_app.go` (204 linhas): já temos

- `func dq`
- `func backendBusy`
- `func emitQueueChanged`
- `func GetQueue` — GetQueue returns the current queue for rendering.
- `func EnqueueDownload` — EnqueueDownload adds links as one job. When nothing is downloading it starts
- `func EnqueueImport` — EnqueueImport adds an imported playlist as one job.
- `func startOrWait`
- `func StartNextQueued` — StartNextQueued runs the next waiting job. The frontend calls it when a
- `func ResumeQueue` — ResumeQueue unpauses and starts the next job if idle.
- `func RemoveQueueItem` — RemoveQueueItem deletes a waiting job.
- `func ClearQueue` — ClearQueue deletes every waiting job (the running one is untouched).
- `func SetQueueItemTitle` — SetQueueItemTitle replaces the link-derived title once the release name is
- `func runQueueItem` — runQueueItem starts the backend for a claimed job. On a start failure the

## `antra-wails/external_link.go` (44 linhas): não adotar

- `func isSafeExternalLink` — isSafeExternalLink reports whether a server-supplied URL may be handed to the
- `func verificationURLProblem` — verificationURLProblem checks the sign-in page the server asks us to open. It

## `antra-wails/log_export.go` (328 linhas): adotar a ideia (R7)

- `func appVersion`
- `func configSecrets` — configSecrets returns the credential values actually present in cfg, longest
- `func redactSecrets` — redactSecrets strips credentials from text and reports how many it removed.
- `func boolLabel`
- `func boolPtrLabel` — boolPtrLabel resolves the *bool settings, which are pointers precisely so an
- `func orNotSet`
- `func accountLabel` — accountLabel reports only PRESENCE and kind — never any part of the value.
- `func sourcesLabel`
- `func buildLogHeader`
- `func composeLogFile` — composeLogFile builds the exact bytes that get written, so everything except
- `func normalizeLogTargetPath` — normalizeLogTargetPath appends .txt when the user cleared the extension in
- `func SaveActivityLog` — SaveActivityLog prompts for a path and writes the activity log there.
- `func jsonError`
- `func GetAppVersion` — GetAppVersion exposes the embedded wails.json version to the UI, so the

## `antra-wails/main.go` (56 linhas): não adotar

- `func main`

## `antra-wails/network_diagnostic.go` (584 linhas): adotar a ideia (R5)

- `func looksNotTLS` — looksNotTLS reports whether an error means "the peer did not speak TLS".
- `func isTLSAlert` — isTLSAlert reports whether the peer answered with a real TLS alert - a
- `func probeHost`
- `func tlsVersionName`
- `func runSNIControl` — runSNIControl dials `ip` directly and offers sniControlName in the
- `func sniControlAddr` — sniControlAddr turns a bare address into something dialable, or "" when
- `func proxySummary`
- `func redactProxy` — redactProxy strips any credentials embedded in a proxy URL. The report is
- `func verdictFor` — verdictFor turns the measurements into one sentence. The ORDER of these
- `func detectInspection` — detectInspection reports the issuer re-signing traffic, or "" when nothing is.
- `func DiagnoseNetwork` — DiagnoseNetwork probes every Antra host plus controls and returns the report
- `func FormatDiagnosticReport` — FormatDiagnosticReport renders a report as the plain text the Copy button
- `func renderReport`
- `func truncate`

## `antra-wails/player_library.go` (927 linhas): não adotar

- `func GetDownloadedMusicLibrary`
- `func GetDownloadedRelease`
- `func ensureMediaServer`
- `func handleAudioMedia`
- `func handleArtworkMedia`
- `func handleEmbeddedArtworkMedia`
- `func serveLibraryFile`
- `func scanReleaseSummaries`
- `func artworkURLForRelease`
- `func collectAlbumReleaseDirs`
- `func collectTopLevelReleaseDirs`
- `func collectLegacyAlbumReleaseDirs`
- `func collectRootAlbumReleaseDirs`
- `func allDiscFolders` — allDiscFolders reports whether every candidate release is a per-disc
- `func sortReleaseTracks` — sortReleaseTracks orders tracks by disc then track number when every track
- `func collectPlaylistReleaseDirs`
- `func collectRootPlaylistReleaseDirs`
- `func orderedUniquePaths`
- `func collectAudioFiles`
- `func hasAudioFilesRecursive`
- `func hasAudioFilesDirect`
- `func hasPlaylistManifest`
- `func inferReleaseNames`
- `func extractYearFromReleaseTitle`
- `func inferReleaseKind`
- `func findArtworkFile`
- `func extractEmbeddedArtwork`
- `func mediaURL`
- `func resolveLibraryPath`
- `func applyTrackFallbackMetadata`
- `func applyTrackProbeMetadata`
- `func getProbeTag`
- `func parseTagNumber`
- `func isAudioFile`
- `func isImageFile`
- `func dirExists`
- `func allDigits`

## `antra-wails/playlist_import.go` (198 linhas): adotar a ideia (R2.5)

- `func importJSON`
- `func PickPlaylistFile` — PickPlaylistFile opens a native picker and returns {"name","text"},
- `func readPlaylistFile`
- `func decodePlaylistText` — decodePlaylistText returns UTF-8. Excel's "Unicode Text" save and some Windows
- `func decodeUTF16`
- `func writeImportPayload` — writeImportPayload checks the payload is a JSON object carrying a non-empty
- `func validateImportPayload` — validateImportPayload is shared with the SF-1 queue, which persists the
- `func StartImportDownload` — StartImportDownload downloads an imported tracklist. The Python backend
- `func importArgs`

## `antra-wails/playlist_orphans.go` (220 linhas): já temos

- `func add`
- `func take` — take returns a set AND removes it, so a double-click cannot run the deletion
- `func playlistOrphans`
- `func interceptPlaylistOrphans` — interceptPlaylistOrphans converts the backend's playlist_orphans line into the
- `func DeletePlaylistOrphans` — DeletePlaylistOrphans removes the files of one reported set.
- `func isDeletablePlaylistOrphan` — isDeletablePlaylistOrphan is the whole safety boundary, kept as one testable
- `func isAudioExtension` — Must stay in step with SUPPORTED_AUDIO_EXTENSIONS in antra/utils/organizer.py.

## `antra-wails/preview.go` (600 linhas): não adotar

- `func previewCacheGet`
- `func previewCachePut`
- `func min`
- `func previewPace` — previewPace serialises upstream calls with a small floor between them.
- `func dzBlocked`
- `func noteDzBlock`
- `func previewGetJSON` — previewGetJSON fetches and decodes a JSON body.
- `func previewSigExp` — previewSigExp reads the unix expiry out of a Deezer CDN URL, or zero when the
- `func deezerByISRC`
- `func deezerByID`
- `func itunesSearch`
- `func itunesLookup`
- `func previewNorm` — previewNorm is deliberately NOT the resolver's matcher: this gates a
- `func previewLooseMatch`
- `func itunesPickSong` — itunesPickSong verifies BOTH title and artist before accepting a search hit.
- `func previewFromEntry`
- `func previewCached` — previewCached returns a usable cached hit, or nil. It also reports whether a
- `func previewStoreMiss`
- `func previewStoreHit`
- `func lookupTrackPreview` — lookupTrackPreview resolves one tracklist row.
- `func appleAlbumID` — appleAlbumID pulls the catalog album id out of a Discover card's URL. Apple
- `func lookupAlbumPreview` — lookupAlbumPreview resolves a Discover album card to a representative track.
- `func firstPreviewableSong`
- `func previewAlbumHit`
- `func previewTrackKey`
- `func previewAlbumKey`
- `func previewJSON`
- `func PreviewTrack` — PreviewTrack returns a 30-second preview URL for one tracklist row.
- `func PreviewAlbum` — PreviewAlbum returns a preview URL representing a Discover album card — the

## `antra-wails/proc_unix.go` (54 linhas): não adotar

- `func hideProcess` — hideProcess is a no-op on non-Windows platforms.
- `func setProcessGroup` — setProcessGroup puts the child in a process group of its own so the whole
- `func killProcessTree` — killProcessTree terminates cmd and every process it spawned.

## `antra-wails/proc_windows.go` (38 linhas): não adotar

- `func hideProcess` — hideProcess configures a command to run hidden on Windows (no console window).
- `func setProcessGroup` — setProcessGroup is a no-op on Windows: killProcessTree already walks the
- `func killProcessTree` — killProcessTree terminates cmd and every process it spawned.

## `antra-wails/release_preview.go` (379 linhas): não adotar

- `func add`
- `func path`
- `func clear`
- `func releasePreviews`
- `func PreviewRelease` — PreviewRelease resolves one link's metadata and tracklist without downloading.
- `func runReleasePreviewBackend` — runReleasePreviewBackend prefers the bundled binary and falls back to the
- `func releasePreviewEnv` — releasePreviewEnv carries the mirror key and endpoint overrides a metadata
- `func extractReleasePreview` — extractReleasePreview scans the backend's newline-JSON for the preview event.
- `func releasePreviewErrorJSON`
- `func EnqueuePreviewSelection` — EnqueuePreviewSelection queues the chosen tracks of a preview as one job.
- `func selectPreviewTracks` — selectPreviewTracks keeps cache order and ignores anything out of range or
- `func selectionArgs` — selectionArgs points the backend at a selection payload.
- `func writeSelectionPayload` — writeSelectionPayload writes the payload Python will read and delete. Shaped
- `func validateSelectionPayload`

## `antra-wails/runtime_assets_other.go` (60 linhas): não adotar

- `func ensureBundledBackend`

## `antra-wails/runtime_assets_windows.go` (56 linhas): não adotar

- `func ensureBundledBackend`

## `antra-wails/spectrum.go` (593 linhas): adotar a ideia (R4)

- `func fftInPlace` — fftInPlace performs an iterative in-place radix-2 Cooley–Tukey FFT.
- `func hannWindow` — hannWindow returns a precomputed Hann window of size n.
- `func decodePCM` — decodePCM streams mono float32 PCM at the file's native sample rate.
- `func analyseSpectrum` — analyseSpectrum runs the full FFT pass and derives an evidence-backed verdict.
- `func quantiseColumns` — quantiseColumns turns per-frame power spectra into byte rows for transport.
- `func downsampleSpectrum` — downsampleSpectrum reduces the spectrum to `target` points by max-pooling, so
- `func deriveVerdict` — deriveVerdict measures where content actually ends, looks for a codec-shaped
- `func guessEncoder` — guessEncoder maps a cutoff to the encoder settings that typically produce it.
- `func movingAverage`
- `func percentile`

## `antra-wails/support_status.go` (160 linhas): não adotar

- `func GetSupportStatus`
- `func defaultSupportStatus`
- `func getSupportStatusPath`
- `func getSupportStatusCachePath`
- `func readSupportStatusFile`
- `func writeSupportStatusFile`
- `func fetchSupportStatus`
- `func mergeSupportStatus`
- `func isRetiredFundingLink` — isRetiredFundingLink reports whether a remotely-supplied donation link points
