import type { MediaStatus } from '@server/constants/media';

/** Answers of /search, /artist and /album. Mirrors crates/metadata/src/lib.rs. */

export type MusicSource = 'lidarr' | 'deezer' | 'apple' | 'lastfm';

/** Music the fallback fetched, which is lossy until Lidarr has better. */
export interface Lossy {
  codec: string;
  bitrateKbps: number | null;
}

/** Lidarr's queue for one artist or album. `message` only for request managers. */
export interface Download {
  /** 0 to 1 */
  progress: number;
  timeLeft: string | null;
  state:
    | 'queued'
    | 'downloading'
    | 'importing'
    | 'warning'
    // The fallback's own steps
    | 'matching'
    | 'review'
    | 'tagging';
  message: string | null;
}

export interface ArtistSummary {
  /** `mbid:<uuid>`, `deezer:<id>` or `apple:<id>` */
  id: string;
  name: string;
  image: string | null;
  disambiguation: string;
  /** Whether it was requested. Left out of candidates and new answers. */
  status?: MediaStatus;
  download?: Download | null;
}

export interface AlbumSummary {
  id: string;
  title: string;
  artist: { id: string; name: string };
  image: string | null;
  disambiguation: string;
  /** `YYYY-MM-DD` */
  releaseDate: string | null;
  albumType: 'album' | 'ep' | 'single' | 'other';
  secondaryTypes: string[];
  status?: MediaStatus;
  download?: Download | null;
  lossy?: Lossy | null;
}

export interface Artist extends ArtistSummary {
  source: MusicSource;
  backdrop: string | null;
  overview: string;
  overviewSource: MusicSource | null;
  genres: string[];
  deezerId: number | null;
}

export interface Track {
  title: string;
  artist: string;
  disc: number;
  position: number;
  /** Seconds */
  duration: number;
}

export interface Album extends AlbumSummary {
  source: MusicSource;
  overview: string;
  genres: string[];
  label: string;
  trackCount: number;
  /** Seconds */
  duration: number;
  tracks: Track[];
  /** Set when the tracks come from someone other than `source`. */
  tracksSource: MusicSource | null;
}

export type ArtistResult = ArtistSummary & { mediaType: 'artist' };
export type AlbumResult = AlbumSummary & { mediaType: 'album' };
export type SearchResult = ArtistResult | AlbumResult;

export const sourceNames: Record<MusicSource, string> = {
  lidarr: 'Lidarr',
  deezer: 'Deezer',
  apple: 'Apple Music',
  lastfm: 'Last.fm',
};
