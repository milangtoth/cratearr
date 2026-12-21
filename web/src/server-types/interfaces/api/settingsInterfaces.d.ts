// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/settingsInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { DnsEntries, DnsStats } from 'dns-caching';
import type { PaginatedResponse } from './common';
export type LogMessage = {
    timestamp: string;
    level: string;
    label?: string;
    message: string;
    data?: Record<string, unknown>;
};
export interface LogsResultsResponse extends PaginatedResponse {
    results: LogMessage[];
}
export interface SettingsAboutResponse {
    version: string;
    totalRequests: number;
    totalMediaItems: number;
    tz?: string;
    appDataPath: string;
}
export interface PublicSettingsResponse {
    jellyfinHost?: string;
    jellyfinExternalHost?: string;
    jellyfinServerName?: string;
    jellyfinForgotPasswordUrl?: string;
    initialized: boolean;
    ownerCreated: boolean;
    oidcLogin: boolean;
    oidcName: string;
    applicationTitle: string;
    applicationUrl: string;
    hideAvailable: boolean;
    hideBlocklisted: boolean;
    hideRequested: boolean;
    localLogin: boolean;
    mediaServerLogin: boolean;
    movie4kEnabled: boolean;
    series4kEnabled: boolean;
    discoverRegion: string;
    streamingRegion: string;
    originalLanguage: string;
    mediaServerType: number;
    partialRequestsEnabled: boolean;
    enableSpecialEpisodes: boolean;
    cacheImages: boolean;
    vapidPublic: string;
    enablePushRegistration: boolean;
    locale: string;
    emailEnabled: boolean;
    newPlexLogin: boolean;
    youtubeUrl: string;
    versionCheck: boolean;
    plexClientIdentifier: string;
    /** The fallback is on and available. */
    fallbackEnabled: boolean;
    /** A Last.fm key is set. */
    lastfmEnabled: boolean;
}
export interface CacheItem {
    id: string;
    name: string;
    stats: {
        hits: number;
        misses: number;
        keys: number;
        ksize: number;
        vsize: number;
    };
}
export interface CacheResponse {
    apiCaches: CacheItem[];
    imageCache: Record<'tmdb' | 'tvdb' | 'avatar', {
        size: number;
        imageCount: number;
    }>;
    dnsCache?: {
        stats: DnsStats;
        entries: DnsEntries;
    };
}
export interface StatusResponse {
    version: string;
    commitTag: string;
    updateAvailable?: boolean;
    commitsBehind?: number;
    restartRequired: boolean;
}
export interface LoginSettingsResponse {
    jellyfinUrl: string;
    oidcIssuerUrl: string;
    oidcClientId: string;
    oidcClientSecretSet: boolean;
    oidcName: string;
    locked: string[];
}
