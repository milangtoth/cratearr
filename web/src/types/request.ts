/** Answers of /request and /service/lidarr. Mirrors crates/server/src/requests.rs. */
import type { User } from '@app/hooks/useUser';
import type { FallbackId, FallbackState } from '@app/types/fallback';
import type {
  AlbumSummary,
  ArtistSummary,
  Download,
  Lossy,
} from '@app/types/music';
import type { MediaRequestStatus, MediaStatus } from '@server/constants/media';

export interface RequestMedia {
  id: number;
  /** For links to the artist or album page */
  musicId: string;
  /** Every id it has, because lists can show it under another one. */
  musicIds: string[];
  title: string;
  image: string | null;
  releaseDate: string | null;
  status: MediaStatus;
  download?: Download | null;
  needsMapping: boolean;
  lossy?: Lossy | null;
  /** Albums only: whether this viewer can start a fallback now. */
  canFallback?: boolean;
  fallbackJob?: {
    id: FallbackId;
    state: FallbackState;
    error: string | null;
  } | null;
}

/** `all` and `future` are about the artist; `null` means only the albums. */
export type Monitor = 'all' | 'future' | null;

/** Unset ones follow the server's settings. */
export interface RequestOptions {
  serverId?: number | null;
  profileId?: number | null;
  metadataProfileId?: number | null;
  rootFolder?: string | null;
  tags?: number[] | null;
}

export interface MusicRequest {
  id: number;
  status: MediaRequestStatus;
  monitor: Monitor;
  artist: RequestMedia;
  albums: RequestMedia[];
  requestedBy: User;
  modifiedBy: User | null;
  fulfillmentState: 'none' | 'queued' | 'needs_mapping' | 'retrying' | 'sent';
  fulfillmentError?: string | null;
  options?: RequestOptions;
  createdAt: string;
  updatedAt: string;
}

export interface RequestPage {
  pageInfo: { pages: number; pageSize: number; results: number; page: number };
  results: MusicRequest[];
}

export type MappingCandidate =
  | (ArtistSummary & { linked: boolean })
  | AlbumSummary;

export interface LidarrServer {
  id: number;
  name: string;
  isDefault: boolean;
  activeProfileId: number | null;
  activeMetadataProfileId: number | null;
  activeDirectory: string;
  activeTags: number[];
}

export interface LidarrOptions {
  profiles: { id: number; name: string }[];
  metadataProfiles: { id: number; name: string }[];
  rootFolders: { id: number; path: string }[];
  tags: { id: number; label: string }[];
}

/** Answers of /settings/jobs, /settings/cache and /settings/lidarr/webhook. */
export interface Job {
  id: string;
  name: string;
  interval: 'seconds' | 'minutes' | 'hours' | 'fixed';
  schedule: string;
  nextExecutionTime: string | null;
  lastExecutionTime: string | null;
  lastError: string | null;
  running: boolean;
}

export interface CacheStats {
  providers: { id: string; name: string; entries: number; bytes: number }[];
  images: { files: number; bytes: number };
}

export interface WebhookInfo {
  path: string;
  lastReceivedAt: string | null;
}
