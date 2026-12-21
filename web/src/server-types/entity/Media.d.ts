// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/Media.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import { MediaStatus, MediaType } from '@server/constants/media';
import { Blocklist } from '@server/entity/Blocklist';
import type { User } from '@server/entity/User';
import { Watchlist } from '@server/entity/Watchlist';
import type { DownloadingItem } from '@server/lib/downloadtracker';
import Issue from './Issue';
import { MediaRequest } from './MediaRequest';
import Season from './Season';
declare class Media {
    static getRelatedMedia(user: User | undefined, items: {
        tmdbId: number;
        mediaType: string;
    }[], { includeActiveRequest }?: {
        includeActiveRequest?: boolean;
    }): Promise<Media[]>;
    static getMedia(id: number, mediaType: MediaType): Promise<Media | undefined>;
    id: number;
    mediaType: MediaType;
    tmdbId: number;
    tvdbId?: number;
    imdbId?: string;
    status: MediaStatus;
    status4k: MediaStatus;
    requests: MediaRequest[];
    watchlists: null | Watchlist[];
    seasons: Season[];
    issues: Issue[];
    blocklist: Promise<Blocklist>;
    createdAt: Date;
    updatedAt: Date;
    /**
     * The `lastSeasonChange` column stores the date and time when the media was added to the library.
     * It needs to be database-aware because SQLite supports `datetime` while PostgreSQL supports `timestamp with timezone (timestampz)`.
     */
    lastSeasonChange: Date;
    /**
     * The `mediaAddedAt` column stores the date and time when the media was added to the library.
     * It needs to be database-aware because SQLite supports `datetime` while PostgreSQL supports `timestamp with timezone (timestampz)`.
     * This column is nullable because it can be null when the media is not yet synced to the library.
     */
    mediaAddedAt: Date;
    serviceId?: number | null;
    serviceId4k?: number | null;
    externalServiceId?: number | null;
    externalServiceId4k?: number | null;
    externalServiceSlug?: string | null;
    externalServiceSlug4k?: string | null;
    ratingKey?: string | null;
    ratingKey4k?: string | null;
    plexRatingKeys?: string[] | null;
    jellyfinMediaId?: string | null;
    jellyfinMediaId4k?: string | null;
    serviceUrl?: string;
    serviceUrl4k?: string;
    hasActiveRequest?: boolean;
    downloadStatus?: DownloadingItem[];
    downloadStatus4k?: DownloadingItem[];
    mediaUrl?: string;
    mediaUrl4k?: string;
    iOSPlexUrl?: string;
    iOSPlexUrl4k?: string;
    tautulliUrl?: string;
    tautulliUrl4k?: string;
    constructor(init?: Partial<Media>);
    addPlexRatingKey(ratingKey?: string | null): boolean;
    getPlexRatingKeys(): string[];
    resetServiceData(is4k?: boolean): void;
    setPlexUrls(): void;
    setServiceUrl(): void;
    getDownloadingItem(): void;
    filter(user?: User): Media;
}
export default Media;
