/** Answers of /settings/fallback and /fallback. Mirrors the M5 API contract. */

export interface FallbackSettings {
  enabled: boolean;
  triggers: {
    unmapped: { enabled: boolean; hours: number };
    unreachable: { enabled: boolean; hours: number };
    notGrabbed: { enabled: boolean; days: number };
  };
  /** How Lidarr sees the staging folder. Empty means the same path. */
  lidarrStagingPath: string;
  rateLimitKbps: number | null;
}

export interface FallbackFolder {
  path: string | null;
  error: string | null;
}

export interface FallbackHealth {
  available: boolean;
  reason: string | null;
  programs: { name: string; version: string | null; error: string | null }[];
  stagingDir: FallbackFolder;
  libraryDir: FallbackFolder;
  cookies: boolean;
  lastSuccessAt: string | null;
  lastError: string | null;
  pausedUntil: string | null;
  ytDlpOutdated: boolean;
}

export type FallbackState =
  | 'matching'
  | 'review'
  | 'queued'
  | 'downloading'
  | 'tagging'
  | 'importing'
  | 'done'
  | 'failed'
  | 'cancelled';

export type FallbackTrigger =
  | 'manual'
  | 'unmapped'
  | 'unreachable'
  | 'notGrabbed';

export type FallbackFilter = 'all' | 'active' | 'review' | 'done' | 'failed';

/** The contract does not say which; both work in URLs. */
export type FallbackId = number | string;

export interface FallbackJob {
  id: FallbackId;
  state: FallbackState;
  trigger: FallbackTrigger;
  requestId: number;
  artist: { musicId: string; title: string };
  album: {
    musicId: string;
    title: string;
    image: string | null;
    releaseDate: string | null;
  };
  placement: 'lidarr' | 'standalone' | null;
  score: number | null;
  /** 0 to 1 */
  progress: number;
  tracksTotal: number;
  tracksDone: number;
  error: string | null;
  /** How many matches the job holds, so the list can offer to show them. */
  candidateCount: number;
  codec: string | null;
  bitrateKbps: number | null;
  createdAt: string;
  updatedAt: string;
}

export interface WantedTrack {
  disc: number;
  position: number;
  title: string;
  /** Seconds */
  durationS: number | null;
}

export interface SourceTrack {
  url: string;
  title: string;
  durationS: number | null;
  channel: string | null;
  score: number;
  /** Paired with the wanted track by its place only. Check it. */
  byPosition: boolean;
}

export interface FallbackCandidate {
  title: string;
  artist: string;
  url: string;
  /** Put together from single tracks instead of one album. */
  byTrack: boolean;
  score: number;
  /** Same order as `wanted`; null where nothing was found. */
  tracks: (SourceTrack | null)[];
  notes: string[];
  /** Made from a link a person gave. */
  fromLink: boolean;
}

export interface FallbackJobDetail extends FallbackJob {
  wanted: WantedTrack[];
  candidates: FallbackCandidate[];
  /** The address a person gave, while its match is the first one. */
  link: string | null;
}

export interface FallbackPage {
  pageInfo: { pages: number; pageSize: number; results: number; page: number };
  results: FallbackJob[];
}

export interface FallbackCount {
  review: number;
  active: number;
  failed: number;
}
