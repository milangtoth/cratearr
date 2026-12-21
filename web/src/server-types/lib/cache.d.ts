// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/lib/cache.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
export type AvailableCacheIds = 'tmdb' | 'tmdbscan' | 'radarr' | 'sonarr' | 'rt' | 'imdb' | 'github' | 'plextv' | 'plexwatchlist' | 'tvdb';
export interface CacheStats {
    hits: number;
    misses: number;
    keys: number;
    ksize: number;
    vsize: number;
}
export interface CacheStore {
    get<T>(key: string): T | undefined;
    set<T>(key: string, value: T, ttl?: number): boolean;
    del(key: string): number;
    getTtl(key: string): number | undefined;
    getStats(): CacheStats;
    flushAll(): void;
}
declare class Cache {
    id: AvailableCacheIds;
    data: CacheStore;
    name: string;
    constructor(id: AvailableCacheIds, name: string, options: {
        max: number;
        stdTtl?: number;
    });
    getStats(): CacheStats;
    flush(): void;
}
declare class CacheManager {
    private availableCaches;
    getCache(id: AvailableCacheIds): Cache;
    getAllCaches(): Record<string, Cache>;
}
declare const cacheManager: CacheManager;
export default cacheManager;
